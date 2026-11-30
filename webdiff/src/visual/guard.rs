//! The network guard of Chrome (f0012), against requests to internal
//! services, with the rule of the guard of the crawl.
//!
//! A page can load a resource from each host, for example an image or a
//! frame of `http://192.168.1.1/` or of a cloud metadata service. A
//! screenshot would then show an internal page. So each connection of Chrome
//! goes through a SOCKS5 proxy of webdiff on loopback:
//!
//! - Each screenshot has its own browser context, with its own listener of
//!   the proxy ([`Guard::session`]). Only the host of its page can be
//!   internal there, for example a staging site on `10.0.0.5`, as the start
//!   host of a crawl. So a page of an other screenshot cannot reach that
//!   host.
//! - A connection to an other host fails when the host is a name of a local
//!   network, or when one of its addresses is internal (`crate::address`).
//! - The proxy resolves each name itself, with the mappings of
//!   [`Options::resolve`](super::Options::resolve), and connects to the
//!   address that it checked. The host of a page keeps the internal
//!   addresses of its first answer in the browser, as the start host of a
//!   crawl. A later answer with a new internal address (DNS rebinding) does
//!   not pass.
//!
//! Chrome sends each TCP connection through the proxy: HTTP, HTTPS, and
//! WebSocket, also of a frame or a worker. HTTPS stays end to end. Chrome
//! sends QUIC and the UDP of WebRTC not through a SOCKS proxy, so Chrome
//! starts with neither.

use std::collections::{HashMap, HashSet};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

use super::AbortOnDrop;
use crate::address::{host_key, internal_ip, internal_name};

/// The SOCKS5 reply codes of RFC 1928.
mod reply {
    /// The connection is open.
    pub const SUCCEEDED: u8 = 0;
    /// The rule of the guard refuses the target.
    pub const NOT_ALLOWED: u8 = 2;
    /// The name of the target has no address.
    pub const HOST_UNREACHABLE: u8 = 4;
    /// The target refuses the connection.
    pub const REFUSED: u8 = 5;
    /// The command is not CONNECT.
    pub const COMMAND_NOT_SUPPORTED: u8 = 7;
    /// The type of the address is not known.
    pub const ADDRESS_NOT_SUPPORTED: u8 = 8;
}

/// The guard of one browser: the facts that its listeners share, and the
/// listener of the default browser context, which has no page host.
pub(super) struct Guard {
    shared: Arc<Shared>,
    default: Listener,
}

/// The listener of the browser context of one screenshot
/// ([`Guard::session`]). Its drop ends the listener and its connections.
pub(super) struct Session {
    listener: Listener,
}

/// What the listeners of one browser share.
struct Shared {
    /// The mappings of `Options::resolve`, by the [`host_key`] of the host.
    resolve: Vec<(String, IpAddr)>,
    /// The internal addresses of the first answer for each page host, by
    /// its [`host_key`]. An empty set: the first answer was public.
    pins: Mutex<HashMap<String, HashSet<IpAddr>>>,
}

/// One listener of the proxy, with its rule. Its drop ends the listener and
/// its connections.
struct Listener {
    addr: SocketAddr,
    _task: AbortOnDrop,
}

impl Guard {
    /// Starts the guard with the mappings `resolve`, and the listener of the
    /// default browser context.
    pub(super) async fn start(resolve: &[(String, IpAddr)]) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            resolve: resolve
                .iter()
                .map(|(host, address)| (host_key(host), *address))
                .collect(),
            pins: Mutex::default(),
        });
        let default = Listener::start(Policy {
            page: None,
            shared: Arc::clone(&shared),
        })
        .await?;
        Ok(Self { shared, default })
    }

    /// The proxy of the default browser context, for the option
    /// `--proxy-server` of Chrome. No host can be internal there.
    pub(super) fn proxy(&self) -> String {
        self.default.proxy()
    }

    /// A listener for the browser context of a screenshot of `url`: the host
    /// of `url` can be internal there.
    pub(super) async fn session(&self, url: &Url) -> io::Result<Session> {
        let listener = Listener::start(Policy {
            page: url.host_str().map(host_key),
            shared: Arc::clone(&self.shared),
        })
        .await?;
        Ok(Session { listener })
    }
}

