//! The redirect policy of the guard (b0011). It decides about each redirect
//! of the crawl, with the record that the resolver writes.

use std::collections::HashSet;
use std::net::IpAddr;

use crate::url::Url;
use regex::RegexSet;
use spider::reqwest::redirect::Policy;

use super::{Learned, Record, lock};
use crate::address::{host_ip, host_key, ip_forms, is_internal};

/// The decision of the redirect policy for one redirect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Redirect {
    /// Follow the redirect.
    Follow,
    /// Refuse the redirect, with the reason.
    Refuse(&'static str),
}

/// What the guard knows about the addresses of the start host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartClass {
    /// The start host has only public addresses.
    Public,
    /// The start host is internal: by its URL, or by an address of the first
    /// answer for its name.
    Internal,
    /// The guard has no answer for the name of the start host. For example,
    /// the lookup before the crawl failed, and the requests go through a
    /// proxy.
    Unknown,
}

impl StartClass {
    /// The class of the host of `start`, with the record of the resolver.
    pub(super) fn of(start: &Url, learned: &Learned) -> Self {
        Self::with_pin(start, learned.start_internal.as_ref())
    }

    /// The class of the host of the target service `target` (see `apply`),
    /// with the record of the resolver.
    fn of_target(target: &Url, learned: &Learned) -> Self {
        Self::with_pin(target, learned.target_internal.as_ref())
    }

    /// The class of the host of `url`, with `pin`, the internal addresses of
    /// the first answer for its name.
    fn with_pin(url: &Url, pin: Option<&HashSet<IpAddr>>) -> Self {
        if is_internal(url) {
            Self::Internal
        } else if host_ip(url).is_some() {
            Self::Public
        } else {
            match pin {
                None => Self::Unknown,
                Some(internal) if internal.is_empty() => Self::Public,
                Some(_) => Self::Internal,
            }
        }
    }
}

/// The rules of the redirect policy of one crawl, at one redirect.
struct Rules<'a> {
    /// The start URL of the crawl.
    start: &'a Url,
    /// A second service that the user named, or `None` (see `apply`).
    target: Option<&'a Url>,
    /// The redirect limit of `spider`.
    limit: usize,
    /// The class of the start host.
    start_class: StartClass,
    /// The class of the host of `target`. [`StartClass::Public`] with no
    /// target.
    target_class: StartClass,
    /// The proxy hosts, as [`host_key`] gives them.
    proxy_hosts: &'a [String],
    /// The addresses of the proxy hosts (see [`Learned::proxy_addrs`]).
    proxy_addrs: &'a HashSet<IpAddr>,
    /// True when a proxy name has no answer yet. Then the policy cannot tell
    /// if an IP address is an address of a proxy.
    proxy_pending: bool,
    /// The patterns of `--exclude` (b0005).
    user: &'a RegexSet,
}

