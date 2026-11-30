//! The requests of the link check to other hosts (f0011 step 2), only with
//! [`Check::with_external_check`](crate::site::Check::with_external_check).
//!
//! These requests go to third parties, so the check is polite:
//!
//! - One request at a time for each host. From the end of a request to the
//!   start of the next one to that host, it waits [`EXTERNAL_INTERVAL`], or
//!   the delay of the crawl when it is longer.
//! - The URLs of different hosts take turns, so one large host does not
//!   delay the others.
//! - A host that answers 429 or 503 gets no more requests.
//! - No header, no cookie, and no Basic Auth of the site go to an other
//!   host. A site with credentials can need them on its own host with an
//!   other scheme or port, and on a staging host. These URLs get no request.
//! - The guard of the crawl decides about each URL and each redirect. It
//!   refuses an internal service, a proxy, and a URL of `--exclude`.
//!
//! A URL with no request counts as unchecked. A URL on an other host can
//! only be `broken`. A 401, 403, 429, or 503 status is no proof of a broken
//! link: a login page, a bot protection, or a rate limit gives it. So such
//! a URL counts as unchecked too.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use regex::RegexSet;
use url::Url;

use super::{Crawl, LinkResult, Problem, Status, Target};
use crate::crawl::credentials::{self, Access};
use crate::crawl::guard::{INTERNAL_ADDRESS, TOO_MANY_REDIRECTS};
use crate::crawl::sitemap::{Fetch, client};
use crate::site::{Notice, Notify, Site};
use crate::utils::shown;

/// The least time between two requests to one host of an other site.
pub(super) const EXTERNAL_INTERVAL: Duration = Duration::from_secs(1);

/// The largest number of redirects that the check follows for one URL.
const MAX_REDIRECTS: usize = 10;

/// The statuses of an other host that are no proof of a broken link.
const NO_PROOF: [u16; 4] = [401, 403, 429, 503];

/// The statuses after which a host gets no more requests.
const STOP: [u16; 2] = [429, 503];

/// The results of the external check.
pub(super) struct External {
    /// The `broken` URLs on other hosts.
    pub problems: Vec<Problem>,
    /// The number of requests to other hosts.
    pub requests: usize,
    /// The number of URLs on other hosts with no status.
    pub unchecked: usize,
}

/// Checks the URLs of `others`, all on other hosts. A status of the crawl
/// comes first. `private` has the hosts that get no request when the site
/// has credentials.
pub(super) async fn check(
    others: &[(&Url, &Target)],
    crawled: &Crawl<'_>,
    site: &Site,
    private: &HashSet<String>,
    notify: &Notify,
) -> External {
    let private = if has_credentials(site) {
        private.clone()
    } else {
        HashSet::new()
    };
    let mut found: HashMap<Url, Status> = HashMap::new();
    let mut requests = Vec::new();
    for (url, _) in others {
        if private.contains(&host(url)) {
            continue;
        }
        match crawled.requested_status(url) {
            Some(status) => {
                found.insert((*url).clone(), status);
            }
            None => requests.push((*url).clone()),
        }
    }
    let (fetched, sent) = statuses(requests, site, &private, notify).await;
    found.extend(fetched);

    let mut external = External {
        problems: Vec::new(),
        requests: sent,
        unchecked: 0,
    };
    for (url, target) in others {
        let (status, detail) = match found.get(*url) {
            Some(Status::Known(status, _)) if NO_PROOF.contains(status) => {
                external.unchecked += 1;
                continue;
            }
            Some(Status::Known(status @ 400..=599, redirect)) => {
                (Some(*status), redirect.as_ref().map(ToString::to_string))
            }
            Some(Status::Failed(reason)) => (None, Some(reason.clone())),
            // A redirect on an other host is no result.
            Some(Status::Known(..)) => continue,
            None => {
                external.unchecked += 1;
                continue;
            }
        };
        external.problems.push(Problem {
            result: LinkResult::Broken,
            url: (*url).clone(),
            kind: target.kind(),
            status,
            detail,
            pages: target.pages(),
        });
    }
    external
}

/// True when the requests of the site carry credentials: the Basic Auth of
/// the start URL, a cookie, or a credential header.
fn has_credentials(site: &Site) -> bool {
    let (_, basic) = credentials::split(site.start.as_str());
    Access::new(&site.options.headers, &site.options.cookies, basic)
        .map_or(true, |access| access.has_credentials())
}