impl Session {
    /// The proxy of the browser context, for `proxyServer` of
    /// `Target.createBrowserContext`.
    pub(super) fn proxy(&self) -> String {
        self.listener.proxy()
    }
}

impl Listener {
    /// Starts a listener on a free port of loopback, with `policy`.
    async fn start(policy: Policy) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let policy = Arc::new(policy);
        let task = tokio::spawn(async move {
            // The drop of the set ends each connection when the listener ends.
            let mut connections = tokio::task::JoinSet::new();
            loop {
                while connections.try_join_next().is_some() {}
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let policy = Arc::clone(&policy);
                        connections.spawn(async move {
                            let _ = serve(stream, &policy).await;
                        });
                    }
                    // For example too many open files: wait, and try again.
                    Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                }
            }
        });
        Ok(Self {
            addr,
            _task: AbortOnDrop(task),
        })
    }

    fn proxy(&self) -> String {
        format!("socks5://{}", self.addr)
    }
}

/// The target of a SOCKS5 request.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// An IP address.
    Ip(IpAddr),
    /// A host name.
    Name(String),
}

/// The rule of one listener.
struct Policy {
    /// The [`host_key`] of the page host, which can be internal, or `None`.
    page: Option<String>,
    shared: Arc<Shared>,
}

impl Policy {
    fn is_page(&self, key: &str) -> bool {
        self.page.as_deref() == Some(key)
    }

    /// The address to connect to for `target` and `port`, or the SOCKS5
    /// reply code of the refusal.
    async fn address(&self, target: &Target, port: u16) -> Result<SocketAddr, u8> {
        let addresses = match target {
            Target::Ip(ip) => {
                if !self.is_page(&ip.to_string()) && internal_ip(*ip) {
                    return Err(reply::NOT_ALLOWED);
                }
                vec![*ip]
            }
            Target::Name(name) => {
                let key = host_key(name);
                let page = self.is_page(&key);
                if !page && internal_name(name) {
                    return Err(reply::NOT_ALLOWED);
                }
                let mapped: Vec<IpAddr> = self
                    .shared
                    .resolve
                    .iter()
                    .filter(|(host, _)| *host == key)
                    .map(|(_, address)| *address)
                    .collect();
                let addresses = if mapped.is_empty() {
                    tokio::net::lookup_host((name.as_str(), port))
                        .await
                        .map_err(|_| reply::HOST_UNREACHABLE)?
                        .map(|addr| addr.ip())
                        .collect()
                } else {
                    mapped
                };
                if page {
                    let mut pins = self
                        .shared
                        .pins
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    pinned(&mut pins, &key, addresses)?
                } else if addresses.iter().any(|address| internal_ip(*address)) {
                    return Err(reply::NOT_ALLOWED);
                } else {
                    addresses
                }
            }
        };
        addresses
            .first()
            .map(|address| SocketAddr::new(*address, port))
            .ok_or(reply::HOST_UNREACHABLE)
    }
}

/// The addresses of an answer for the page host `key` that the proxy can
/// use, as for the start host of a crawl. The first answer that is not
/// empty sets the internal addresses of the host in `pins`. A later answer
/// keeps its public addresses and the internal addresses of the first
/// answer.
///
/// # Errors
///
/// Returns the reply code of a refusal when no address of a later answer is
/// left, because all of them are new internal addresses.
fn pinned(
    pins: &mut HashMap<String, HashSet<IpAddr>>,
    key: &str,
    addresses: Vec<IpAddr>,
) -> Result<Vec<IpAddr>, u8> {
    if addresses.is_empty() {
        return Ok(addresses);
    }
    let Some(allowed) = pins.get(key) else {
        let internal = addresses
            .iter()
            .copied()
            .filter(|address| internal_ip(*address))
            .collect();
        pins.insert(key.to_owned(), internal);
        return Ok(addresses);
    };
    let kept: Vec<IpAddr> = addresses
        .into_iter()
        .filter(|address| !internal_ip(*address) || allowed.contains(address))
        .collect();
    if kept.is_empty() {
        Err(reply::NOT_ALLOWED)
    } else {
        Ok(kept)
    }
}

