//! The guard of the crawl against requests to internal services.
//!
//! A crawl starts on a host that the user names. The user can name an
//! internal host, for example a staging site on `10.0.0.5` or `localhost`.
//! But a page of a site must not send the crawl to an other internal service,
//! for example a cloud metadata service. The guard has two parts:
//!
//! - The redirect policy ([`redirect_decision`]) checks the target URL of
//!   each redirect: its scheme, its host and port, and an IP address in the
//!   URL (b0011).
//! - The DNS resolver ([`GuardedResolver`]) checks the addresses that a host
//!   name resolves to, when the client connects (b0014). So a name that
//!   resolves to an internal address does not pass. A start host that
//!   resolved to public addresses cannot change to an internal address.
//!
//! Through a proxy, the proxy resolves the names of the targets, so only
//! the redirect policy applies (see [`proxy_hosts`]).

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use spider::reqwest::ClientBuilder;
use spider::reqwest::dns::{Addrs, Name, Resolve, Resolving};
use spider::reqwest::redirect::Policy;
use webdiff::url::{Host, Url};

/// Adds the guard to the client of the crawl that starts at `start`: the
/// redirect policy, and the DNS resolver around the DNS cache of `spider`.
/// `limit` is the redirect limit of `spider`.
pub fn apply(builder: ClientBuilder, start: &Url, limit: usize) -> ClientBuilder {
    apply_with(
        builder,
        start,
        limit,
        spider::utils::dns_cache::shared_dns_cache(),
        proxy_hosts(),
    )
}

/// [`apply`] with a given inner resolver and given proxy hosts, for the
/// tests. The redirect policy and the resolver share one record of the
/// start host.
fn apply_with(
    builder: ClientBuilder,
    start: &Url,
    limit: usize,
    inner: Arc<dyn Resolve>,
    proxy_hosts: Vec<String>,
) -> ClientBuilder {
    let proxy_hosts: Vec<String> = proxy_hosts.iter().map(|host| host_key(host)).collect();
    let start_class = Arc::new(AtomicU8::new(UNKNOWN));
    let proxy_addrs = Arc::new(Mutex::new(literal_proxy_addrs(&proxy_hosts)));
    let resolver = GuardedResolver {
        inner,
        start_host: host_key(start.host_str().unwrap_or_default()),
        start_class: Arc::clone(&start_class),
        proxy_hosts: proxy_hosts.clone(),
        proxy_addrs: Arc::clone(&proxy_addrs),
    };
    builder
        .redirect(redirect_policy(
            start,
            limit,
            start_class,
            proxy_hosts,
            proxy_addrs,
        ))
        .dns_resolver(Arc::new(resolver))
}

/// The hosts of the proxies that the client uses: from `HTTP_PROXY`,
/// `HTTPS_PROXY`, and `ALL_PROXY`, and from the proxy settings of the system.
///
/// reqwest finds its proxies with the same matcher of `hyper-util`. Through
/// a proxy, the client resolves only the proxy host, and the proxy resolves
/// the target. So the resolver lets the proxy hosts pass, and it cannot
/// check the targets.
fn proxy_hosts() -> Vec<String> {
    let matcher = hyper_util::client::proxy::matcher::Matcher::from_system();
    let mut hosts = Vec::new();
    for sample in ["http://webdiff.invalid/", "https://webdiff.invalid/"] {
        let Ok(uri) = sample.parse::<http::Uri>() else {
            continue;
        };
        let host = matcher
            .intercept(&uri)
            .and_then(|intercept| intercept.uri().host().map(host_key));
        if let Some(host) = host
            && !hosts.contains(&host)
        {
            hosts.push(host);
        }
    }
    hosts
}

/// The addresses of the proxy hosts that are IP addresses, in all their
/// forms (see [`ip_forms`]). Such a proxy needs no lookup, so the resolver
/// never records its address.
fn literal_proxy_addrs(proxy_hosts: &[String]) -> HashSet<IpAddr> {
    proxy_hosts
        .iter()
        .filter_map(|host| host.parse::<IpAddr>().ok())
        .flat_map(ip_forms)
        .collect()
}

