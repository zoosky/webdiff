//! The DNS resolver of the guard (b0014). It checks the addresses that a
//! host name resolves to, each time that the client connects to the name.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use spider::reqwest::dns::{Addrs, Name, Resolve, Resolving};

use super::address::{host_key, internal_ip, ip_forms};
use super::{Learned, Record, lock};

/// The error type of a lookup, as `reqwest::dns::Resolving` gives it.
type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// A DNS resolver that refuses an internal address for each host other than
/// the start host and the proxy hosts (b0014).
///
/// The client calls the resolver for each new connection to a host name,
/// not for an IP address in the URL. The redirect policy checks those.
///
/// The resolver writes what it learns into the shared record ([`Learned`]):
///
/// - The start host can be internal. The first answer for it sets its
///   internal addresses. A later answer keeps its public addresses and only
///   these internal addresses. So DNS rebinding of the start host cannot
///   send the crawl to an other internal address, also when the first answer
///   had a public and an internal address.
/// - A proxy host passes with no check, because the proxy resolves the
///   targets. The resolver records its addresses, and the redirect policy
///   refuses a redirect to them.
pub(super) struct GuardedResolver {
    /// The resolver that does the lookup: the DNS cache of `spider`.
    pub(super) inner: Arc<dyn Resolve>,
    /// The host of the start URL, as [`host_key`] gives it.
    pub(super) start_host: String,
    /// The host of a second service that the user named, for example the
    /// `--target` of the redirect check, or `None`. It can be internal, as
    /// the start host can.
    pub(super) target_host: Option<String>,
    /// The proxy hosts, as [`host_key`] gives them.
    pub(super) proxy_hosts: Vec<String>,
    /// The record that the resolver and the redirect policy share.
    pub(super) learned: Record,
}

/// The words of the error of a host that resolves to an internal address.
/// The link check finds them in a failed request, so it counts the URL as
/// unchecked, not as broken (f0011).
pub(crate) const INTERNAL_ADDRESS: &str = "resolves to an internal address";

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = host_key(name.as_str());
        let start = host == self.start_host;
        let target = self.target_host.as_deref() == Some(host.as_str());
        let proxy = self.proxy_hosts.contains(&host);
        let inner = Arc::clone(&self.inner);
        let learned = Arc::clone(&self.learned);
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = inner.resolve(name).await?.collect();
            let addrs = if proxy {
                record_proxy(&learned, &host, &addrs);
                addrs
            } else if start {
                pinned_addrs(&learned, Pin::Start, &host, addrs)?
            } else if target {
                pinned_addrs(&learned, Pin::Target, &host, addrs)?
            } else if addrs.iter().any(|addr| internal_ip(addr.ip())) {
                return Err(format!(
                    "the host {host} {INTERNAL_ADDRESS}, and it is not the start host"
                )
                .into());
            } else {
                addrs
            };
            let addrs: Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

/// Records the addresses of the proxy `host`, in all their forms (see
/// [`ip_forms`]). An empty answer records nothing, so the proxy stays in
/// [`Learned::proxy_pending`].
fn record_proxy(learned: &Mutex<Learned>, host: &str, addrs: &[SocketAddr]) {
    if addrs.is_empty() {
        return;
    }
    let mut learned = lock(learned);
    learned
        .proxy_addrs
        .extend(addrs.iter().flat_map(|addr| ip_forms(addr.ip())));
    learned.proxy_pending.remove(host);
}

/// A host that the user named, with its own record of its first answer.
#[derive(Debug, Clone, Copy)]
enum Pin {
    /// The start host ([`Learned::start_internal`]).
    Start,
    /// The target host ([`Learned::target_internal`]).
    Target,
}

/// The addresses of an answer for the start host or the target host that
/// the client can use.
///
/// The first answer that is not empty sets the internal addresses of the
/// host. A later answer keeps its public addresses and the internal
/// addresses of the first answer.
///
/// # Errors
///
/// Returns an error when no address of a later answer is left, because all
/// of them are new internal addresses.
fn pinned_addrs(
    learned: &Mutex<Learned>,
    pin: Pin,
    host: &str,
    addrs: Vec<SocketAddr>,
) -> Result<Vec<SocketAddr>, BoxError> {
    if addrs.is_empty() {
        return Ok(addrs);
    }
    let mut learned = lock(learned);
    let slot = match pin {
        Pin::Start => &mut learned.start_internal,
        Pin::Target => &mut learned.target_internal,
    };
    let Some(allowed) = slot else {
        *slot = Some(
            addrs
                .iter()
                .map(SocketAddr::ip)
                .filter(|ip| internal_ip(*ip))
                .collect(),
        );
        return Ok(addrs);
    };
    let kept: Vec<SocketAddr> = addrs
        .into_iter()
        .filter(|addr| !internal_ip(addr.ip()) || allowed.contains(&addr.ip()))
        .collect();
    if kept.is_empty() {
        return Err(format!(
            "the host {host} now resolves only to internal addresses that its first answer did not have"
        )
        .into());
    }
    Ok(kept)
}