/// The status of each URL of `urls`, with the user agent and the addresses
/// of `site`. The requests have no header, no credentials, and the check of
/// the certificates. A URL with no status is not in the result. Also gives
/// the number of requests.
///
/// A client that cannot be built gives [`Notice::LinksUnchecked`].
async fn statuses(
    urls: Vec<Url>,
    site: &Site,
    private: &HashSet<String>,
    notify: &Notify,
) -> (Vec<(Url, Status)>, usize) {
    if urls.is_empty() {
        return (Vec::new(), 0);
    }
    let options = &site.options;
    let mut fetch = Fetch::of(options, Access::default());
    // `--accept-invalid-certs` is for the staging site. A browser refuses an
    // other host with a certificate that is not valid.
    fetch.accept_invalid_certs = false;
    let exclude = RegexSet::new(&options.exclude).unwrap_or_else(|_| RegexSet::empty());
    let (client, guard) = match client(&site.start, &site.start, &fetch, &exclude, false).await {
        Ok(client) => client,
        Err(reason) => {
            notify.send(Notice::LinksUnchecked {
                url: shown(&site.start),
                reason,
            });
            return (Vec::new(), 0);
        }
    };
    let interval = options
        .delay
        .map(Duration::from_millis)
        .map_or(EXTERNAL_INTERVAL, |delay| delay.max(EXTERNAL_INTERVAL));
    let allow = |url: &Url, chain: usize| {
        guard
            .check_redirect(url, chain)
            .map_err(|refusal| refusal.reason())
    };
    let context = Context {
        client: &client,
        allow: &allow,
        limiter: Limiter::new(interval),
        private,
    };
    let statuses = run(urls, &context, options.concurrency.max(1)).await;
    (statuses, context.limiter.requests.load(Ordering::Relaxed))
}

/// The decision of the guard about a URL, as redirect number `chain`, with
/// the reason of a refusal.
type Allow<'a> = dyn Fn(&Url, usize) -> Result<(), &'static str> + Sync + 'a;

/// What the requests of the check share.
struct Context<'a> {
    client: &'a crate::Client,
    allow: &'a Allow<'a>,
    limiter: Limiter,
    /// The hosts that get no request.
    private: &'a HashSet<String>,
}

/// The requests of `urls`, at most `concurrency` at the same time.
async fn run(urls: Vec<Url>, context: &Context<'_>, concurrency: usize) -> Vec<(Url, Status)> {
    futures_util::stream::iter(interleave(urls))
        .map(|url| async move {
            let status = status(context, &url).await?;
            Some((url, status))
        })
        .buffer_unordered(concurrency)
        .filter_map(|result| async move { result })
        .collect()
        .await
}

/// `urls` in an order where the hosts take turns: the first URL of each
/// host, then the second URL of each host, and so on.
fn interleave(urls: Vec<Url>) -> Vec<Url> {
    let mut hosts: BTreeMap<String, VecDeque<Url>> = BTreeMap::new();
    for url in urls {
        hosts.entry(host(&url)).or_default().push_back(url);
    }
    let mut order = Vec::new();
    while !hosts.is_empty() {
        hosts.retain(|_, queue| {
            if let Some(url) = queue.pop_front() {
                order.push(url);
            }
            !queue.is_empty()
        });
    }
    order
}

/// The status of `url`: its final status, and the URL after the redirects.
/// `None` when the URL gets no status: the guard refuses it or one of its
/// redirects, its host resolves to an internal address, a redirect goes to
/// a private host, or its host gets no more requests.
async fn status(context: &Context<'_>, url: &Url) -> Option<Status> {
    (context.allow)(url, 1).ok()?;
    let mut current = url.clone();
    for chain in 1..=MAX_REDIRECTS + 1 {
        let mut response = context
            .limiter
            .send(context.client.head(current.as_str()), &current)
            .await?;
        if let Ok(head) = &response
            && matches!(head.status().as_u16(), 405 | 501)
        {
            // The GET waits for its own turn on the host.
            response = context
                .limiter
                .send(context.client.get(current.as_str()), &current)
                .await?;
        }
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                // The error with no URL: an other host can echo a URL.
                let reason = crate::error::chain(&error.without_url());
                return (!reason.contains(INTERNAL_ADDRESS)).then_some(Status::Failed(reason));
            }
        };
        let status = response.status().as_u16();
        if STOP.contains(&status) {
            context.limiter.stop(&current);
        }
        let redirect = (current != *url).then(|| current.clone());
        let next = (300..400)
            .contains(&status)
            .then(|| response.headers().get(reqwest::header::LOCATION))
            .flatten()
            .and_then(|location| location.to_str().ok())
            .and_then(|location| current.join(location).ok());
        let Some(mut next) = next else {
            return Some(Status::Known(status, redirect));
        };
        next.set_fragment(None);
        if context.private.contains(&host(&next)) {
            return None;
        }
        match (context.allow)(&next, chain) {
            Ok(()) => current = next,
            // A redirect loop is broken.
            Err(TOO_MANY_REDIRECTS) => break,
            Err(_) => return None,
        }
    }
    Some(Status::Failed(format!(
        "more than {MAX_REDIRECTS} redirects"
    )))
}