/// The form of a host for a comparison: lower case, with no brackets around
/// an IPv6 address, and with no final dot. So `PROXY.corp.`, `proxy.corp`,
/// and `[::1]` compare as `proxy.corp` and `::1`.
fn host_key(host: &str) -> String {
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// The class of the start host is not known yet.
const UNKNOWN: u8 = 0;
/// The first answer for the start host had only public addresses.
const PUBLIC: u8 = 1;
/// The first answer for the start host had an internal address.
const INTERNAL: u8 = 2;

/// A DNS resolver that refuses an internal address for each host other than
/// the start host (b0014).
///
/// The client calls the resolver for each new connection to a host name,
/// not for an IP address in the URL. The redirect policy checks those.
///
/// The start host can be internal, but its class cannot change. The first
/// answer sets the class. When it was public, a later internal answer is DNS
/// rebinding, and the resolver refuses it. The redirect policy reads the
/// class: an other port of an internal start host is an other internal
/// service.
struct GuardedResolver {
    /// The resolver that does the lookup: the DNS cache of `spider`.
    inner: Arc<dyn Resolve>,
    /// The host of the start URL, as [`host_key`] gives it.
    start_host: String,
    /// The class of the start host: [`UNKNOWN`], [`PUBLIC`], or [`INTERNAL`].
    start_class: Arc<AtomicU8>,
    /// The hosts of the proxies (see [`proxy_hosts`]), as [`host_key`] gives
    /// them. They pass with no check.
    proxy_hosts: Vec<String>,
    /// The addresses of the proxy hosts, as the lookups gave them. The
    /// redirect policy refuses a redirect to one of them. The client resolves
    /// a proxy host before its first request, so the record is complete
    /// before the first redirect.
    proxy_addrs: Arc<Mutex<HashSet<IpAddr>>>,
}

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = host_key(name.as_str());
        let start = host == self.start_host;
        let proxy = self.proxy_hosts.contains(&host);
        let inner = Arc::clone(&self.inner);
        let start_class = Arc::clone(&self.start_class);
        let proxy_addrs = Arc::clone(&self.proxy_addrs);
        Box::pin(async move {
            let addrs: Vec<std::net::SocketAddr> = inner.resolve(name).await?.collect();
            let internal = addrs.iter().any(|addr| internal_ip(addr.ip()));
            if proxy {
                // The proxy resolves the target. See `proxy_hosts`.
                proxy_addrs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend(addrs.iter().flat_map(|addr| ip_forms(addr.ip())));
            } else if start {
                let class = if internal { INTERNAL } else { PUBLIC };
                let first = start_class
                    .compare_exchange(UNKNOWN, class, Ordering::AcqRel, Ordering::Acquire)
                    .unwrap_or_else(|known| known);
                if first == PUBLIC && internal {
                    return Err(format!(
                        "the start host {host} resolved to public addresses first, and now to an internal address"
                    )
                    .into());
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

/// The rules of the redirect policy of one crawl.
struct Rules<'a> {
    /// The start URL of the crawl.
    start: &'a Url,
    /// The redirect limit of `spider`.
    limit: usize,
    /// True when the start host is internal: by the IP address in its URL,
    /// or by the addresses of its name (see [`GuardedResolver`]).
    start_internal: bool,
    /// The proxy hosts (see [`proxy_hosts`]), as [`host_key`] gives them.
    proxy_hosts: &'a [String],
    /// The addresses of the proxy hosts (see [`GuardedResolver`]).
    proxy_addrs: &'a HashSet<IpAddr>,
}

/// Decides about a redirect to `target` with `rules`.
///
/// `chain` is the number of URLs that the redirect chain requested so far,
/// with the first URL. So it is 1 at the first redirect, as
/// `Attempt::previous` of reqwest gives it. With a limit of 7, the chain can
/// have 7 redirects.
///
/// The default policy of `spider` refuses each redirect to a loopback or
/// private address, also inside the host of the crawl (b0011). A staging
/// site on an internal address then loses each page behind a redirect. This
/// policy follows a redirect on the scheme, the host, and the port of the
/// crawl (see [`same_service`]), also when they are internal. It refuses a
/// redirect to an other internal service, for example a cloud metadata
/// service, or an other port of the same host.
///
/// It also refuses a redirect to a proxy host. The resolver lets the proxy
/// hosts pass with no check, so a page could otherwise send the crawl to an
/// other service on the proxy host.
fn redirect_decision(rules: &Rules<'_>, target: &Url, chain: usize) -> Redirect {
    if chain > rules.limit {
        return Redirect::Refuse("too many redirects");
    }
    if !matches!(target.scheme(), "http" | "https") {
        return Redirect::Refuse("a redirect to a scheme other than http and https");
    }
    if same_service(rules.start, target) {
        return Redirect::Follow;
    }
    let host = host_key(target.host_str().unwrap_or_default());
    let target_ip = match target.host() {
        Some(Host::Ipv4(ip)) => Some(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => Some(IpAddr::V6(ip)),
        _ => None,
    };
    let proxy_addr = target_ip.is_some_and(|ip| {
        ip_forms(ip)
            .iter()
            .any(|form| rules.proxy_addrs.contains(form))
    });
    if rules.proxy_hosts.contains(&host) || proxy_addr {
        return Redirect::Refuse("a redirect to a proxy host");
    }
    // An other port of the start host is an other site. When the start host
    // is internal, also by the addresses of its name, that site is an other
    // internal service.
    if is_internal(target) || (same_host(rules.start, target) && rules.start_internal) {
        return Redirect::Refuse("a redirect to an other internal service");
    }
    Redirect::Follow
}

/// True when `target` has the scheme, the host, and the port of `start`.
///
/// The user decided that an other port or an other scheme of the same host
/// is an other site. An old site and a new site can run on one host, and an
/// other port can be an other service, for example the Docker API on port
/// 2375. So a redirect from `http` to `https` on an internal host leaves the
/// site, too.
fn same_service(start: &Url, target: &Url) -> bool {
    start.host_str().is_some()
        && target.scheme() == start.scheme()
        && same_host(start, target)
        && target.port_or_known_default() == start.port_or_known_default()
}

/// True when `a` and `b` have the same host, in the form of [`host_key`].
/// The resolver compares host names in the same form, so the two checks
/// agree, for example on a name with a final dot.
fn same_host(a: &Url, b: &Url) -> bool {
    match (a.host_str(), b.host_str()) {
        (Some(a), Some(b)) => host_key(a) == host_key(b),
        _ => false,
    }
}

/// The redirect policy of the crawl that starts at `start`, with the decision
/// of [`redirect_decision`]. `start_class` is the class of the start host,
/// from [`GuardedResolver`].
fn redirect_policy(
    start: &Url,
    limit: usize,
    start_class: Arc<AtomicU8>,
    proxy_hosts: Vec<String>,
    proxy_addrs: Arc<Mutex<HashSet<IpAddr>>>,
) -> Policy {
    let start = start.clone();
    let literal_internal = is_internal(&start);
    Policy::custom(move |attempt| {
        let proxy_addrs = proxy_addrs.lock().unwrap_or_else(PoisonError::into_inner);
        let rules = Rules {
            start: &start,
            limit,
            start_internal: literal_internal || start_class.load(Ordering::Acquire) == INTERNAL,
            proxy_hosts: &proxy_hosts,
            proxy_addrs: &proxy_addrs,
        };
        match redirect_decision(&rules, attempt.url(), attempt.previous().len()) {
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
/// IPv4 address that is internal (see [`embedded_v4`]).
fn internal_v6(ip: std::net::Ipv6Addr) -> bool {
    let segments = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
        || ip.is_multicast()
        // fec0::/10, the deprecated site-local addresses.
        || (segments[0] & 0xffc0) == 0xfec0
        // 2001:db8::/32, documentation.
        || segments[..2] == [0x2001, 0xdb8]
        // 100::/64, discard only.
        || segments[..4] == [0x100, 0, 0, 0]
        || embedded_v4(ip).is_some_and(internal_v4)
}

/// The IPv4 address inside the IPv6 address `ip`, or `None`. The forms are
/// IPv4-mapped (`::ffff:a.b.c.d`), IPv4-compatible (`::a.b.c.d`), NAT64
/// (`64:ff9b::/96`, and the local-use prefix `64:ff9b:1::/48` of RFC 8215),
/// and 6to4 (`2002::/16`, with the IPv4 address in the bits 16 to 47).
fn embedded_v4(ip: std::net::Ipv6Addr) -> Option<std::net::Ipv4Addr> {
    let segments = ip.segments();
    let v4 = |high: u16, low: u16| {
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        std::net::Ipv4Addr::new(a, b, c, d)
    };
    if let Some(mapped) = ip.to_ipv4_mapped() {
        Some(mapped)
    } else if segments[..6] == [0; 6]
        || segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
        || segments[..3] == [0x64, 0xff9b, 1]
    {
        Some(v4(segments[6], segments[7]))
    } else if segments[0] == 0x2002 {
        Some(v4(segments[1], segments[2]))
    } else {
        None
    }
}

/// `ip` and the IPv4 address inside it, when it has one (see
/// [`embedded_v4`]). The proxy addresses compare in these forms, so
/// `::ffff:203.0.113.5` is the proxy address `203.0.113.5`.
fn ip_forms(ip: IpAddr) -> Vec<IpAddr> {
    match ip {
        IpAddr::V4(_) => vec![ip],
        IpAddr::V6(v6) => std::iter::once(ip)
            .chain(embedded_v4(v6).map(IpAddr::V4))
            .collect(),
    }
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
        let start = url(start);
        decide(&start, target, 1, is_internal(&start))
    }

    /// The decision for a redirect to `target` after `chain` URLs, with the
    /// proxy host `proxy.example`.
    fn decide(start: &Url, target: &str, chain: usize, start_internal: bool) -> Redirect {
        let proxy_hosts = ["proxy.example".to_owned(), "2606:4700::1111".to_owned()];
        let proxy_addrs = HashSet::from(["203.0.113.5".parse().unwrap()]);
        let rules = Rules {
            start,
            limit: 7,
            start_internal,
            proxy_hosts: &proxy_hosts,
            proxy_addrs: &proxy_addrs,
        };
        redirect_decision(&rules, &url(target), chain)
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
        let start = url("http://a.example/");
        // The chain holds the first URL, so 8 URLs are 7 redirects.
        assert_eq!(
            decide(&start, "http://a.example/x", 7, false),
            Redirect::Follow
        );
        assert_eq!(
            decide(&start, "http://a.example/x", 8, false),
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
        let other_port = "http://staging.company.example:2375/containers/json";

        assert!(matches!(
            decide(&start, other_port, 1, true),
            Redirect::Refuse(_)
        ));
        assert_eq!(
            decide(&start, "http://staging.company.example:8080/login", 1, true),
            Redirect::Follow
        );
        // With a public address, an other port is a public site.
        assert_eq!(decide(&start, other_port, 1, false), Redirect::Follow);
    }

    #[test]
    fn a_redirect_to_a_proxy_host_is_refused() {
        // The resolver lets the proxy host pass, so the policy refuses it
        // as a target, on each port and with each scheme.
        for target in [
            "http://proxy.example/",
            "http://proxy.example:2375/containers/json",
            "https://PROXY.example/",
            "http://proxy.example./",
            "http://[2606:4700::1111]:8080/",
            "http://203.0.113.5:2375/",
            "http://[::ffff:203.0.113.5]:2375/",
            "http://[64:ff9b::cb00:7105]/",
        ] {
            assert_eq!(
                first("https://www.new.example/", target),
                Redirect::Refuse("a redirect to a proxy host"),
                "{target}"
            );
        }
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

    /// A guarded resolver for the start host `start.example` and the proxy
    /// host `proxy.example`, around a resolver that gives `ips`.
    fn guarded(ips: &[&str]) -> GuardedResolver {
        GuardedResolver {
            inner: Arc::new(Fixed(ips.iter().map(|ip| ip.parse().unwrap()).collect())),
            start_host: "start.example".to_owned(),
            start_class: Arc::new(AtomicU8::new(UNKNOWN)),
            proxy_hosts: vec!["proxy.example".to_owned()],
            proxy_addrs: Arc::new(Mutex::new(HashSet::new())),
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
        assert_eq!(resolver.start_class.load(Ordering::Acquire), UNKNOWN);
    }

    #[tokio::test]
    async fn the_start_host_can_be_internal_and_the_resolver_records_it() {
        let resolver = guarded(&["10.0.0.5"]);
        let ips = lookup(&resolver, "START.example").await.unwrap();
        assert_eq!(ips, ["10.0.0.5".parse::<IpAddr>().unwrap()]);
        assert_eq!(resolver.start_class.load(Ordering::Acquire), INTERNAL);
    }

    #[tokio::test]
    async fn a_public_start_host_cannot_change_to_an_internal_address() {
        // DNS rebinding: the first answer is public, a later one internal.
        let resolver = guarded(&["93.184.215.14"]);
        lookup(&resolver, "start.example").await.unwrap();
        assert_eq!(resolver.start_class.load(Ordering::Acquire), PUBLIC);

        let rebound = GuardedResolver {
            inner: Arc::new(Fixed(vec!["169.254.169.254".parse().unwrap()])),
            ..resolver
        };
        let error = lookup(&rebound, "start.example").await.unwrap_err();
        assert!(error.contains("public addresses first"), "{error}");
    }

    #[tokio::test]
    async fn an_internal_start_host_stays_internal() {
        let resolver = guarded(&["10.0.0.5"]);
        lookup(&resolver, "start.example").await.unwrap();
        let public = GuardedResolver {
            inner: Arc::new(Fixed(vec!["93.184.215.14".parse().unwrap()])),
            ..resolver
        };
        lookup(&public, "start.example").await.unwrap();
        assert_eq!(public.start_class.load(Ordering::Acquire), INTERNAL);
    }

    #[tokio::test]
    async fn a_proxy_host_passes_also_with_an_internal_address() {
        let resolver = guarded(&["10.1.2.3"]);
        assert!(lookup(&resolver, "PROXY.example.").await.is_ok());
        assert!(lookup(&resolver, "other.example").await.is_err());
        // The resolver records the addresses of the proxy for the policy.
        let addrs = resolver.proxy_addrs.lock().unwrap();
        assert!(addrs.contains(&"10.1.2.3".parse::<IpAddr>().unwrap()));
    }

    #[test]
    fn a_final_dot_does_not_make_an_other_host() {
        // The resolver sees `staging.corp.` as the start host, so the policy
        // must too.
        let start = url("http://staging.corp:8080/");
        assert!(same_service(&start, &url("http://staging.corp.:8080/a")));
        assert!(matches!(
            decide(&start, "http://staging.corp.:2375/", 1, true),
            Redirect::Refuse(_)
        ));
    }

    #[test]
    fn a_proxy_with_an_ip_address_is_in_the_record_from_the_start() {
        let hosts = [
            host_key("[::ffff:198.51.100.7]"),
            "proxy.example".to_owned(),
        ];
        let addrs = literal_proxy_addrs(&hosts);
        assert!(addrs.contains(&"198.51.100.7".parse::<IpAddr>().unwrap()));
        assert_eq!(addrs.len(), 2, "the IPv6 form and the IPv4 form: {addrs:?}");
    }

    #[test]
    fn embedded_ipv4_addresses_are_found() {
        let v4 = |text: &str| embedded_v4(text.parse().unwrap());
        assert_eq!(
            v4("::ffff:203.0.113.5"),
            Some("203.0.113.5".parse().unwrap())
        );
        assert_eq!(
            v4("64:ff9b::cb00:7105"),
            Some("203.0.113.5".parse().unwrap())
        );
        assert_eq!(
            v4("64:ff9b:1::cb00:7105"),
            Some("203.0.113.5".parse().unwrap())
        );
        assert_eq!(
            v4("2002:cb00:7105::1"),
            Some("203.0.113.5".parse().unwrap())
        );
        assert_eq!(v4("2606:4700::1111"), None);
    }

    #[test]
    fn host_keys_compare_without_case_brackets_and_final_dot() {
        assert_eq!(host_key("PROXY.corp."), "proxy.corp");
        assert_eq!(host_key("[2606:4700::1111]"), "2606:4700::1111");
        assert_eq!(host_key("a.example"), "a.example");
    }

    #[test]
    fn an_other_scheme_on_the_same_port_is_an_other_site() {
        assert!(matches!(
            first("http://10.0.0.5:8443/", "https://10.0.0.5:8443/"),
            Redirect::Refuse(_)
        ));
        assert!(!same_service(
            &url("http://a.example/"),
            &url("https://a.example/")
        ));
    }

    /// The messages of an error and of each of its sources.
    fn chain(error: &dyn std::error::Error) -> String {
        let mut text = error.to_string();
        let mut source = error.source();
        while let Some(inner) = source {
            text.push_str(" | ");
            text.push_str(&inner.to_string());
            source = inner.source();
        }
        text
    }

    #[tokio::test]
    async fn apply_installs_the_resolver_and_shares_the_class_with_the_policy() {
        // A site with a redirect to an other port of the start host.
        let dir = tempfile::tempdir().unwrap();
        let site = dir.path().join("guard");
        std::fs::create_dir_all(&site).unwrap();
        std::fs::write(site.join("index.html"), "<html><body>start</body></html>").unwrap();
        std::fs::write(
            site.join("_routes.toml"),
            "[[redirect]]\nfrom = \"/to-other-port\"\nto = \"http://start.test:1/x\"\nstatus = 301\n",
        )
        .unwrap();
        let options = webdiff_fixture_server::Options {
            sites_dir: dir.path().to_path_buf(),
            ..Default::default()
        };
        let server = webdiff_fixture_server::FixtureServer::start_with("guard", options).unwrap();
        let port = server.addr().port();

        // Each name resolves to the fixture server on 127.0.0.1.
        let start = url(&format!("http://start.test:{port}/"));
        let client = apply_with(
            ClientBuilder::new().no_proxy(),
            &start,
            7,
            Arc::new(Fixed(vec!["127.0.0.1".parse().unwrap()])),
            Vec::new(),
        )
        .build()
        .unwrap();

        // The start host can be internal.
        let response = client.get(start.as_str()).send().await.unwrap();
        assert!(response.status().is_success());

        // An other name with an internal address: the resolver refuses it.
        let error = client
            .get(format!("http://other.test:{port}/"))
            .send()
            .await
            .unwrap_err();
        assert!(
            chain(&error).contains("resolves to an internal address"),
            "{}",
            chain(&error)
        );

        // The start host resolved to an internal address, so the policy
        // refuses an other port of it.
        let error = client
            .get(format!("http://start.test:{port}/to-other-port"))
            .send()
            .await
            .unwrap_err();
        assert!(
            chain(&error).contains("an other internal service"),
            "{}",
            chain(&error)
        );
    }
}