/// A resolver that gives the addresses of `--resolve` for their hosts, and
/// asks `inner` for each other host (f0008). It is the inner resolver of
/// [`GuardedResolver`], so the guard checks its answers as DNS answers: an
/// internal address is allowed for the start host only. The user decided
/// on 2026-11-29 that an address applies to each port of its host.
pub(super) struct Overrides {
    /// The resolver for the other hosts.
    pub(super) inner: Arc<dyn Resolve>,
    /// The addresses of each host, by the [`host_key`] of the host.
    pub(super) hosts: Vec<(String, Vec<std::net::IpAddr>)>,
}

impl Resolve for Overrides {
    fn resolve(&self, name: Name) -> Resolving {
        let host = host_key(name.as_str());
        match self.hosts.iter().find(|(key, _)| *key == host) {
            Some((_, ips)) => {
                let addrs: Vec<SocketAddr> = ips.iter().map(|ip| SocketAddr::new(*ip, 0)).collect();
                Box::pin(async move {
                    let addrs: Addrs = Box::new(addrs.into_iter());
                    Ok(addrs)
                })
            }
            None => self.inner.resolve(name),
        }
    }
}

/// A resolver that gives fixed addresses for each name, for the tests.
#[cfg(test)]
pub(super) struct Fixed(pub(super) Vec<std::net::IpAddr>);

