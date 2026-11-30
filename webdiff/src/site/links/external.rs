//! The requests of the link check to other hosts (f0011 step 2), only with
//! [`Check::with_external_check`](crate::site::Check::with_external_check).
//!
//! These requests go to third parties, so the check is polite:
//!
//! - One request at a time for each host, and at least
//!   [`EXTERNAL_INTERVAL`] (or the delay of the crawl, when it is longer)
//!   from the end of a request to the start of the next one to that host.
//! - The URLs of different hosts take turns, so one large host does not
//!   hold up the others.
//! - No header, no cookie, and no Basic Auth of the site go to an other host.
//! - The guard of the crawl decides about each URL and each redirect. It
//!   refuses an internal service, a proxy, and a URL of `--exclude`. A URL
//!   that it refuses gets no request, and counts as unchecked.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use regex::RegexSet;
use url::Url;

use super::Status;
use crate::crawl::credentials::Access;
use crate::crawl::guard::INTERNAL_ADDRESS;
use crate::crawl::sitemap::{Fetch, client};
use crate::site::{Notice, Notify, Site};
use crate::utils::shown;

/// The least time between two requests to one host of an other site.
pub(super) const EXTERNAL_INTERVAL: Duration = Duration::from_secs(1);

/// The largest number of redirects that the check follows for one URL.
const MAX_REDIRECTS: usize = 10;

/// The status of each URL of `urls`, all on other hosts, with the user
/// agent, the certificate setting, and the addresses of `site`, but with no
/// header and no credentials. A URL that the guard refuses is not in the
/// result. A client that cannot be built gives [`Notice::LinksUnchecked`],
/// and no status.
pub(super) async fn statuses(urls: Vec<Url>, site: &Site, notify: &Notify) -> Vec<(Url, Status)> {
    if urls.is_empty() {
        return Vec::new();
    }
    let options = &site.options;
    let fetch = Fetch::of(options, Access::default());
    let exclude = RegexSet::new(&options.exclude).unwrap_or_else(|_| RegexSet::empty());
    let (client, guard) = match client(&site.start, &site.start, &fetch, &exclude, false).await {
        Ok(client) => client,
        Err(reason) => {
            notify.send(Notice::LinksUnchecked {
                url: shown(&site.start),
                reason,
            });
            return Vec::new();
        }
    };
    let interval = options
        .delay
        .map(Duration::from_millis)
        .map_or(EXTERNAL_INTERVAL, |delay| delay.max(EXTERNAL_INTERVAL));
    let allow = |url: &Url, chain: usize| guard.check_redirect(url, chain).is_ok();
    run(
        urls,
        &client,
        &allow,
        &Limiter::new(interval),
        options.concurrency.max(1),
    )
    .await
}

/// The decision of the guard about a URL, as redirect number `chain`: the
/// first URL is number 1.
type Allow<'a> = dyn Fn(&Url, usize) -> bool + Sync + 'a;

