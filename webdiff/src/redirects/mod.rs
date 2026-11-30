//! The check of the redirects of old URLs (f0005).
//!
//! After a migration, each old URL must reach its new page with a permanent
//! redirect, because search engines, bookmarks, and other sites use the old
//! URLs. [`check`] follows the redirect chain of one URL, one step at a
//! time, and gives the chain one [`Outcome`].
//!
//! With the feature `crawl`, `Check` checks a list of old URLs: from a
//! sitemap, a crawl, a snapshot (with the feature `seo`), a text file, or a
//! list (`Source`). Its client has the
//! guard of the crawl, and its `Report` gives JSON or text, as
//! `webdiff redirects` writes them.
//!
//! # Example
//!
//! ```no_run
//! use webdiff::reqwest::redirect::Policy;
//! use webdiff::redirects::{self, Options};
//! use webdiff::url::Url;
//!
//! # async fn run() {
//! // The check follows the redirects itself, so the client must not.
//! let client = webdiff::Client::builder().redirect(Policy::none()).build().unwrap();
//! let request = Url::parse("https://www.new.example/de/produkte/").unwrap();
//! let expected = Url::parse("https://www.new.example/de/products/").unwrap();
//!
//! let chain = redirects::check(&client, &request, &expected, &Options::default(), &|_, _| Ok(())).await;
//! println!("{}: {} steps", chain.outcome.name(), chain.steps.len());
//! # }
//! ```

use std::collections::HashSet;
use std::fmt;

use reqwest::header::{HeaderMap, LOCATION};
use tokio_stream::StreamExt;
use url::Url;

use crate::Client;
use crate::inventory::Normalizer;

#[cfg(feature = "crawl")]
mod report;
#[cfg(feature = "crawl")]
mod run;
#[cfg(feature = "crawl")]
mod source;

#[cfg(feature = "crawl")]
pub use report::TEXT_LIST_LIMIT;
#[cfg(feature = "crawl")]
use run::Notify;
#[cfg(feature = "crawl")]
pub use run::{Check, CheckOptions, Checked, Report};
#[cfg(feature = "crawl")]
pub use source::Source;

/// True for an `http` or `https` URL with a host.
#[cfg(feature = "crawl")]
fn is_http(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.has_host()
}

/// The error of a redirect check that cannot start, with `reason`.
#[cfg(feature = "crawl")]
fn not_started(reason: crate::crawl::NotStarted) -> crate::Error {
    crate::Error::RedirectsNotStarted { reason }
}

/// The result of the check of one redirect chain.
///
/// A chain gets the worst result that applies, in the order of the
/// variants: [`Loop`](Self::Loop) is the worst, and [`Ok`](Self::Ok) is the
/// best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Outcome {
    /// The chain comes back to a URL that it requested before.
    Loop,
    /// The chain ends with an error status (4xx or 5xx), with no response,
    /// with a redirect that has no valid `Location`, or with a step that the
    /// hook of the caller refused.
    Broken,
    /// The chain has more redirects than [`Options::limit`].
    ChainTooLong,
    /// The chain ends at an other URL than the expected URL.
    WrongTarget,
    /// A redirect of the chain is not permanent: its status is not 301 or
    /// 308.
    NotPermanent,
    /// The chain ends at the expected URL with a success status (2xx), with
    /// permanent redirects only, and with no more redirects than the limit.
    Ok,
}

impl Outcome {
    /// Each outcome, from the worst to the best.
    pub const ALL: [Outcome; 6] = [
        Outcome::Loop,
        Outcome::Broken,
        Outcome::ChainTooLong,
        Outcome::WrongTarget,
        Outcome::NotPermanent,
        Outcome::Ok,
    ];

    /// The name of the outcome in a report, for example `wrong_target`.
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Loop => "loop",
            Outcome::Broken => "broken",
            Outcome::ChainTooLong => "chain_too_long",
            Outcome::WrongTarget => "wrong_target",
            Outcome::NotPermanent => "not_permanent",
            Outcome::Ok => "ok",
        }
    }
}

