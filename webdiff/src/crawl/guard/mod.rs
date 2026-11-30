//! The guard of the crawl against requests to internal services.
//!
//! A crawl starts on a host that the user names. The user can name an
//! internal host, for example a staging site on `10.0.0.5` or `localhost`.
//! But a page of a site must not send the crawl to an other internal service,
//! for example a cloud metadata service. The guard has three parts:
//!
//! - The redirect policy (`policy`) checks the target URL of each redirect:
//!   its scheme, its host and port, and an IP address in the URL (b0011).
//! - The DNS resolver (`resolver`) checks the addresses that a host name
//!   resolves to, when the client connects (b0014). So a name that resolves
//!   to an internal address does not pass. The start host keeps the internal
//!   addresses of its first answer, so DNS rebinding does not pass either.
//! - [`Guard::learn`] resolves the start host and the proxy names before the
//!   crawl, so the redirect policy has their addresses at the first redirect.
//! - [`Guard::link_blacklist`] gives the links that the crawl must not follow
//!   (`links`, b0019). `spider` decides which links to follow, and it does
//!   not compare their ports.
//!
//! The resolver and the policy share one record (`Learned`).
//!
//! Through a proxy, the proxy resolves the names of the targets, so only
//! the redirect policy applies (see [`proxy_hosts`]).
//!
//! The crawl of [`Crawler`](super::Crawler) has the guard. A program can
//! add it to its own client too, for example for a check that follows the
//! redirects itself.
//!
//! # Example
//!
//! ```no_run
//! use webdiff::crawl::guard;
//! use webdiff::regex::RegexSet;
//! use webdiff::reqwest::ClientBuilder;
//! use webdiff::url::Url;
//!
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let start = Url::parse("https://www.example.com/")?;
//! let (builder, guard) = guard::apply(
//!     ClientBuilder::new(),
//!     &start,
//!     None,
//!     10,
//!     guard::proxy_hosts(),
//!     RegexSet::empty(),
//!     &[],
//! );
//! let client = builder.build()?;
//! guard.learn().await;
//! // A redirect of this request to an internal service is an error.
//! let response = client.get(start).send().await?;
//! # Ok(())
//! # }
//! ```

mod address;
mod links;
mod policy;
mod resolver;

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::url::Url;
use regex::RegexSet;
use spider::reqwest::ClientBuilder;
use spider::reqwest::dns::{Name, Resolve};

use address::{host_ip, host_key, ip_forms};
use resolver::GuardedResolver;
// The link check of `webdiff::site` reads it (f0011).
#[cfg(feature = "seo")]
pub(crate) use policy::TOO_MANY_REDIRECTS;
#[cfg(feature = "seo")]
pub(crate) use resolver::INTERNAL_ADDRESS;

use crate::crawl::Resolve as ResolveEntry;

/// Adds the guard to the client of the crawl that starts at `start`: the
/// redirect policy, and the DNS resolver around the DNS cache of `spider`.
/// `limit` is the redirect limit of `spider`.
///
/// `target` is a second service that the user named, for example the
/// `--target` of the redirect check. The guard trusts it as it trusts the
/// start: its host can be internal, and a redirect to it passes.
/// `proxy_hosts` are the hosts of the proxies of the client, as
/// [`proxy_hosts`] gives them. `user` has the patterns of `--exclude`:
/// the redirect policy refuses a redirect to a URL that matches one.
/// `resolve` has the addresses of `--resolve`: they replace the DNS answers
/// of their hosts, and the resolver checks them as DNS answers. Call
/// [`Guard::learn`] on the returned guard before the crawl starts.
pub fn apply(
    builder: ClientBuilder,
    start: &Url,
    target: Option<&Url>,
    limit: usize,
    proxy_hosts: Vec<String>,
    user: RegexSet,
    resolve: &[ResolveEntry],
) -> (ClientBuilder, Guard) {
    let inner: Arc<dyn Resolve> = spider::utils::dns_cache::shared_dns_cache();
    let inner = if resolve.is_empty() {
        inner
    } else {
        Arc::new(resolver::Overrides {
            inner,
            hosts: resolve
                .iter()
                .map(|entry| (host_key(&entry.host), entry.addresses.clone()))
                .collect(),
        })
    };
    apply_with(builder, start, target, limit, inner, proxy_hosts, user)
}