/// Serves one SOCKS5 connection of Chrome (RFC 1928), with no
/// authentication and the command CONNECT only.
async fn serve(mut client: TcpStream, policy: &Policy) -> io::Result<()> {
    let mut greeting = [0u8; 2];
    client.read_exact(&mut greeting).await?;
    if greeting[0] != 5 {
        return Ok(());
    }
    let mut methods = vec![0u8; usize::from(greeting[1])];
    client.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        // No acceptable method.
        return client.write_all(&[5, 0xFF]).await;
    }
    client.write_all(&[5, 0]).await?;
    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;
    if request[0] != 5 || request[1] != 1 {
        return answer(&mut client, reply::COMMAND_NOT_SUPPORTED).await;
    }
    let target = match request[3] {
        1 => {
            let mut ip = [0u8; 4];
            client.read_exact(&mut ip).await?;
            Target::Ip(IpAddr::V4(Ipv4Addr::from(ip)))
        }
        4 => {
            let mut ip = [0u8; 16];
            client.read_exact(&mut ip).await?;
            Target::Ip(IpAddr::V6(Ipv6Addr::from(ip)))
        }
        3 => {
            let mut length = [0u8; 1];
            client.read_exact(&mut length).await?;
            let mut name = vec![0u8; usize::from(length[0])];
            client.read_exact(&mut name).await?;
            match String::from_utf8(name) {
                Ok(name) => Target::Name(name),
                Err(_) => return answer(&mut client, reply::ADDRESS_NOT_SUPPORTED).await,
            }
        }
        _ => return answer(&mut client, reply::ADDRESS_NOT_SUPPORTED).await,
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port).await?;
    let port = u16::from_be_bytes(port);
    let address = match policy.address(&target, port).await {
        Ok(address) => address,
        Err(code) => return answer(&mut client, code).await,
    };
    let Ok(mut server) = TcpStream::connect(address).await else {
        return answer(&mut client, reply::REFUSED).await;
    };
    answer(&mut client, reply::SUCCEEDED).await?;
    tokio::io::copy_bidirectional(&mut client, &mut server).await?;
    Ok(())
}

