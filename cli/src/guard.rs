//! The guard of the crawl against requests to internal services.
//!
//! A crawl starts on a host that the user names, and the user can name an
//! internal host, for example a staging site on `10.0.0.5` or `localhost`.
//! But a page of a site must not send the crawl to an other internal service,
//! for example a cloud metadata service. The guard has two parts:
//!
//! - The redirect policy ([`redirect_decision`]) checks the target URL of
//!   each redirect: its scheme, its host and port, and an IP address in the
//!   URL (b0011).
//! - The DNS resolver ([`GuardedResolver`]) checks the addresses that a host
//!   name resolves to, when the client connects (b0014). So a name that
//!   resolves to an internal address does not pass, also when the answer of
//!   DNS changes between two lookups.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use spider::reqwest::ClientBuilder;
use spider::reqwest::dns::{Addrs, Name, Resolve, Resolving};
use spider::reqwest::redirect::Policy;
use webdiff::url::Url;

/// Adds the guard to the client of the crawl that starts at `start`: the
/// redirect policy, and the DNS resolver around the DNS cache of `spider`.
/// `limit` is the redirect limit of `spider`.
pub fn apply(builder: ClientBuilder, start: &Url, limit: usize) -> ClientBuilder {
    let resolved_internal = Arc::new(AtomicBool::new(false));
    let resolver = GuardedResolver {
        inner: spider::utils::dns_cache::shared_dns_cache(),
        start_host: start.host_str().unwrap_or_default().to_owned(),
        start_internal: Arc::clone(&resolved_internal),
    };
    builder
        .redirect(redirect_policy(start, limit, resolved_internal))
        .dns_resolver(Arc::new(resolver))
}

/// A DNS resolver that refuses an internal address for each host other than
/// the start host (b0014).
///
/// The client calls the resolver for each new connection to a host name,
/// not for an IP address in the URL. The redirect policy checks those. The
/// resolver also records whether the start host resolves to an internal
/// address, so the redirect policy can treat an other port of that host as
/// an other internal service.
struct GuardedResolver {
    /// The resolver that does the lookup: the DNS cache of `spider`.
    inner: Arc<dyn Resolve>,
    /// The host of the start URL. Its addresses can be internal.
    start_host: String,
    /// Set to true when the start host resolves to an internal address.
    start_internal: Arc<AtomicBool>,
}

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let start = host.eq_ignore_ascii_case(&self.start_host);
        let inner = Arc::clone(&self.inner);
        let start_internal = Arc::clone(&self.start_internal);
        Box::pin(async move {
            let addrs: Vec<std::net::SocketAddr> = inner.resolve(name).await?.collect();
            let internal = addrs.iter().any(|addr| internal_ip(addr.ip()));
            if start {
                if internal {
                    start_internal.store(true, Ordering::Release);
                }
            } else if internal {
                return Err(format!(
                    "the host {host} resolves to an internal address, and it is not the start host"
                )
                .into());
            }
            let addrs: Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

/// True when `ip` is not a public unicast address (see [`internal_v4`] and
/// [`internal_v6`]).
fn internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => internal_v4(ip),
        IpAddr::V6(ip) => internal_v6(ip),
    }
}

/// The decision of the redirect policy for one redirect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Redirect {
    /// Follow the redirect.
    Follow,
    /// Refuse the redirect, with the reason.
    Refuse(&'static str),
}

/// Decides about a redirect to `target` in a crawl that started at `start`.
///
/// `start_internal` is true when the start host is internal, by its address
/// or by the addresses of its name (see [`GuardedResolver`]).
///
/// `chain` is the number of URLs that the redirect chain requested so far,
/// with the first URL. So it is 1 at the first redirect, as
/// `Attempt::previous` of reqwest gives it. With `limit` 7, the chain can
/// have 7 redirects.
///
/// The default policy of `spider` refuses each redirect to a loopback or
/// private address, also inside the host of the crawl (b0011). A staging
/// site on an internal address then loses each page behind a redirect. This
/// policy follows a redirect on the host and the port of the crawl (see
/// [`same_service`]), also when they are internal. It keeps the guard of
/// `spider` against a redirect to an other internal service, for example a
/// cloud metadata service, or an other port of the same host.
fn redirect_decision(
    start: &Url,
    target: &Url,
    chain: usize,
    limit: usize,
    start_internal: bool,
) -> Redirect {
    if chain > limit {
        return Redirect::Refuse("too many redirects");
    }
    if !matches!(target.scheme(), "http" | "https") {
        return Redirect::Refuse("a redirect to a scheme other than http and https");
    }
    if same_service(start, target) {
        return Redirect::Follow;
    }
    // An other port of the start host is an other site. When the start host
    // is internal, also by the addresses of its name, that site is an other
    // internal service.
    let start_host = target.host_str() == start.host_str();
    if is_internal(target) || (start_host && start_internal) {
        return Redirect::Refuse("a redirect to an other internal service");
    }
    Redirect::Follow
}