/// [`apply`] with a given inner resolver, for the tests.
fn apply_with(
    builder: ClientBuilder,
    start: &Url,
    target: Option<&Url>,
    limit: usize,
    inner: Arc<dyn Resolve>,
    proxy_hosts: Vec<String>,
    user: RegexSet,
) -> (ClientBuilder, Guard) {
    let mut keys: Vec<String> = Vec::new();
    for host in proxy_hosts.iter().map(|host| host_key(host)) {
        if !keys.contains(&host) {
            keys.push(host);
        }
    }
    let proxy_hosts = keys;
    let named_proxies: Vec<String> = proxy_hosts
        .iter()
        .filter(|host| host.parse::<IpAddr>().is_err())
        .cloned()
        .collect();
    let start_host = host_key(start.host_str().unwrap_or_default());
    let target_host = target
        .map(|target| host_key(target.host_str().unwrap_or_default()))
        .filter(|host| !host.is_empty() && *host != start_host);

    let learned = Arc::new(Mutex::new(Learned {
        credentials: false,
        start_internal: None,
        target_internal: None,
        proxy_addrs: literal_proxy_addrs(&proxy_hosts),
        proxy_pending: named_proxies.iter().cloned().collect(),
    }));
    let resolver = Arc::new(GuardedResolver {
        inner,
        start_host: start_host.clone(),
        target_host: target_host.clone(),
        proxy_hosts: proxy_hosts.clone(),
        learned: Arc::clone(&learned),
    });

    // The names to resolve before the crawl. An IP address needs no lookup.
    let mut names = Vec::new();
    if host_ip(start).is_none() && !start_host.is_empty() && !proxy_hosts.contains(&start_host) {
        names.push(start_host);
    }
    if let Some(target_host) = target_host
        && target_host.parse::<IpAddr>().is_err()
        && !proxy_hosts.contains(&target_host)
    {
        names.push(target_host);
    }
    names.extend(named_proxies);

    let builder = builder
        .redirect(policy::redirect_policy(
            start,
            limit,
            proxy_hosts,
            Arc::clone(&learned),
            user.clone(),
        ))
        .dns_resolver(Arc::clone(&resolver));
    let guard = Guard {
        start: start.clone(),
        target: target.cloned(),
        resolver,
        names,
        limit,
        user,
    };
    (builder, guard)
}

/// Why the guard refuses a redirect (see [`Guard::check_redirect`]). Its
/// message is the reason, for example "a redirect to an other internal
/// service".
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Refusal(&'static str);

impl Refusal {
    /// The reason, as the message gives it.
    pub fn reason(&self) -> &'static str {
        self.0
    }
}

/// The guard of one crawl, after [`apply`] added it to the client.
pub struct Guard {
    /// The start URL of the crawl.
    start: Url,
    /// The second service that the user named (see [`apply`]).
    target: Option<Url>,
    /// The resolver of the client.
    resolver: Arc<GuardedResolver>,
    /// The start host and the proxy names, as [`host_key`] gives them.
    names: Vec<String>,
    /// The redirect limit.
    limit: usize,
    /// The patterns of `--exclude`.
    user: RegexSet,
}

impl Guard {
    /// Tells the guard that the client sends credentials with each request,
    /// as a default header: the Basic Auth of the start URL, a cookie, or an
    /// `Authorization` header (b0021, f0008). Then each request of the crawl
    /// must stay on the origin of the start URL:
    ///
    /// - The redirect policy refuses each redirect to an other origin.
    ///   reqwest removes the header on that redirect, but `spider` would then
    ///   crawl the new host, and its requests would get the header again.
    /// - The link blacklist refuses each other scheme and port of the start
    ///   host (see [`Guard::link_blacklist`]).
    ///
    /// The redirect check of `webdiff redirects` does not call it: it follows
    /// redirects to `--target` on purpose, and its credential headers go
    /// only to the origin of `--host` (`origin_headers`). A crawl source of
    /// `webdiff redirects` with credentials calls it, as each crawl does.
    pub fn with_credentials(&self) {
        lock(&self.resolver.learned).credentials = true;
    }