#[cfg(test)]
impl Resolve for Fixed {
    fn resolve(&self, _name: Name) -> Resolving {
        let addrs: Vec<SocketAddr> = self.0.iter().map(|ip| SocketAddr::new(*ip, 0)).collect();
        Box::pin(async move {
            let addrs: Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::net::IpAddr;

    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    /// A resolver for the start host `start.example` and the proxy host
    /// `proxy.example`, where each name resolves to `ips`.
    fn guarded(ips: &[&str]) -> GuardedResolver {
        GuardedResolver {
            inner: Arc::new(Fixed(ips.iter().map(|text| ip(text)).collect())),
            start_host: "start.example".to_owned(),
            target_host: Some("target.example".to_owned()),
            proxy_hosts: vec!["proxy.example".to_owned()],
            learned: Arc::new(Mutex::new(Learned {
                proxy_pending: HashSet::from(["proxy.example".to_owned()]),
                ..Learned::default()
            })),
        }
    }

    /// The same resolver and record, with an other answer for each name.
    fn answers(resolver: GuardedResolver, ips: &[&str]) -> GuardedResolver {
        GuardedResolver {
            inner: Arc::new(Fixed(ips.iter().map(|text| ip(text)).collect())),
            ..resolver
        }
    }

    async fn lookup(resolver: &GuardedResolver, host: &str) -> Result<Vec<IpAddr>, String> {
        match resolver.resolve(host.parse().unwrap()).await {
            Ok(addrs) => Ok(addrs.map(|addr| addr.ip()).collect()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn start_internal(resolver: &GuardedResolver) -> Option<HashSet<IpAddr>> {
        lock(&resolver.learned).start_internal.clone()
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
    async fn an_address_of_resolve_is_checked_as_a_dns_answer() {
        // The other names resolve to a public address.
        let overrides = |host: &str, address: &str| Overrides {
            inner: Arc::new(Fixed(vec![ip("93.184.215.14")])),
            hosts: vec![(host.to_owned(), vec![ip(address)])],
        };
        let resolver = GuardedResolver {
            inner: Arc::new(overrides("start.example", "10.0.0.5")),
            ..guarded(&[])
        };
        // The start host can be internal.
        assert_eq!(
            lookup(&resolver, "start.example").await.unwrap(),
            [ip("10.0.0.5")]
        );
        assert_eq!(
            lookup(&resolver, "www.new.example").await.unwrap(),
            [ip("93.184.215.14")]
        );

        // An internal address for an other host is refused, as a DNS answer.
        let resolver = GuardedResolver {
            inner: Arc::new(overrides("other.example", "169.254.169.254")),
            ..guarded(&[])
        };
        let error = lookup(&resolver, "OTHER.example.").await.unwrap_err();
        assert!(error.contains("resolves to an internal address"), "{error}");
    }

    #[tokio::test]
    async fn a_name_with_public_addresses_passes() {
        let resolver = guarded(&["93.184.215.14", "2606:2800:21f:cb07:6820:80da:af6b:8b2c"]);
        let ips = lookup(&resolver, "www.new.example").await.unwrap();
        assert_eq!(ips.len(), 2);
        assert_eq!(start_internal(&resolver), None);
    }

    #[tokio::test]
    async fn the_start_host_can_be_internal_and_the_resolver_records_it() {
        let resolver = guarded(&["10.0.0.5"]);
        let ips = lookup(&resolver, "START.example").await.unwrap();
        assert_eq!(ips, [ip("10.0.0.5")]);
        assert_eq!(
            start_internal(&resolver),
            Some(HashSet::from([ip("10.0.0.5")]))
        );
    }

    #[tokio::test]
    async fn a_public_start_host_cannot_change_to_an_internal_address() {
        // DNS rebinding: the first answer is public, a later one internal.
        let resolver = guarded(&["93.184.215.14"]);
        lookup(&resolver, "start.example").await.unwrap();
        assert_eq!(start_internal(&resolver), Some(HashSet::new()));

        let rebound = answers(resolver, &["169.254.169.254"]);
        let error = lookup(&rebound, "start.example").await.unwrap_err();
        assert!(error.contains("first answer did not have"), "{error}");

        // A public address of a later answer stays, the internal one goes.
        let mixed = answers(rebound, &["93.184.215.14", "169.254.169.254"]);
        let ips = lookup(&mixed, "start.example").await.unwrap();
        assert_eq!(ips, [ip("93.184.215.14")]);
    }

    #[tokio::test]
    async fn a_mixed_first_answer_allows_only_its_own_internal_addresses() {
        // The first answer has a public and an internal address. A later
        // answer cannot add an other internal address, for example the
        // metadata service.
        let resolver = guarded(&["93.184.215.14", "10.0.0.9"]);
        assert_eq!(lookup(&resolver, "start.example").await.unwrap().len(), 2);
        assert_eq!(
            start_internal(&resolver),
            Some(HashSet::from([ip("10.0.0.9")]))
        );

        let rebound = answers(resolver, &["169.254.169.254"]);
        assert!(lookup(&rebound, "start.example").await.is_err());

        let both = answers(rebound, &["10.0.0.9", "169.254.169.254"]);
        let ips = lookup(&both, "start.example").await.unwrap();
        assert_eq!(ips, [ip("10.0.0.9")]);
    }

    #[tokio::test]
    async fn the_target_host_can_be_internal_and_keeps_its_first_answer() {
        let resolver = guarded(&["10.0.0.6"]);
        assert_eq!(
            lookup(&resolver, "target.example").await.unwrap(),
            [ip("10.0.0.6")]
        );
        assert_eq!(
            lock(&resolver.learned).target_internal,
            Some(HashSet::from([ip("10.0.0.6")]))
        );
        assert_eq!(start_internal(&resolver), None);

        let rebound = answers(resolver, &["169.254.169.254"]);
        assert!(lookup(&rebound, "target.example").await.is_err());
    }

    #[tokio::test]
    async fn an_internal_start_host_stays_internal() {
        let resolver = guarded(&["10.0.0.5"]);
        lookup(&resolver, "start.example").await.unwrap();
        let public = answers(resolver, &["93.184.215.14"]);
        lookup(&public, "start.example").await.unwrap();
        assert_eq!(
            start_internal(&public),
            Some(HashSet::from([ip("10.0.0.5")]))
        );
    }

    #[tokio::test]
    async fn an_empty_answer_does_not_set_the_record() {
        let resolver = guarded(&[]);
        assert!(lookup(&resolver, "start.example").await.unwrap().is_empty());
        assert!(lookup(&resolver, "proxy.example").await.unwrap().is_empty());
        let learned = lock(&resolver.learned);
        assert_eq!(learned.start_internal, None);
        assert!(learned.proxy_pending.contains("proxy.example"));
    }

    #[tokio::test]
    async fn a_proxy_host_passes_also_with_an_internal_address() {
        let resolver = guarded(&["10.1.2.3"]);
        assert!(lookup(&resolver, "PROXY.example.").await.is_ok());
        assert!(lookup(&resolver, "other.example").await.is_err());
        // The resolver records the addresses of the proxy for the policy.
        let learned = lock(&resolver.learned);
        assert!(learned.proxy_addrs.contains(&ip("10.1.2.3")));
        assert!(learned.proxy_pending.is_empty());
    }
}