/// The reason of a redirect over the limit. The link check finds it, so a
/// redirect loop counts as broken (f0011).
pub(crate) const TOO_MANY_REDIRECTS: &str = "too many redirects";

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
/// crawl (see [`same_service`]), also when they are internal. It refuses:
///
/// - A redirect to an other internal service, for example a cloud metadata
///   service, or an other port or scheme of an internal start host.
/// - A redirect to a proxy host, by its name or by its address. The resolver
///   lets the proxy hosts pass with no check.
/// - A redirect to an IP address while a proxy name has no answer, and a
///   redirect to an other port or scheme of a start host with no answer.
///   Then the policy does not have the facts for a decision.
/// - A redirect to a URL that matches a pattern of `--exclude`, also
///   on the start service.
fn redirect_decision(rules: &Rules<'_>, target: &Url, chain: usize) -> Redirect {
    if chain > rules.limit {
        return Redirect::Refuse(TOO_MANY_REDIRECTS);
    }
    if !matches!(target.scheme(), "http" | "https") {
        return Redirect::Refuse("a redirect to a scheme other than http and https");
    }
    if rules.user.is_match(target.as_str()) {
        return Redirect::Refuse("a redirect to a URL that matches a pattern of `exclude`");
    }
    if same_service(rules.start, target)
        || rules
            .target
            .is_some_and(|service| same_service(service, target))
    {
        return Redirect::Follow;
    }
    let target_ip = host_ip(target);
    let proxy_addr = target_ip.is_some_and(|ip| {
        ip_forms(ip)
            .iter()
            .any(|form| rules.proxy_addrs.contains(form))
    });
    let proxy_name = rules
        .proxy_hosts
        .contains(&host_key(target.host_str().unwrap_or_default()));
    if proxy_name || proxy_addr {
        return Redirect::Refuse("a redirect to a proxy host");
    }
    if target_ip.is_some() && rules.proxy_pending {
        return Redirect::Refuse(
            "a redirect to an IP address before the guard knows the addresses of the proxies",
        );
    }
    if is_internal(target) {
        return Redirect::Refuse("a redirect to an other internal service");
    }
    // An other port or scheme of the start host is an other site. When the
    // start host is internal, that site is an other internal service.
    if same_host(rules.start, target) {
        match rules.start_class {
            StartClass::Public => {}
            StartClass::Internal => {
                return Redirect::Refuse("a redirect to an other internal service");
            }
            StartClass::Unknown => {
                return Redirect::Refuse(
                    "a redirect to an other port or scheme of a start host with no known address",
                );
            }
        }
    }
    // The same rule for the host of the target service, which the resolver
    // trusts as it trusts the start host.
    if let Some(service) = rules.target
        && same_host(service, target)
    {
        match rules.target_class {
            StartClass::Public => {}
            StartClass::Internal => {
                return Redirect::Refuse("a redirect to an other internal service");
            }
            StartClass::Unknown => {
                return Redirect::Refuse(
                    "a redirect to an other port or scheme of a target host with no known address",
                );
            }
        }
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

/// The facts of the redirect policy that do not change in a crawl.
pub(super) struct Context<'a> {
    /// The start URL.
    pub(super) start: &'a Url,
    /// A second service that the user named, or `None` (see `apply`).
    pub(super) service: Option<&'a Url>,
    /// The redirect limit.
    pub(super) limit: usize,
    /// The proxy hosts, as [`host_key`] gives them.
    pub(super) proxy_hosts: &'a [String],
    /// The record of the resolver.
    pub(super) learned: &'a Record,
    /// The patterns of `--exclude`.
    pub(super) user: &'a RegexSet,
}

/// The reason of the refusal of a redirect to an other origin, in a crawl
/// with credentials (b0021, see
/// `Guard::with_credentials`). The redirect policy stops at the redirect
/// response, with no request to the other origin.
pub(super) const OFF_ORIGIN: &str = "the crawl has credentials, and it does not leave its origin";

/// The decision of the redirect policy for a redirect to `target`, after
/// `chain` URLs of the redirect chain (see [`redirect_decision`]).
///
/// # Errors
///
/// Returns the reason when the policy refuses the redirect.
pub(super) fn decide(
    context: &Context<'_>,
    target: &Url,
    chain: usize,
) -> Result<(), &'static str> {
    let learned = lock(context.learned);
    let rules = Rules {
        start: context.start,
        target: context.service,
        limit: context.limit,
        start_class: StartClass::of(context.start, &learned),
        target_class: context.service.map_or(StartClass::Public, |service| {
            StartClass::of_target(service, &learned)
        }),
        proxy_hosts: context.proxy_hosts,
        proxy_addrs: &learned.proxy_addrs,
        proxy_pending: !learned.proxy_pending.is_empty(),
        user: context.user,
    };
    if learned.credentials && target.origin() != context.start.origin() {
        return Err(OFF_ORIGIN);
    }
    match redirect_decision(&rules, target, chain) {
        Redirect::Follow => Ok(()),
        Redirect::Refuse(reason) => Err(reason),
    }
}