/// True when `target` is on the host and the port of `start`.
///
/// An other port of the same host is an other site: an old site and a new
/// site can run on one host, and an other port can be an other service, for
/// example the Docker API on port 2375. So a redirect from `http` to `https`
/// on an internal host (port 80 to port 443) leaves the site, too.
fn same_service(start: &Url, target: &Url) -> bool {
    start.host_str().is_some()
        && target.host_str() == start.host_str()
        && target.port_or_known_default() == start.port_or_known_default()
}

/// The redirect policy of the crawl that starts at `start`, with the decision
/// of [`redirect_decision`]. `resolved_internal` is the record of
/// [`GuardedResolver`] for the start host.
fn redirect_policy(start: &Url, limit: usize, resolved_internal: Arc<AtomicBool>) -> Policy {
    let start = start.clone();
    let literal_internal = is_internal(&start);
    Policy::custom(move |attempt| {
        let start_internal = literal_internal || resolved_internal.load(Ordering::Acquire);
        match redirect_decision(
            &start,
            attempt.url(),
            attempt.previous().len(),
            limit,
            start_internal,
        ) {
            Redirect::Follow => attempt.follow(),
            Redirect::Refuse(reason) => attempt.error(reason),
        }
    })
}

/// True when the host of `url` is an internal address: an address that is
/// not a public unicast address, `localhost`, or a cloud metadata host.
///
/// The check is wider than the redirect guard of `spider`. It also covers
/// the shared address space, the reserved and multicast ranges, and IPv4
/// addresses inside IPv6 (IPv4-mapped, IPv4-compatible, NAT64, and 6to4).
/// It looks only at the host of the URL. [`GuardedResolver`] checks the
/// addresses that a host name resolves to (b0014).
fn is_internal(url: &Url) -> bool {
    use webdiff::url::Host;

    match url.host() {
        None => true,
        Some(Host::Ipv4(ip)) => internal_v4(ip),
        Some(Host::Ipv6(ip)) => internal_v6(ip),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // A single label (`metadata`, `intranet`) is a name of the local
            // network. `.internal` and `.local` are names of private networks,
            // for example `metadata.google.internal` and
            // `instance-data.ec2.internal`.
            !name.contains('.')
                || name.ends_with(".localhost")
                || name.ends_with(".internal")
                || name.ends_with(".local")
                || name == "metadata.goog"
        }
    }
}

/// True when `ip` is not a public unicast IPv4 address.
fn internal_v4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        // 0.0.0.0/8, "this network".
        || a == 0
        // 100.64.0.0/10, the shared address space of carrier-grade NAT.
        || (a == 100 && (64..128).contains(&b))
        // 192.0.0.0/24, the IETF protocol assignments.
        || (a == 192 && b == 0 && c == 0)
        // 198.18.0.0/15, the benchmark networks.
        || (a == 198 && (b == 18 || b == 19))
        // 240.0.0.0/4, reserved.
        || a >= 240
}