/// Sends the SOCKS5 reply `code`, with an empty bound address.
async fn answer(client: &mut TcpStream, code: u8) -> io::Result<()> {
    client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> Target {
        Target::Ip(text.parse().unwrap())
    }

    fn shared(resolve: &[(&str, &str)]) -> Arc<Shared> {
        Arc::new(Shared {
            resolve: resolve
                .iter()
                .map(|(host, address)| (host_key(host), address.parse().unwrap()))
                .collect(),
            pins: Mutex::default(),
        })
    }

    fn policy(page: Option<&str>, shared: &Arc<Shared>) -> Policy {
        Policy {
            page: page.map(host_key),
            shared: Arc::clone(shared),
        }
    }

    #[tokio::test]
    async fn only_the_host_of_the_page_can_be_internal() {
        let shared = shared(&[("staging.example", "10.0.0.5")]);
        let staging = policy(Some("staging.example"), &shared);
        let loopback = policy(Some("[::1]"), &shared);

        // The page host, also with an internal address.
        assert_eq!(
            staging
                .address(&Target::Name("Staging.Example.".to_owned()), 443)
                .await,
            Ok("10.0.0.5:443".parse().unwrap())
        );
        assert_eq!(
            loopback.address(&ip("::1"), 80).await,
            Ok("[::1]:80".parse().unwrap())
        );
        // The page host of an other session is an other internal host.
        assert_eq!(
            loopback
                .address(&Target::Name("staging.example".to_owned()), 443)
                .await,
            Err(reply::NOT_ALLOWED)
        );
        assert_eq!(
            staging.address(&ip("::1"), 80).await,
            Err(reply::NOT_ALLOWED)
        );
        // An other internal host: an address, or a name of a local network.
        for target in [
            ip("127.0.0.1"),
            ip("169.254.169.254"),
            ip("192.168.1.1"),
            ip("::ffff:10.0.0.1"),
        ] {
            assert_eq!(
                staging.address(&target, 80).await,
                Err(reply::NOT_ALLOWED),
                "{target:?}"
            );
        }
        for name in [
            "localhost",
            "metadata.google.internal",
            "printer.local",
            "intranet",
        ] {
            let target = Target::Name(name.to_owned());
            assert_eq!(
                staging.address(&target, 80).await,
                Err(reply::NOT_ALLOWED),
                "{name}"
            );
        }
        // A public address passes.
        assert_eq!(
            staging.address(&ip("8.8.8.8"), 443).await,
            Ok("8.8.8.8:443".parse().unwrap())
        );
    }

    #[tokio::test]
    async fn a_mapping_to_an_internal_address_is_only_for_the_page_host() {
        let shared = shared(&[("cdn.example", "10.0.0.6")]);
        let target = Target::Name("cdn.example".to_owned());
        let other = policy(Some("www.example"), &shared);
        assert_eq!(other.address(&target, 443).await, Err(reply::NOT_ALLOWED));
        let none = policy(None, &shared);
        assert_eq!(none.address(&target, 443).await, Err(reply::NOT_ALLOWED));
    }

    #[test]
    fn a_page_host_keeps_the_internal_addresses_of_its_first_answer() {
        let addresses = |list: &[&str]| -> Vec<IpAddr> {
            list.iter()
                .map(|address| address.parse().unwrap())
                .collect()
        };
        let mut pins = HashMap::new();

        // A public first answer: a later internal answer does not pass.
        assert_eq!(
            pinned(&mut pins, "evil.example", addresses(&["8.8.8.8"])),
            Ok(addresses(&["8.8.8.8"]))
        );
        assert_eq!(
            pinned(&mut pins, "evil.example", addresses(&["192.168.1.1"])),
            Err(reply::NOT_ALLOWED)
        );
        assert_eq!(
            pinned(
                &mut pins,
                "evil.example",
                addresses(&["192.168.1.1", "8.8.4.4"])
            ),
            Ok(addresses(&["8.8.4.4"]))
        );
        // An internal first answer: only its addresses stay internal.
        assert_eq!(
            pinned(&mut pins, "staging.example", addresses(&["10.0.0.5"])),
            Ok(addresses(&["10.0.0.5"]))
        );
        assert_eq!(
            pinned(&mut pins, "staging.example", addresses(&["10.0.0.5"])),
            Ok(addresses(&["10.0.0.5"]))
        );
        assert_eq!(
            pinned(&mut pins, "staging.example", addresses(&["10.0.0.9"])),
            Err(reply::NOT_ALLOWED)
        );
    }

    /// A SOCKS5 CONNECT to the IPv4 address `ip` and `port` through the proxy
    /// `proxy` (`socks5://host:port`). It gives the reply code, and the open
    /// stream.
    async fn connect(proxy: &str, ip: Ipv4Addr, port: u16) -> (u8, TcpStream) {
        let addr = proxy.strip_prefix("socks5://").unwrap();
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(&[5, 1, 0]).await.unwrap();
        let mut method = [0u8; 2];
        stream.read_exact(&mut method).await.unwrap();
        assert_eq!(method, [5, 0]);
        let mut request = vec![5, 1, 0, 1];
        request.extend(ip.octets());
        request.extend(port.to_be_bytes());
        stream.write_all(&request).await.unwrap();
        let mut answer = [0u8; 10];
        stream.read_exact(&mut answer).await.unwrap();
        (answer[1], stream)
    }

    #[tokio::test]
    async fn a_session_tunnels_to_its_page_host_and_the_default_does_not() {
        let target = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = target.local_addr().unwrap().port();
        let echo = tokio::spawn(async move {
            let (mut stream, _) = target.accept().await.unwrap();
            let mut buffer = [0u8; 4];
            stream.read_exact(&mut buffer).await.unwrap();
            stream.write_all(&buffer).await.unwrap();
        });
        let guard = Guard::start(&[]).await.unwrap();

        // The default context has no page host, so loopback is internal.
        let (code, _) = connect(&guard.proxy(), Ipv4Addr::LOCALHOST, port).await;
        assert_eq!(code, reply::NOT_ALLOWED);

        let page = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        let session = guard.session(&page).await.unwrap();
        let (code, mut stream) = connect(&session.proxy(), Ipv4Addr::LOCALHOST, port).await;
        assert_eq!(code, reply::SUCCEEDED);
        stream.write_all(b"ping").await.unwrap();
        let mut back = [0u8; 4];
        stream.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"ping");
        echo.await.unwrap();

        // The session does not change the default context.
        let (code, _) = connect(&guard.proxy(), Ipv4Addr::LOCALHOST, port).await;
        assert_eq!(code, reply::NOT_ALLOWED);
    }
}