    /// Resolves the start host and each proxy name with the resolver of the
    /// client, before the crawl starts.
    ///
    /// The client resolves a name only when it connects to it. Through a
    /// proxy, it never resolves the start host, and it resolves a proxy only
    /// when a request uses that proxy. So without this step, the redirect
    /// policy could not know at the first redirect if the start host is
    /// internal, or which addresses the proxies have.
    ///
    /// A failed lookup leaves the record empty. Then the redirect policy
    /// refuses the redirects that need the record. This step does not report
    /// the error: the crawl reports its own errors.
    pub async fn learn(&self) {
        for name in &self.names {
            if let Ok(name) = name.parse::<Name>() {
                // The crawl reports a failed lookup itself.
                let _ = self.resolver.resolve(name).await;
            }
        }
    }

    /// The decision of the redirect policy for a redirect to `target`, as
    /// redirect number `chain` of its chain. It is for a check that follows
    /// the redirects itself, with a client that does not (f0005).
    ///
    /// # Errors
    ///
    /// Returns the [`Refusal`] when the policy refuses the redirect, for
    /// example "a redirect to an other internal service".
    pub fn check_redirect(&self, target: &Url, chain: usize) -> Result<(), Refusal> {
        let context = policy::Context {
            start: &self.start,
            service: self.target.as_ref(),
            limit: self.limit,
            proxy_hosts: &self.resolver.proxy_hosts,
            learned: &self.resolver.learned,
            user: &self.user,
        };
        policy::decide(&context, target, chain).map_err(Refusal)
    }

    /// The regular expressions of the links that the crawl must not follow,
    /// for the blacklist of `spider` (see `links`).
    ///
    /// Call it after [`Guard::learn`]: the patterns for the ports and the
    /// schemes of the start host depend on its class. When the class is not
    /// known, the patterns refuse each other port and scheme.
    pub fn link_blacklist(&self) -> Vec<String> {
        let learned = lock(&self.resolver.learned);
        let is_proxy = self
            .resolver
            .proxy_hosts
            .contains(&self.resolver.start_host)
            || host_ip(&self.start).is_some_and(|ip| {
                ip_forms(ip)
                    .iter()
                    .any(|form| learned.proxy_addrs.contains(form))
            });
        let start = links::Start {
            url: &self.start,
            key: &self.resolver.start_host,
            class: policy::StartClass::of(&self.start, &learned),
            is_proxy,
            credentials: learned.credentials,
        };
        links::blacklist(&start, &self.resolver.proxy_hosts)
    }
}

/// What the resolver learned about the start host and the proxy hosts. The
/// resolver writes it, and the redirect policy reads it. It also has one
/// setting of the crawl, `credentials`, because the redirect policy is in
/// the client before the crawl knows it.
#[derive(Debug, Default)]
struct Learned {
    /// True when the client sends credentials with each request (b0021, see
    /// [`Guard::with_credentials`]).
    credentials: bool,
    /// The internal addresses of the first answer for the start host, or
    /// `None` before that answer. An empty set means a public start host.
    start_internal: Option<HashSet<IpAddr>>,
    /// The same record for the target host (see [`apply`]).
    target_internal: Option<HashSet<IpAddr>>,
    /// The addresses of the proxy hosts, in all their forms (see
    /// [`ip_forms`]).
    proxy_addrs: HashSet<IpAddr>,
    /// The proxy names with no answer yet, as [`host_key`] gives them.
    proxy_pending: HashSet<String>,
}

/// The record that the resolver and the redirect policy share.
type Record = Arc<Mutex<Learned>>;

/// Locks `record`. A lock that a panic poisoned still holds a valid record,
/// because each change of the record is one step.
fn lock(record: &Mutex<Learned>) -> MutexGuard<'_, Learned> {
    record.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The hosts of the proxies that the client uses: from `HTTP_PROXY`,