/// One request of a redirect chain. A URL on the origin of a host with
/// credentials holds them. The `Debug` form hides the password.
#[derive(Clone, PartialEq, Eq)]
pub struct Step {
    /// The requested URL.
    pub url: Url,
    /// The status of the response, or `None` when the request got no
    /// response.
    pub status: Option<u16>,
    /// The next URL of a redirect: its `Location`, relative to [`url`](Self::url).
    pub location: Option<Url>,
}

impl fmt::Debug for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Step")
            .field("url", &crate::utils::shown(&self.url))
            .field("status", &self.status)
            .field("location", &self.location.as_ref().map(crate::utils::shown))
            .finish()
    }
}

/// The checked redirect chain of one URL. The request holds the credentials
/// of the host. The `Debug` form hides the password.
#[derive(Clone)]
pub struct Chain {
    /// The first requested URL.
    pub request: Url,
    /// The URL where the chain must end.
    pub expected: Url,
    /// Each request of the chain, in order.
    pub steps: Vec<Step>,
    /// The result of the chain.
    pub outcome: Outcome,
    /// Why the chain is [`Outcome::Broken`] when no status says it: the
    /// error of the request, a redirect with no `Location`, or the reason of
    /// the hook.
    pub error: Option<String>,
}

impl fmt::Debug for Chain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chain")
            .field("request", &crate::utils::shown(&self.request))
            .field("expected", &crate::utils::shown(&self.expected))
            .field("steps", &self.steps)
            .field("outcome", &self.outcome)
            .field("error", &self.error)
            .finish()
    }
}

impl Chain {
    /// The URL of the last request.
    pub fn last_url(&self) -> &Url {
        self.steps.last().map_or(&self.request, |step| &step.url)
    }

    /// The number of redirects of the chain.
    pub fn redirects(&self) -> usize {
        self.steps
            .iter()
            .filter(|step| step.location.is_some())
            .count()
    }
}

/// The settings of [`check`].
#[derive(Debug, Clone)]
pub struct Options {
    /// The number of redirects above which a chain is
    /// [`Outcome::ChainTooLong`]. The default is 2.
    pub limit: usize,
    /// The number of redirects that the check follows. The default is 10.
    /// A chain with one more is [`Outcome::ChainTooLong`], and the check does
    /// not request its next URL. Set it above [`limit`](Self::limit), or a
    /// chain within the limit can be too long.
    pub max_steps: usize,
    /// The comparison of the last URL with the expected URL, for example
    /// with or without the trailing slash.
    pub normalizer: Normalizer,
    /// The headers for each request on the origin of the request URL, for
    /// example an `Authorization` or a `Cookie` header of a staging site. A
    /// step on an other origin gets none, as with the user name and the
    /// password of the request URL. The default is no header. Give a header
    /// with no credentials to the client instead, as a default header.
    pub origin_headers: HeaderMap,
    /// The time limit of each request of the chain. The default is
    /// [`DEFAULT_TIMEOUT`](crate::utils::DEFAULT_TIMEOUT). `None` uses the
    /// timeout of the client.
    pub timeout: Option<std::time::Duration>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            limit: 2,
            max_steps: 10,
            normalizer: Normalizer::new(),
            origin_headers: HeaderMap::new(),
            timeout: Some(crate::utils::DEFAULT_TIMEOUT),
        }
    }
}

/// The largest part of a body that the check reads and discards, so the
/// connection can go back to the pool. A longer body closes the connection.
const BODY_LIMIT: usize = 64 * 1024;

