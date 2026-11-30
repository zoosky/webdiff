//! The requests of the link check (f0011): one `HEAD` request for each URL
//! on the new site that the crawl did not request.

use std::time::Duration;

use futures_util::StreamExt;
use regex::RegexSet;
use url::Url;

use super::Status;
use crate::crawl::credentials::{self, Access};
use crate::crawl::sitemap::{Fetch, client};
use crate::site::{Notice, Notify, Site};
use crate::utils::shown;

/// The status of each URL of `urls`, all on `origin`, with the options of
/// `site`: its guard, its headers, its cookies, its addresses, and the Basic
/// Auth of its start URL.
///
/// - A server that refuses `HEAD` with 405 or 501 gets a `GET`.
/// - With a delay, the requests go one at a time, with the delay between
///   two requests. Else at most the concurrency of the crawl go at the same
///   time.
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
    let (client, _guard) = match client(origin, &site.start, &fetch, &exclude).await {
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
    let same_origin = origin.origin() == site.start.origin();
    futures_util::stream::iter(urls.into_iter().enumerate())
        .map(|(index, url)| {
            let client = &client;
            async move {
                if let (Some(delay), true) = (delay, index > 0) {
                    tokio::time::sleep(delay).await;
                }
                let mut target = url.clone();
                // The Basic Auth of the start URL goes only to its origin.
                if same_origin {
                    credentials::with_credentials_of(&mut target, &site.start);
                }
                let status = status(client, &target).await;
                (url, status)
            }
        })
        .buffered(concurrency)
        .collect()
        .await
}

/// The status of `url`: its final status and its final URL after the
/// redirects, or the reason when the request fails.
async fn status(client: &crate::Client, url: &Url) -> Status {
    let mut response = client.head(url.as_str()).send().await;
    if let Ok(head) = &response
        && matches!(head.status().as_u16(), 405 | 501)
    {
        response = client.get(url.as_str()).send().await;
    }
    match response {
        Ok(response) => {
            let mut last = response.url().clone();
            // These calls fail only for a URL that cannot have credentials.
            let _ = last.set_username("");
            let _ = last.set_password(None);
            let mut first = url.clone();
            let _ = first.set_username("");
            let _ = first.set_password(None);
            let redirect = (last != first).then_some(last);
            Status::Known(response.status().as_u16(), redirect)
        }
        // The error with no URL, so a reason shows no credentials.
        Err(error) => Status::Failed(crate::error::chain(&error.without_url())),
    }
}