/// The redirect policy of the crawl that starts at `start`, with the
/// decision of [`decide`]. `limit` is the redirect limit of `spider`, and
/// `learned` is the record of the resolver.
pub(super) fn redirect_policy(
    start: &Url,
    limit: usize,
    proxy_hosts: Vec<String>,
    learned: Record,
    user: RegexSet,
) -> Policy {
    let start = start.clone();
    Policy::custom(move |attempt| {
        let context = Context {
            start: &start,
            service: None,
            limit,
            proxy_hosts: &proxy_hosts,
            learned: &learned,
            user: &user,
        };
        let decision = decide(&context, attempt.url(), attempt.previous().len());
        match decision {
            Ok(()) => attempt.follow(),
            // The redirect response is the page: its `Location` is on an
            // other host, so the comparison counts it as a page on an other
            // host, as without credentials.
            Err(OFF_ORIGIN) => attempt.stop(),
            Err(reason) => attempt.error(reason),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// The decision for the first redirect of a chain, from a start host
    /// whose name resolves to public addresses.
    fn first(start: &str, target: &str) -> Redirect {
        let start = url(start);
        let class = if is_internal(&start) {
            StartClass::Internal
        } else {
            StartClass::Public
        };
        decide(&start, target, 1, class)
    }

    /// The decision for a redirect to `target` after `chain` URLs, with the
    /// proxy hosts `proxy.example` and `2606:4700::1111`, and the proxy
    /// address `203.0.113.5`.
    fn decide(start: &Url, target: &str, chain: usize, start_class: StartClass) -> Redirect {
        decide_with(start, target, chain, start_class, false)
    }

    fn decide_with(
        start: &Url,
        target: &str,
        chain: usize,
        start_class: StartClass,
        proxy_pending: bool,
    ) -> Redirect {
        let proxy_hosts = ["proxy.example".to_owned(), "2606:4700::1111".to_owned()];
        let proxy_addrs = HashSet::from(["203.0.113.5".parse().unwrap()]);
        let user = RegexSet::new(["/logout"]).unwrap();
        let rules = Rules {
            start,
            target: None,
            limit: 7,
            start_class,
            target_class: StartClass::Public,
            proxy_hosts: &proxy_hosts,
            proxy_addrs: &proxy_addrs,
            proxy_pending,
            user: &user,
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
            decide(&start, "http://a.example/x", 7, StartClass::Public),
            Redirect::Follow
        );
        assert_eq!(
            decide(&start, "http://a.example/x", 8, StartClass::Public),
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
            decide(&start, other_port, 1, StartClass::Internal),
            Redirect::Refuse(_)
        ));
        assert_eq!(
            decide(
                &start,
                "http://staging.company.example:8080/login",
                1,
                StartClass::Internal
            ),
            Redirect::Follow
        );
        // With a public address, an other port is a public site.
        assert_eq!(
            decide(&start, other_port, 1, StartClass::Public),
            Redirect::Follow
        );
    }

    #[test]
    fn a_start_host_with_no_known_address_keeps_its_port_and_scheme() {
        // The requests went through a proxy, and the lookup of the start
        // host before the crawl failed.
        let start = url("http://staging.company.example:8080/");
        assert_eq!(
            decide(
                &start,
                "http://staging.company.example:8080/login",
                1,
                StartClass::Unknown
            ),
            Redirect::Follow
        );
        for target in [
            "http://staging.company.example:2375/containers/json",
            "https://staging.company.example:2376/",
        ] {
            assert_eq!(
                decide(&start, target, 1, StartClass::Unknown),
                Redirect::Refuse(
                    "a redirect to an other port or scheme of a start host with no known address"
                ),
                "{target}"
            );
        }
        // An other public host is still a public site.
        assert_eq!(
            decide(&start, "https://www.new.example/", 1, StartClass::Unknown),
            Redirect::Follow
        );
    }

    #[test]
    fn an_ip_address_is_refused_while_a_proxy_has_no_known_address() {
        let start = url("https://www.new.example/");
        let pending = |target| decide_with(&start, target, 1, StartClass::Public, true);
        assert_eq!(
            pending("https://93.184.215.14:8443/admin"),
            Redirect::Refuse(
                "a redirect to an IP address before the guard knows the addresses of the proxies"
            )
        );
        // Names and the start service are not affected.
        assert_eq!(pending("https://other.example/"), Redirect::Follow);
        assert_eq!(pending("https://www.new.example/a"), Redirect::Follow);
        // With the addresses of the proxies, a public IP address passes.
        assert_eq!(
            decide(&start, "https://93.184.215.14:8443/", 1, StartClass::Public),
            Redirect::Follow
        );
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

    #[test]
    fn a_redirect_to_a_url_of_the_user_blacklist_is_refused() {
        // The patterns of `decide`: `/logout`. Also on the start service.
        assert_eq!(
            first("https://www.old.example/", "https://www.old.example/logout"),
            Redirect::Refuse("a redirect to a URL that matches a pattern of `exclude`")
        );
        assert_eq!(
            first("https://www.old.example/", "https://www.old.example/login"),
            Redirect::Follow
        );
    }

    #[test]
    fn a_redirect_to_the_target_service_is_followed_also_when_internal() {
        // The policy sees an IP address. For a name, the resolver sees it.
        let start = url("http://10.0.0.5/");
        let service = url("http://10.0.0.6:8080/");
        let proxy_hosts: [String; 0] = [];
        let proxy_addrs = HashSet::new();
        let user = RegexSet::empty();
        let with = Rules {
            start: &start,
            target: Some(&service),
            limit: 7,
            start_class: StartClass::Internal,
            target_class: StartClass::Internal,
            proxy_hosts: &proxy_hosts,
            proxy_addrs: &proxy_addrs,
            proxy_pending: false,
            user: &user,
        };
        let without = Rules {
            target: None,
            ..with
        };
        let to = url("http://10.0.0.6:8080/de/products/");
        assert_eq!(redirect_decision(&with, &to, 1), Redirect::Follow);
        // An other port of the target is an other service.
        assert!(matches!(
            redirect_decision(&with, &url("http://10.0.0.6:2375/"), 1),
            Redirect::Refuse(_)
        ));
        // With no target, the redirect is to an other internal service.
        assert!(matches!(
            redirect_decision(&without, &to, 1),
            Redirect::Refuse(_)
        ));
    }

    #[test]
    fn an_other_port_of_an_internal_target_name_is_refused() {
        // The resolver trusts the target name, so the policy must refuse its
        // other services, as for the start host.
        let start = url("http://old.staging.corp/");
        let service = url("http://new.staging.corp/");
        let proxy_hosts: [String; 0] = [];
        let proxy_addrs = HashSet::new();
        let user = RegexSet::empty();
        let internal = Rules {
            start: &start,
            target: Some(&service),
            limit: 7,
            start_class: StartClass::Internal,
            target_class: StartClass::Internal,
            proxy_hosts: &proxy_hosts,
            proxy_addrs: &proxy_addrs,
            proxy_pending: false,
            user: &user,
        };
        let unknown = Rules {
            target_class: StartClass::Unknown,
            ..internal
        };
        let public = Rules {
            target_class: StartClass::Public,
            ..internal
        };
        let same = url("http://new.staging.corp/de/products/");
        let other_port = url("http://new.staging.corp:2375/containers/json");
        let other_scheme = url("https://new.staging.corp/");
        for rules in [&internal, &unknown, &public] {
            assert_eq!(redirect_decision(rules, &same, 1), Redirect::Follow);
        }
        for target in [&other_port, &other_scheme] {
            assert_eq!(
                redirect_decision(&internal, target, 1),
                Redirect::Refuse("a redirect to an other internal service"),
                "{target}"
            );
            assert!(matches!(
                redirect_decision(&unknown, target, 1),
                Redirect::Refuse(_)
            ));
            assert_eq!(redirect_decision(&public, target, 1), Redirect::Follow);
        }
    }

    #[test]
    fn a_final_dot_does_not_make_an_other_host() {
        // The resolver sees `staging.corp.` as the start host, so the policy
        // must too.
        let start = url("http://staging.corp:8080/");
        assert!(same_service(&start, &url("http://staging.corp.:8080/a")));
        assert!(matches!(
            decide(
                &start,
                "http://staging.corp.:2375/",
                1,
                StartClass::Internal
            ),
            Redirect::Refuse(_)
        ));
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

    #[test]
    fn the_class_of_the_start_host_comes_from_its_url_or_its_first_answer() {
        let mut learned = Learned::default();
        let name = url("http://staging.corp/");
        assert_eq!(StartClass::of(&name, &learned), StartClass::Unknown);
        assert_eq!(
            StartClass::of(&url("http://10.0.0.5/"), &learned),
            StartClass::Internal
        );
        assert_eq!(
            StartClass::of(&url("http://intranet/"), &learned),
            StartClass::Internal
        );
        assert_eq!(
            StartClass::of(&url("http://93.184.215.14/"), &learned),
            StartClass::Public
        );

        learned.start_internal = Some(HashSet::new());
        assert_eq!(StartClass::of(&name, &learned), StartClass::Public);
        learned.start_internal = Some(HashSet::from(["10.0.0.5".parse().unwrap()]));
        assert_eq!(StartClass::of(&name, &learned), StartClass::Internal);
    }
}
