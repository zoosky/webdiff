//! The requests of the link check (f0011): one `HEAD` request for each URL
//! on the new site that the crawl did not request.

use std::time::Duration;

use futures_util::StreamExt;
use regex::RegexSet;
use url::Url;

use super::Status;
use crate::crawl::credentials::{self, Access};
use crate::crawl::guard::{Guard, TOO_MANY_REDIRECTS};
use crate::crawl::sitemap::{Fetch, client};
use crate::site::{Notice, Notify, Site};
use crate::utils::shown;

/// The largest number of redirects that the check follows for one URL.
const MAX_REDIRECTS: usize = 10;

/// The status of each URL of `urls`, all on `origin`, with the options of
/// `site`: its guard, its headers, its cookies, its addresses, and the Basic
/// Auth of its start URL.
///
/// - A server that refuses `HEAD` with 405 or 501 gets a `GET`.
/// - The check follows a redirect only on `origin`, and only when the guard
///   permits it. A redirect to an other origin, or one that the guard
///   refuses, gives the target with no request.
/// - With a delay, the requests go one at a time, with the delay before each
///   request. Else at most the concurrency of the crawl go at the same time.
/// - A client that cannot be built gives [`Notice::LinksUnchecked`], and no
///   status.
pub(super) async fn statuses(
    urls: Vec<Url>,
    site: &Site,
    origin: &Url,
    notify: &Notify,
) -> Vec<(Url, Status)> {
    if urls.is_empty() {
        return Vec::new();
    }
    let options = &site.options;
    let fail = |reason: String| {
        notify.send(Notice::LinksUnchecked {
            url: shown(&site.start),
            reason,
        });
    };
    let access = match Access::new(&options.headers, &options.cookies, None) {
        Ok(access) => access,
        Err(reason) => {
            fail(reason.to_string());
            return Vec::new();
        }
    };
    let fetch = Fetch::of(options, access);
    let exclude = RegexSet::new(&options.exclude).unwrap_or_else(|_| RegexSet::empty());
    let (client, guard) = match client(origin, &site.start, &fetch, &exclude, false).await {
        Ok(client) => client,
        Err(reason) => {
            fail(reason);
            return Vec::new();
        }
    };
    let delay = options
        .delay
        .filter(|delay| *delay > 0)
        .map(Duration::from_millis);
    let concurrency = if delay.is_some() {
        1
    } else {
        options.concurrency.max(1)
    };
    let request = Request {
        client: &client,
        guard: &guard,
        start: &site.start,
        same_origin: origin.origin() == site.start.origin(),
    };
    futures_util::stream::iter(urls)
        .map(|url| {
            let request = &request;
            async move {
                if let Some(delay) = delay {
                    tokio::time::sleep(delay).await;
                }
                let status = request.status(&url).await;
                (url, status)
            }
        })
        .buffered(concurrency)
        .collect()
        .await
}

/// The client of the check, its guard, and the start URL of the site.
struct Request<'a> {
    client: &'a crate::Client,
    guard: &'a Guard,
    start: &'a Url,
    /// True when the URLs are on the origin of the start URL, so they get
    /// its Basic Auth.
    same_origin: bool,
}

impl Request<'_> {
    /// The status of `url`: its final status, and the URL where the check
    /// stopped when a redirect changed it. Or the reason when a request
    /// fails.
    async fn status(&self, url: &Url) -> Status {
        let mut current = url.clone();
        let mut last = None;
        for chain in 1..=MAX_REDIRECTS + 1 {
            let response = match self.send(&current).await {
                Ok(response) => response,
                // The error with no URL, so a reason shows no credentials.
                Err(error) => {
                    return Status::Failed(crate::error::chain(&error.without_url()));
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
                return Status::Known(status, redirect);
            };
            next.set_fragment(None);
            last = Some(status);
            // The check stays on the origin of the site, and in the guard. A
            // redirect loop is broken.
            if next.origin() != url.origin() {
                return Status::Known(status, Some(next));
            }
            match self.guard.check_redirect(&next, chain) {
                Ok(()) => {}
                Err(refusal) if refusal.reason() == TOO_MANY_REDIRECTS => {
                    return Status::Failed(format!("more than {MAX_REDIRECTS} redirects"));
                }
                Err(_) => return Status::Known(status, Some(next)),
            }
            current = next;
        }
        Status::Failed(format!(
            "more than {MAX_REDIRECTS} redirects, the last with HTTP {}",
            last.unwrap_or_default()
        ))
    }

    /// One `HEAD` request for `url`, or a `GET` when the server refuses
    /// `HEAD`.
    async fn send(&self, url: &Url) -> reqwest::Result<reqwest::Response> {
        let mut target = url.clone();
        // The Basic Auth of the start URL goes only to its origin.
        if self.same_origin {
            credentials::with_credentials_of(&mut target, self.start);
        }
        let response = self.client.head(target.as_str()).send().await?;
        if matches!(response.status().as_u16(), 405 | 501) {
            return self.client.get(target.as_str()).send().await;
        }
        Ok(response)
    }
}