/// True when `ip` is not a public unicast IPv6 address, or when it holds an
/// IPv4 address that is internal.
fn internal_v6(ip: std::net::Ipv6Addr) -> bool {
    let segments = ip.segments();
    let embedded_v4 = |high: u16, low: u16| {
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        std::net::Ipv4Addr::new(a, b, c, d)
    };
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
        || ip.is_multicast()
        // fec0::/10, the deprecated site-local addresses.
        || (segments[0] & 0xffc0) == 0xfec0
        // ::ffff:a.b.c.d, IPv4-mapped.
        || ip.to_ipv4_mapped().is_some_and(internal_v4)
        // ::a.b.c.d, IPv4-compatible (deprecated).
        || (segments[..6] == [0; 6] && internal_v4(embedded_v4(segments[6], segments[7])))
        // 64:ff9b::/96, NAT64.
        || (segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
            && internal_v4(embedded_v4(segments[6], segments[7])))
        // 64:ff9b:1::/48, the local-use NAT64 prefix (RFC 8215).
        || (segments[..3] == [0x64, 0xff9b, 1]
            && internal_v4(embedded_v4(segments[6], segments[7])))
        // 2001:db8::/32, documentation.
        || segments[..2] == [0x2001, 0xdb8]
        // 100::/64, discard only.
        || segments[..4] == [0x100, 0, 0, 0]
        // 2002::/16, 6to4: the IPv4 address is in the bits 16 to 47.
        || (segments[0] == 0x2002 && internal_v4(embedded_v4(segments[1], segments[2])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// The decision for the first redirect of a chain, from a start host
    /// whose name does not resolve to an internal address.
    fn first(start: &str, target: &str) -> Redirect {
        redirect_decision(&url(start), &url(target), 1, 7, is_internal(&url(start)))
    }

    #[test]
    fn a_redirect_on_the_host_and_port_of_the_crawl_is_followed_also_when_internal() {
        for (start, target) in [
            (
                "http://127.0.0.1:9102/",
                "http://127.0.0.1:9102/de/products/",
            ),
            ("https://10.0.0.5/", "https://10.0.0.5/start"),
            ("http://localhost:8080/", "http://localhost:8080/a"),
            (
                "https://www.new.example/",
                "https://www.new.example/about.html",
            ),
        ] {
            assert_eq!(first(start, target), Redirect::Follow, "{target}");
        }
    }

    #[test]
    fn an_other_port_of_the_same_internal_host_is_an_other_site() {
        for (start, target) in [
            (
                "http://10.0.0.5:8080/",
                "http://10.0.0.5:2375/containers/json",
            ),
            ("http://127.0.0.1:9101/", "http://127.0.0.1:9102/"),
            ("http://10.0.0.5/", "https://10.0.0.5/"),
        ] {
            assert!(
                matches!(first(start, target), Redirect::Refuse(_)),
                "{start} -> {target}"
            );
        }
    }

    #[test]
    fn a_redirect_to_an_internal_address_of_an_other_host_is_refused() {
        for target in [
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.10/",
            "http://localhost/",
            "http://app.localhost/",
            "http://metadata/computeMetadata/v1/",
            "http://instance-data/latest/meta-data/",
            "http://instance-data.ec2.internal/",
            "http://metadata.google.internal/",
            "http://printer.local/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "http://0.0.0.0/",
            "http://100.64.0.1/",
            "http://100.127.255.254/",
            "http://192.0.0.8/",
            "http://198.18.0.1/",
            "http://198.19.255.1/",
            "http://240.0.0.1/",
            "http://224.0.0.251/",
            "http://192.0.2.10/",
            "http://[ff02::1]/",
            "http://[fec0::1]/",
            "http://[2001:db8::1]/",
            "http://[100::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::127.0.0.1]/",
            "http://[64:ff9b::a9fe:a9fe]/",
            "http://[64:ff9b:1::a9fe:a9fe]/",
            "http://[2002:a9fe:a9fe::1]/",
            "http://[2002:c0a8:0101::1]/",
        ] {
            assert!(
                matches!(
                    first("https://www.new.example/", target),
                    Redirect::Refuse(_)
                ),
                "{target}"
            );
        }
        // Also from one internal host to an other.
        assert!(matches!(
            first("http://127.0.0.1/", "http://localhost/"),
            Redirect::Refuse(_)
        ));
    }

    #[test]
    fn public_addresses_are_not_internal() {
        for target in [
            "http://8.8.8.8/",
            "http://100.63.255.255/",
            "http://100.128.0.1/",
            "http://198.20.0.1/",
            "http://192.0.1.1/",
            "http://www.new.example/",
            "http://[2001:4860:4860::8888]/",
            "http://[64:ff9b::808:808]/",
            "http://[2002:808:808::1]/",
        ] {
            assert!(!is_internal(&url(target)), "{target}");
        }
    }

    #[test]
    fn a_redirect_to_a_public_host_is_followed() {
        assert_eq!(
            first("https://new.example/", "https://www.new.example/"),
            Redirect::Follow
        );
        assert_eq!(
            first("http://127.0.0.1/", "https://www.new.example/"),
            Redirect::Follow
        );
        // An other port of a public host is public, too.
        assert_eq!(
            first("https://new.example/", "https://new.example:8443/"),
            Redirect::Follow
        );
    }

    #[test]
    fn the_limit_and_the_scheme_refuse_a_redirect() {
        let (start, target) = (url("http://a.example/"), url("http://a.example/x"));
        // The chain holds the first URL, so 8 URLs are 7 redirects.
        assert_eq!(
            redirect_decision(&start, &target, 7, 7, false),
            Redirect::Follow
        );
        assert_eq!(
            redirect_decision(&start, &target, 8, 7, false),
            Redirect::Refuse("too many redirects")
        );
        assert!(matches!(
            first("http://a.example/", "ftp://a.example/x"),
            Redirect::Refuse(_)
        ));
    }

    #[test]
    fn an_other_port_of_a_start_name_with_an_internal_address_is_refused() {
        // staging.company.example resolves to 10.0.0.5 in the company DNS.
        let start = url("http://staging.company.example:8080/");
        let other_port = url("http://staging.company.example:2375/containers/json");
        let same_port = url("http://staging.company.example:8080/login");

        assert!(matches!(
            redirect_decision(&start, &other_port, 1, 7, true),
            Redirect::Refuse(_)
        ));
        assert_eq!(
            redirect_decision(&start, &same_port, 1, 7, true),
            Redirect::Follow
        );
        // With a public address, an other port is a public site.
        assert_eq!(
            redirect_decision(&start, &other_port, 1, 7, false),
            Redirect::Follow
        );
    }

    /// A resolver that gives fixed addresses for each name.
    struct Fixed(Vec<IpAddr>);

    impl Resolve for Fixed {
        fn resolve(&self, _name: Name) -> Resolving {
            let addrs: Vec<std::net::SocketAddr> = self
                .0
                .iter()
                .map(|ip| std::net::SocketAddr::new(*ip, 0))
                .collect();
            Box::pin(async move {
                let addrs: Addrs = Box::new(addrs.into_iter());
                Ok(addrs)
            })
        }
    }

    /// A guarded resolver for the start host `start.example`, around a
    /// resolver that gives `ips`.
    fn guarded(ips: &[&str]) -> GuardedResolver {
        GuardedResolver {
            inner: Arc::new(Fixed(ips.iter().map(|ip| ip.parse().unwrap()).collect())),
            start_host: "start.example".to_owned(),
            start_internal: Arc::new(AtomicBool::new(false)),
        }
    }

    async fn lookup(resolver: &GuardedResolver, host: &str) -> Result<Vec<IpAddr>, String> {
        match resolver.resolve(host.parse().unwrap()).await {
            Ok(addrs) => Ok(addrs.map(|addr| addr.ip()).collect()),
            Err(error) => Err(error.to_string()),
        }
    }

    #[tokio::test]
    async fn a_name_that_resolves_to_an_internal_address_is_refused() {
        // For example DNS rebinding, or a name that points to the metadata
        // service.
        let resolver = guarded(&["169.254.169.254"]);
        let error = lookup(&resolver, "internal.attacker.example")
            .await
            .unwrap_err();
        assert!(error.contains("resolves to an internal address"), "{error}");

        // One internal address in the answer is enough.
        let resolver = guarded(&["93.184.215.14", "10.0.0.7"]);
        assert!(lookup(&resolver, "mixed.example").await.is_err());
    }

    #[tokio::test]
    async fn a_name_with_public_addresses_passes() {
        let resolver = guarded(&["93.184.215.14", "2606:2800:21f:cb07:6820:80da:af6b:8b2c"]);
        let ips = lookup(&resolver, "www.new.example").await.unwrap();
        assert_eq!(ips.len(), 2);
        assert!(!resolver.start_internal.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn the_start_host_can_be_internal_and_the_resolver_records_it() {
        let resolver = guarded(&["10.0.0.5"]);
        let ips = lookup(&resolver, "START.example").await.unwrap();
        assert_eq!(ips, ["10.0.0.5".parse::<IpAddr>().unwrap()]);
        assert!(resolver.start_internal.load(Ordering::Acquire));
    }
}