/// `HTTPS_PROXY`, and `ALL_PROXY`, and from the proxy settings of the system.
///
/// reqwest finds its proxies with the same matcher of `hyper-util`. Through
/// a proxy, the client resolves only the proxy host, and the proxy resolves
/// the target. So the resolver lets the proxy hosts pass, and it cannot
/// check the targets.
pub fn proxy_hosts() -> Vec<String> {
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

#[cfg(test)]
mod tests {
    use super::resolver::Fixed;
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_proxy_with_an_ip_address_is_in_the_record_from_the_start() {
        let hosts = [
            host_key("[::ffff:198.51.100.7]"),
            "proxy.example".to_owned(),
        ];
        let addrs = literal_proxy_addrs(&hosts);
        assert!(addrs.contains(&ip("198.51.100.7")));
        assert_eq!(addrs.len(), 2, "the IPv6 form and the IPv4 form: {addrs:?}");
    }

    #[tokio::test]
    async fn a_start_with_basic_auth_follows_no_link_to_an_other_scheme() {
        // A public start host keeps its links to other schemes and ports,
        // except when the client sends Basic Auth with each request (b0021).
        let other_scheme = "http://staging.example/about.html";
        let blocked = |credentials: bool| {
            let (_builder, guard) = apply_with(
                ClientBuilder::new(),
                &url("https://staging.example/"),
                None,
                7,
                Arc::new(Fixed(vec![ip("93.184.215.14")])),
                Vec::new(),
                RegexSet::empty(),
            );
            if credentials {
                guard.with_credentials();
            }
            guard
        };

        for (credentials, expected) in [(false, false), (true, true)] {
            let guard = blocked(credentials);
            guard.learn().await;
            let set = RegexSet::new(guard.link_blacklist()).unwrap();
            assert_eq!(
                set.is_match(other_scheme),
                expected,
                "credentials: {credentials}"
            );
            assert!(!set.is_match("https://staging.example/about.html"));
            // A redirect to an other public host, for example a canonical
            // host: the crawl would continue there with the header.
            assert_eq!(
                guard
                    .check_redirect(&url("https://www.example.com/"), 1)
                    .is_err(),
                expected,
                "credentials: {credentials}"
            );
            assert!(
                guard
                    .check_redirect(&url("https://staging.example/de/"), 1)
                    .is_ok()
            );
        }
    }

    #[tokio::test]
    async fn learn_resolves_the_start_host_and_the_proxy_names_before_the_crawl() {
        let (_builder, guard) = apply_with(
            ClientBuilder::new(),
            &url("http://Staging.corp:8080/"),
            None,
            7,
            Arc::new(Fixed(vec![ip("10.0.0.5")])),
            vec![
                "PROXY.corp.".to_owned(),
                "proxy.corp".to_owned(),
                "198.51.100.7".to_owned(),
            ],
            RegexSet::empty(),
        );
        assert_eq!(guard.names, ["staging.corp", "proxy.corp"]);
        assert!(
            lock(&guard.resolver.learned)
                .proxy_pending
                .contains("proxy.corp")
        );

        guard.learn().await;
        let learned = lock(&guard.resolver.learned);
        assert_eq!(
            learned.start_internal,
            Some(HashSet::from([ip("10.0.0.5")]))
        );
        assert!(learned.proxy_pending.is_empty());
        assert!(learned.proxy_addrs.contains(&ip("10.0.0.5")));
        assert!(learned.proxy_addrs.contains(&ip("198.51.100.7")));
    }

    #[test]
    fn an_ip_address_needs_no_lookup_before_the_crawl() {
        let (_builder, guard) = apply_with(
            ClientBuilder::new(),
            &url("http://10.0.0.5:8080/"),
            None,
            7,
            Arc::new(Fixed(Vec::new())),
            vec!["[::1]".to_owned()],
            RegexSet::empty(),
        );
        assert!(guard.names.is_empty());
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
    async fn apply_installs_the_resolver_and_shares_the_record_with_the_policy() {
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

        // Each name resolves to the fixture server on 127.0.0.1. The test
        // does not call `learn`, so only the lookups of the client can fill
        // the record.
        let start = url(&format!("http://start.test:{port}/"));
        let (builder, _guard) = apply_with(
            ClientBuilder::new().no_proxy(),
            &start,
            None,
            7,
            Arc::new(Fixed(vec![ip("127.0.0.1")])),
            Vec::new(),
            RegexSet::empty(),
        );
        let client = builder.build().unwrap();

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

        // The lookup of the client recorded an internal start host, so the
        // policy refuses an other port of it as an other internal service.
        // With no record, the reason is "no known address".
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
