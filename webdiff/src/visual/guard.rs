//! The network guard of Chrome (f0012), against requests to internal
//! services, with the rule of the guard of the crawl.
//!
//! A page can load a resource from each host, for example an image or a
//! frame of `http://192.168.1.1/` or of a cloud metadata service. A
//! screenshot would then show an internal page. So each connection of Chrome
//! goes through a SOCKS5 proxy of webdiff on loopback:
//!
//! - The host of a page that the browser takes a screenshot of can be
//!   internal, for example a staging site on `10.0.0.5`, as the start host of
//!   a crawl.
//! - A connection to an other host fails when the host is a name of a local
//!   network, or when one of its addresses is internal (`crate::address`).
//! - The proxy resolves each name itself, with the mappings of
//!   [`Options::resolve`](super::Options::resolve), and connects to the
//!   address that it checked. So a second DNS answer (DNS rebinding) cannot
//!   pass.
//!
//! Chrome sends each TCP connection through the proxy: HTTP, HTTPS, and
//! WebSocket, also of a frame or a worker. HTTPS stays end to end. Chrome
//! sends QUIC and the UDP of WebRTC not through a SOCKS proxy, so Chrome
//! starts with neither.

use std::collections::HashSet;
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

/// The guard of one browser: the proxy, and its rule.
pub(super) struct Guard {
    addr: SocketAddr,
    policy: Arc<Policy>,
    _task: AbortOnDrop,
}

impl Guard {
    /// Starts the proxy on a free port of loopback, with the mappings
    /// `resolve`.
    pub(super) async fn start(resolve: &[(String, IpAddr)]) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let policy = Arc::new(Policy::new(resolve));
        let shared = Arc::clone(&policy);
        let task = tokio::spawn(async move {
            // The drop of the set ends each connection when the guard ends.
            let mut connections = tokio::task::JoinSet::new();
            loop {
                while connections.try_join_next().is_some() {}
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let policy = Arc::clone(&shared);
                        connections.spawn(async move {
                            let _ = serve(stream, &policy).await;
                        });
                    }
                    // For example too many open files: wait, and go on.
                    Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                }
            }
        });
        Ok(Self {
            addr,
            policy,
            _task: AbortOnDrop(task),
        })
    }

    /// The proxy for the option `--proxy-server` of Chrome.
    pub(super) fn proxy(&self) -> String {
        format!("socks5://{}", self.addr)
    }

    /// Lets the host of `url`, a page of a screenshot, be internal.
    pub(super) fn allow(&self, url: &Url) {
        if let Some(host) = url.host_str() {
            self.policy.allow(host);
        }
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

/// The rule of the guard.
struct Policy {
    /// The hosts of the pages of the screenshots, as [`host_key`] gives
    /// them. They can be internal.
    pages: Mutex<HashSet<String>>,
    /// The mappings of `Options::resolve`, by the [`host_key`] of the host.
    resolve: Vec<(String, IpAddr)>,
}

impl Policy {
    fn new(resolve: &[(String, IpAddr)]) -> Self {
        Self {
            pages: Mutex::default(),
            resolve: resolve
                .iter()
                .map(|(host, address)| (host_key(host), *address))
                .collect(),
        }
    }

    fn allow(&self, host: &str) {
        self.pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(host_key(host));
    }

    fn is_page(&self, key: &str) -> bool {
        self.pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(key)
    }

    /// The address to connect to for `target` and `port`, or the SOCKS5
    /// reply code of the refusal.
    async fn address(&self, target: &Target, port: u16) -> Result<SocketAddr, u8> {
        let (page, addresses) = match target {
            Target::Ip(ip) => (self.is_page(&ip.to_string()), vec![*ip]),
            Target::Name(name) => {
                let key = host_key(name);
                let page = self.is_page(&key);
                if !page && internal_name(name) {
                    return Err(reply::NOT_ALLOWED);
                }
                let mapped: Vec<IpAddr> = self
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
                (page, addresses)
            }
        };
        if !page && addresses.iter().any(|address| internal_ip(*address)) {
            return Err(reply::NOT_ALLOWED);
        }
        addresses
            .first()
            .map(|address| SocketAddr::new(*address, port))
            .ok_or(reply::HOST_UNREACHABLE)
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

    #[tokio::test]
    async fn only_the_host_of_a_page_can_be_internal() {
        let policy = Policy::new(&[("staging.example".to_owned(), "10.0.0.5".parse().unwrap())]);
        policy.allow("staging.example");
        policy.allow("[::1]");

        // The page hosts, also with an internal address.
        assert_eq!(
            policy
                .address(&Target::Name("Staging.Example.".to_owned()), 443)
                .await,
            Ok("10.0.0.5:443".parse().unwrap())
        );
        assert_eq!(
            policy.address(&ip("::1"), 80).await,
            Ok("[::1]:80".parse().unwrap())
        );
        // An other internal host: an address, or a name of a local network.
        for target in [
            ip("127.0.0.1"),
            ip("169.254.169.254"),
            ip("192.168.1.1"),
            ip("::ffff:10.0.0.1"),
        ] {
            assert_eq!(
                policy.address(&target, 80).await,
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
                policy.address(&target, 80).await,
                Err(reply::NOT_ALLOWED),
                "{name}"
            );
        }
        // A public address passes.
        assert_eq!(
            policy.address(&ip("8.8.8.8"), 443).await,
            Ok("8.8.8.8:443".parse().unwrap())
        );
    }

    #[tokio::test]
    async fn a_mapping_to_an_internal_address_is_only_for_a_page_host() {
        let policy = Policy::new(&[("cdn.example".to_owned(), "10.0.0.6".parse().unwrap())]);
        let target = Target::Name("cdn.example".to_owned());
        assert_eq!(policy.address(&target, 443).await, Err(reply::NOT_ALLOWED));
    }

    /// A SOCKS5 CONNECT to the IPv4 address `ip` and `port` through the proxy
    /// at `proxy`. It gives the reply code, and the open stream.
    async fn connect(proxy: SocketAddr, ip: Ipv4Addr, port: u16) -> (u8, TcpStream) {
        let mut stream = TcpStream::connect(proxy).await.unwrap();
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
    async fn the_proxy_tunnels_to_a_page_host_and_refuses_an_other() {
        let target = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = target.local_addr().unwrap().port();
        let echo = tokio::spawn(async move {
            let (mut stream, _) = target.accept().await.unwrap();
            let mut buffer = [0u8; 4];
            stream.read_exact(&mut buffer).await.unwrap();
            stream.write_all(&buffer).await.unwrap();
        });
        let guard = Guard::start(&[]).await.unwrap();

        // Before a screenshot of a page on 127.0.0.1, loopback is internal.
        let (code, _) = connect(guard.addr, Ipv4Addr::LOCALHOST, port).await;
        assert_eq!(code, reply::NOT_ALLOWED);

        guard.allow(&Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap());
        let (code, mut stream) = connect(guard.addr, Ipv4Addr::LOCALHOST, port).await;
        assert_eq!(code, reply::SUCCEEDED);
        stream.write_all(b"ping").await.unwrap();
        let mut back = [0u8; 4];
        stream.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"ping");
        echo.await.unwrap();
    }
}