/// Follows the redirect chain of `request`, one step at a time, and checks
/// that it ends at `expected`.
///
/// `client` must not follow redirects (`redirect::Policy::none()`), because
/// the check must see each step. With a client that follows redirects, the
/// check sees only the last response.
///
/// `allow` decides about each redirect before the request. It gets the next
/// URL and the number of redirects so far, with the new one. An error
/// stops the chain as [`Outcome::Broken`], with the error as the reason.
/// For example, a caller can refuse a redirect to an internal service. Give
/// `&|_, _| Ok(())` to allow each redirect.
///
/// The check gives no error: each problem is an [`Outcome`] of the chain.
pub async fn check(
    client: &Client,
    request: &Url,
    expected: &Url,
    options: &Options,
    allow: &(dyn Fn(&Url, usize) -> Result<(), String> + Sync),
) -> Chain {
    let mut chain = Chain {
        request: request.clone(),
        expected: expected.clone(),
        steps: Vec::new(),
        outcome: Outcome::Ok,
        error: None,
    };
    let mut visited: HashSet<Url> = HashSet::new();
    let mut url = request.clone();
    loop {
        visited.insert(url.clone());
        let mut get = client.get(url.clone());
        if let Some(timeout) = options.timeout {
            get = get.timeout(timeout);
        }
        if url.origin() == request.origin() {
            get = get.headers(options.origin_headers.clone());
        }
        let response = match get.send().await {
            Ok(response) => response,
            Err(error) => {
                chain.steps.push(Step {
                    url,
                    status: None,
                    location: None,
                });
                return broken(chain, crate::error::chain(&error));
            }
        };
        let status = response.status();
        let location = status
            .is_redirection()
            .then(|| response.headers().get(LOCATION).cloned())
            .flatten();
        drain(response).await;

        if !status.is_redirection() {
            chain.steps.push(Step {
                url,
                status: Some(status.as_u16()),
                location: None,
            });
            break;
        }
        // A browser follows a `Location` with UTF-8 bytes, for example
        // `/de/über-uns/`, so the check reads UTF-8, not only ASCII. The join
        // encodes the bytes in the URL.
        let next = location
            .as_ref()
            .and_then(|value| std::str::from_utf8(value.as_bytes()).ok())
            .and_then(|value| url.join(value).ok())
            .map(|next| with_credentials_of(next, &url));
        chain.steps.push(Step {
            url: url.clone(),
            status: Some(status.as_u16()),
            location: next.clone(),
        });
        let Some(next) = next else {
            return broken(
                chain,
                format!("a redirect with status {status} and no valid Location"),
            );
        };
        let redirects = chain.redirects();
        if visited.contains(&next) {
            chain.outcome = Outcome::Loop;
            return chain;
        }
        if redirects > options.max_steps {
            chain.outcome = Outcome::ChainTooLong;
            return chain;
        }
        if let Err(reason) = allow(&next, redirects) {
            return broken(chain, reason);
        }
        url = next;
    }
    chain.outcome = classify(&chain, options);
    chain
}

/// The outcome of a chain that ended with a response that is not a
/// redirect, the worst first.
fn classify(chain: &Chain, options: &Options) -> Outcome {
    let last = chain.steps.last().and_then(|step| step.status);
    let success = last.is_some_and(|status| (200..300).contains(&status));
    if !success {
        Outcome::Broken
    } else if chain.redirects() > options.limit {
        Outcome::ChainTooLong
    } else if options.normalizer.key(chain.last_url()) != options.normalizer.key(&chain.expected) {
        Outcome::WrongTarget
    } else if chain
        .steps
        .iter()
        .filter(|step| step.location.is_some())
        .any(|step| !matches!(step.status, Some(301 | 308)))
    {
        Outcome::NotPermanent
    } else {
        Outcome::Ok
    }
}

/// `next` with the user name and the password of `current`, when `next` is
/// on the same origin and has none of its own. A browser keeps Basic Auth
/// on the same origin, so a staging site behind Basic Auth can redirect to
/// its own pages.
fn with_credentials_of(mut next: Url, current: &Url) -> Url {
    if next.username().is_empty()
        && next.password().is_none()
        && next.origin() == current.origin()
        && (!current.username().is_empty() || current.password().is_some())
    {
        // A URL on the origin of `current` can have credentials, so these
        // calls do not fail.
        let _ = next.set_username(current.username());
        let _ = next.set_password(current.password());
    }
    next
}

/// `chain` as [`Outcome::Broken`], with `reason`.
fn broken(mut chain: Chain, reason: String) -> Chain {
    chain.outcome = Outcome::Broken;
    chain.error = Some(reason);
    chain
}