/// The host of `url` in lower case, for the limiter and the private hosts.
fn host(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_ascii_lowercase()
}

/// The end of the last request to each host.
type Slot = Arc<tokio::sync::Mutex<Option<Instant>>>;

/// One request at a time for each host, with `interval` from the end of a
/// request to the start of the next one. It counts the requests, and it
/// keeps the hosts that get no more requests.
struct Limiter {
    interval: Duration,
    hosts: Mutex<HashMap<String, Slot>>,
    stopped: Mutex<HashSet<String>>,
    requests: AtomicUsize,
}

impl Limiter {
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            hosts: Mutex::new(HashMap::new()),
            stopped: Mutex::new(HashSet::new()),
            requests: AtomicUsize::new(0),
        }
    }

    /// Sends `request` to `url` in the turn of its host. `None` when the
    /// host gets no more requests.
    async fn send(
        &self,
        request: reqwest::RequestBuilder,
        url: &Url,
    ) -> Option<reqwest::Result<reqwest::Response>> {
        let key = host(url);
        let slot = {
            let mut hosts = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(hosts.entry(key.clone()).or_default())
        };
        let mut slot = slot.lock_owned().await;
        if let Some(last) = *slot {
            let elapsed = last.elapsed();
            if elapsed < self.interval {
                tokio::time::sleep(self.interval - elapsed).await;
            }
        }
        if self
            .stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&key)
        {
            return None;
        }
        let response = request.send().await;
        *slot = Some(Instant::now());
        // A host that resolves to an internal address got no request.
        let refused = response
            .as_ref()
            .is_err_and(|error| crate::error::chain(error).contains(INTERNAL_ADDRESS));
        if !refused {
            self.requests.fetch_add(1, Ordering::Relaxed);
        }
        Some(response)
    }

    /// The host of `url` gets no more requests.
    fn stop(&self, url: &Url) {
        self.stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(host(url));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use webdiff_fixture_server::FixtureServer;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_hosts_take_turns() {
        let order = interleave(vec![
            url("https://a.example/1"),
            url("http://a.example/2"),
            url("https://a.example:8443/3"),
            url("https://b.example/1"),
        ]);
        let order: Vec<&str> = order.iter().map(Url::as_str).collect();
        // One host, with each scheme and port.
        assert_eq!(
            order,
            [
                "https://a.example/1",
                "https://b.example/1",
                "http://a.example/2",
                "https://a.example:8443/3"
            ]
        );
    }

    /// The statuses of `urls` with a client with no guard, `allow`, and
    /// `private`, and the number of requests.
    async fn statuses(
        urls: Vec<Url>,
        allow: &Allow<'_>,
        private: &HashSet<String>,
        interval: Duration,
    ) -> (HashMap<String, (u16, Option<String>)>, usize) {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let context = Context {
            client: &client,
            allow,
            limiter: Limiter::new(interval),
            private,
        };
        let statuses = run(urls, &context, 8)
            .await
            .into_iter()
            .map(|(url, status)| match status {
                Status::Known(status, redirect) => (
                    url.path().to_owned(),
                    (status, redirect.map(|url| url.path().to_owned())),
                ),
                Status::Failed(reason) => (url.path().to_owned(), (0, Some(reason))),
            })
            .collect();
        (statuses, context.limiter.requests.load(Ordering::Relaxed))
    }

    #[tokio::test]
    async fn the_requests_to_one_host_wait_for_the_interval() {
        let a = FixtureServer::start("site-b").unwrap();
        let b = FixtureServer::start("site-a").unwrap();
        let urls = vec![
            url(&a.url_for("/about.html")),
            url(&a.url_for("/missing.js")),
            url(&a.url_for("/old-contact.html")),
            url(&b.url_for("/about.html")),
            url(&b.url_for("/private/")),
        ];
        // Each server is on 127.0.0.1, so the limiter sees one host. The
        // guard refuses /private/.
        let allow = |url: &Url, _: usize| {
            if url.path().starts_with("/private/") {
                Err("a refusal")
            } else {
                Ok(())
            }
        };
        let interval = Duration::from_millis(100);

        let (found, requests) = statuses(urls, &allow, &HashSet::new(), interval).await;

        assert_eq!(found["/missing.js"], (404, None));
        // The redirect to /contact.html, with its own turn on the host.
        assert_eq!(
            found["/old-contact.html"],
            (200, Some("/contact.html".to_owned()))
        );
        assert!(!found.contains_key("/private/"));
        assert!(b.requested_paths().iter().all(|path| path != "/private/"));
        assert_eq!(requests, 5);
        // Five requests to the host 127.0.0.1, one at a time, with the
        // interval between.
        let mut times: Vec<Instant> = a
            .requests()
            .iter()
            .chain(b.requests().iter())
            .map(|request| request.received)
            .collect();
        times.sort();
        assert_eq!(times.len(), 5);
        for pair in times.windows(2) {
            assert!(pair[1] - pair[0] >= interval, "{:?}", pair[1] - pair[0]);
        }
    }

    #[tokio::test]
    async fn a_redirect_loop_is_broken_and_a_refused_redirect_is_unchecked() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("loop")).unwrap();
        std::fs::write(
            dir.path().join("loop/_routes.toml"),
            r#"
[[redirect]]
from = "/a"
to = "/b"
status = 301

[[redirect]]
from = "/b"
to = "/a"
status = 301

[[redirect]]
from = "/internal"
to = "http://10.0.0.8/"
status = 302
"#,
        )
        .unwrap();
        let options = webdiff_fixture_server::Options {
            sites_dir: dir.path().to_path_buf(),
            ..Default::default()
        };
        let server = FixtureServer::start_with("loop", options).unwrap();
        // The limit of the guard: more than 10 redirects.
        let allow = |next: &Url, chain: usize| {
            if chain > MAX_REDIRECTS {
                Err(TOO_MANY_REDIRECTS)
            } else if next.host_str() == Some("10.0.0.8") {
                Err("a redirect to an other internal service")
            } else {
                Ok(())
            }
        };
        let urls = vec![
            url(&server.url_for("/a")),
            url(&server.url_for("/internal")),
        ];

        let (found, _) = statuses(urls, &allow, &HashSet::new(), Duration::ZERO).await;

        assert_eq!(found["/a"].0, 0);
        assert!(
            found["/a"]
                .1
                .as_deref()
                .unwrap()
                .contains("more than 10 redirects")
        );
        assert!(!found.contains_key("/internal"), "{found:?}");
    }

    #[tokio::test]
    async fn a_redirect_to_a_private_host_and_a_stopped_host_get_no_status() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("site")).unwrap();
        std::fs::write(
            dir.path().join("site/_routes.toml"),
            r#"
[[redirect]]
from = "/to-private"
to = "http://staging.new.example/a"
status = 301

[[status]]
path = "/busy"
code = 429
"#,
        )
        .unwrap();
        let options = webdiff_fixture_server::Options {
            sites_dir: dir.path().to_path_buf(),
            ..Default::default()
        };
        let server = FixtureServer::start_with("site", options).unwrap();
        let allow = |_: &Url, _: usize| Ok(());
        let private: HashSet<String> = ["staging.new.example".to_owned()].into();
        let urls = vec![
            url(&server.url_for("/to-private")),
            url(&server.url_for("/busy")),
            url(&server.url_for("/after-busy")),
        ];

        let (found, requests) = statuses(urls, &allow, &private, Duration::ZERO).await;

        assert!(!found.contains_key("/to-private"), "{found:?}");
        // The 429 stops the host, so the next URL gets no request.
        assert_eq!(found["/busy"].0, 429);
        assert!(!found.contains_key("/after-busy"), "{found:?}");
        assert_eq!(requests, 2);
    }
}