/// The requests of `urls` with `client`, `allow`, and `limiter`, at most
/// `concurrency` hosts at the same time.
async fn run(
    urls: Vec<Url>,
    client: &crate::Client,
    allow: &Allow<'_>,
    limiter: &Limiter,
    concurrency: usize,
) -> Vec<(Url, Status)> {
    futures_util::stream::iter(interleave(urls))
        .map(|url| async move {
            if !allow(&url, 1) {
                return None;
            }
            let status = status(client, &url, allow, limiter).await?;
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
        hosts.entry(host_key(&url)).or_default().push_back(url);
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
/// `None` when the guard refuses the URL, or when its host resolves to an
/// internal address.
async fn status(
    client: &crate::Client,
    url: &Url,
    allow: &Allow<'_>,
    limiter: &Limiter,
) -> Option<Status> {
    let mut current = url.clone();
    for chain in 1..=MAX_REDIRECTS + 1 {
        let response = {
            let mut slot = limiter.wait(&current).await;
            let response = send(client, &current).await;
            *slot = Some(Instant::now());
            response
        };
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                // The error with no URL: an other host can echo a URL.
                let reason = crate::error::chain(&error.without_url());
                return (!reason.contains(INTERNAL_ADDRESS)).then_some(Status::Failed(reason));
            }
        };
        let status = response.status().as_u16();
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
        if !allow(&next, chain + 1) {
            return Some(Status::Known(status, Some(next)));
        }
        current = next;
    }
    Some(Status::Failed(format!(
        "more than {MAX_REDIRECTS} redirects"
    )))
}

/// One `HEAD` request for `url`, or a `GET` when the server refuses `HEAD`.
async fn send(client: &crate::Client, url: &Url) -> reqwest::Result<reqwest::Response> {
    let response = client.head(url.as_str()).send().await?;
    if matches!(response.status().as_u16(), 405 | 501) {
        return client.get(url.as_str()).send().await;
    }
    Ok(response)
}

/// The host and the port of `url`, for the limiter.
fn host_key(url: &Url) -> String {
    format!(
        "{}:{}",
        url.host_str().unwrap_or_default().to_ascii_lowercase(),
        url.port_or_known_default().unwrap_or_default()
    )
}

/// The end of the last request to each host.
type Slot = Arc<tokio::sync::Mutex<Option<Instant>>>;

/// One request at a time for each host, with `interval` from the end of a
/// request to the start of the next one.
struct Limiter {
    interval: Duration,
    hosts: Mutex<HashMap<String, Slot>>,
}

impl Limiter {
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            hosts: Mutex::new(HashMap::new()),
        }
    }

    /// Waits for the turn of the host of `url`. The caller holds the slot
    /// during its request, and writes the end of the request into it.
    async fn wait(&self, url: &Url) -> tokio::sync::OwnedMutexGuard<Option<Instant>> {
        let slot = {
            let mut hosts = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(hosts.entry(host_key(url)).or_default())
        };
        let slot = slot.lock_owned().await;
        if let Some(last) = *slot {
            let elapsed = last.elapsed();
            if elapsed < self.interval {
                tokio::time::sleep(self.interval - elapsed).await;
            }
        }
        slot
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
            url("https://a.example/2"),
            url("https://a.example/3"),
            url("https://b.example/1"),
        ]);
        let order: Vec<&str> = order.iter().map(Url::as_str).collect();
        assert_eq!(
            order,
            [
                "https://a.example/1",
                "https://b.example/1",
                "https://a.example/2",
                "https://a.example/3"
            ]
        );
    }

    #[tokio::test]
    async fn the_requests_to_one_host_wait_for_the_interval() {
        let a = FixtureServer::start("site-b").unwrap();
        let b = FixtureServer::start("site-a").unwrap();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let urls = vec![
            url(&a.url_for("/about.html")),
            url(&a.url_for("/missing.js")),
            url(&a.url_for("/old-contact.html")),
            url(&b.url_for("/about.html")),
            url(&b.url_for("/private/")),
        ];
        // The guard refuses /private/ of site-a.
        let allow = |url: &Url, _: usize| !url.path().starts_with("/private/");
        let interval = Duration::from_millis(150);

        let statuses: HashMap<String, (u16, Option<String>)> =
            run(urls, &client, &allow, &Limiter::new(interval), 8)
                .await
                .into_iter()
                .map(|(url, status)| match status {
                    Status::Known(status, redirect) => (
                        url.path().to_owned(),
                        (status, redirect.map(|url| url.path().to_owned())),
                    ),
                    Status::Failed(reason) => panic!("{url}: {reason}"),
                })
                .collect();

        assert_eq!(statuses["/about.html"], (200, None));
        assert_eq!(statuses["/missing.js"], (404, None));
        // The redirect to /contact.html, with its own turn on the host.
        assert_eq!(
            statuses["/old-contact.html"],
            (200, Some("/contact.html".to_owned()))
        );
        assert!(!statuses.contains_key("/private/"));
        assert!(b.requested_paths().iter().all(|path| path != "/private/"));
        // Four requests to site-b, one at a time, with the interval between.
        let mut times: Vec<Instant> = a
            .requests()
            .iter()
            .map(|request| request.received)
            .collect();
        times.sort();
        assert_eq!(times.len(), 4, "{:?}", a.requested_paths());
        for pair in times.windows(2) {
            assert!(pair[1] - pair[0] >= interval, "{:?}", pair[1] - pair[0]);
        }
    }
}