/// Reads and discards up to [`BODY_LIMIT`] of the body of `response`, so
/// the connection can go back to the pool. An error of the body does not
/// count: the status is the result.
async fn drain(response: reqwest::Response) {
    let mut stream = response.bytes_stream();
    let mut read = 0;
    while read <= BODY_LIMIT {
        match stream.next().await {
            Some(Ok(chunk)) => read += chunk.len(),
            Some(Err(_)) | None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// A chain from `/old` to the expected `/new`, with the steps `steps`
    /// (status and next path).
    fn chain(steps: &[(u16, Option<&str>)], expected: &str) -> Chain {
        let base = url("http://new.example/");
        let mut current = base.join("/old").unwrap();
        let mut list = Vec::new();
        for (status, next) in steps {
            let location = next.map(|path| base.join(path).unwrap());
            list.push(Step {
                url: current.clone(),
                status: Some(*status),
                location: location.clone(),
            });
            if let Some(location) = location {
                current = location;
            }
        }
        Chain {
            request: base.join("/old").unwrap(),
            expected: base.join(expected).unwrap(),
            steps: list,
            outcome: Outcome::Ok,
            error: None,
        }
    }

    #[test]
    fn the_worst_outcome_wins() {
        let options = Options::default();
        let cases = [
            (vec![(301, Some("/new")), (200, None)], "/new", Outcome::Ok),
            (vec![(308, Some("/new")), (200, None)], "/new", Outcome::Ok),
            (vec![(200, None)], "/old", Outcome::Ok),
            (
                vec![(302, Some("/new")), (200, None)],
                "/new",
                Outcome::NotPermanent,
            ),
            (
                vec![(303, Some("/new")), (200, None)],
                "/new",
                Outcome::NotPermanent,
            ),
            (
                vec![(301, Some("/")), (200, None)],
                "/new",
                Outcome::WrongTarget,
            ),
            // A 302 to the wrong page is a wrong target.
            (
                vec![(302, Some("/")), (200, None)],
                "/new",
                Outcome::WrongTarget,
            ),
            (
                vec![
                    (301, Some("/a")),
                    (301, Some("/b")),
                    (301, Some("/new")),
                    (200, None),
                ],
                "/new",
                Outcome::ChainTooLong,
            ),
            // A long chain to a missing page is broken.
            (
                vec![
                    (301, Some("/a")),
                    (301, Some("/b")),
                    (301, Some("/c")),
                    (404, None),
                ],
                "/new",
                Outcome::Broken,
            ),
            (
                vec![(301, Some("/new")), (500, None)],
                "/new",
                Outcome::Broken,
            ),
        ];
        for (steps, expected, outcome) in cases {
            let chain = chain(&steps, expected);
            assert_eq!(classify(&chain, &options), outcome, "{steps:?}");
        }
    }

    #[test]
    fn a_step_on_the_same_origin_keeps_the_credentials() {
        let current = url("https://review:secret@staging.example/old");
        let same = with_credentials_of(url("https://staging.example/new"), &current);
        assert_eq!(same.as_str(), "https://review:secret@staging.example/new");
        let other = with_credentials_of(url("https://www.new.example/new"), &current);
        assert_eq!(other.as_str(), "https://www.new.example/new");
        let own = with_credentials_of(url("https://other@staging.example/new"), &current);
        assert_eq!(own.as_str(), "https://other@staging.example/new");
    }

    #[test]
    fn the_trailing_slash_follows_the_normalizer() {
        let chain = chain(&[(301, Some("/new/")), (200, None)], "/new");
        assert_eq!(classify(&chain, &Options::default()), Outcome::Ok);
        let strict = Options {
            normalizer: Normalizer::new()
                .with_trailing_slash(crate::inventory::TrailingSlash::Keep),
            ..Options::default()
        };
        assert_eq!(classify(&chain, &strict), Outcome::WrongTarget);
    }

    #[test]
    fn the_outcomes_are_in_the_order_of_their_severity() {
        let mut sorted = Outcome::ALL;
        sorted.sort();
        assert_eq!(sorted, Outcome::ALL);
        let names: Vec<&str> = Outcome::ALL.iter().map(|outcome| outcome.name()).collect();
        assert_eq!(
            names,
            [
                "loop",
                "broken",
                "chain_too_long",
                "wrong_target",
                "not_permanent",
                "ok"
            ]
        );
    }
}
