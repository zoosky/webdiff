//! The respect for `robots.txt` of a crawl (f0008). `spider` reads the file
//! and refuses the URLs that it disallows. This module reads it before the
//! crawl, so webdiff can tell the user what the file changes.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use spider::website::Website;
use url::Url;

use super::{NotStarted, Notice, Notify};

/// Reads `robots.txt` of the start origin with `client`, before the crawl.
///
/// - A `Crawl-delay` of the file replaces the delay of `spider` (at most
///   60 s). This keeps the larger of the two values, so the delay of the
///   options stays the minimum. A longer wait of the file gives
///   [`Notice::CrawlDelay`], so a slow crawl does not look like a crawl that
///   does not move.
/// - `spider` does not read the file again in the crawl: it reads it only
///   one time.
///
/// # Errors
///
/// Returns [`NotStarted::RobotsDisallow`] when the file disallows the start
/// URL. `spider` also refuses each URL when the request of the file gives
/// HTTP 401 or 403, for example for a staging site with a wrong password.
pub async fn prepare(
    website: &mut Website,
    client: &spider::Client,
    notify: &Notify,
) -> Result<(), NotStarted> {
    let delay = website.configuration.delay;
    // The connector of the client needs the background runtime of `spider`.
    // `Website::crawl` starts it, but this request comes first. Without it,
    // the request fails, and `spider` then allows each URL.
    spider::utils::connect::init_background_runtime();
    website.configure_robots_parser(client).await;
    let wait = website.configuration.delay;
    if wait > delay {
        notify.send(Notice::CrawlDelay {
            origin: origin(website),
            delay: Duration::from_millis(wait),
        });
    }
    website.configuration.delay = wait.max(delay);

    let start = website.get_base_link().inner().to_string();
    if !website.is_allowed_robots(&start) {
        return Err(NotStarted::RobotsDisallow {
            user_agent: website
                .configuration
                .user_agent
                .as_deref()
                .map_or("*", |agent| agent.as_str())
                .to_owned(),
        });
    }
    Ok(())
}

/// The URLs that `robots.txt` disallows, each one time. `spider` calls the
/// callback of [`collect_blocked`] for each refused link, also for a link
/// that many pages have.
pub type Blocked = Arc<Mutex<std::collections::HashSet<String>>>;

/// Makes `website` collect the URLs that `robots.txt` disallows.
pub fn collect_blocked(website: &mut Website) -> Blocked {
    let blocked = Blocked::default();
    let sink = Arc::clone(&blocked);
    website.with_on_link_blocked_callback(Some(move |link: String| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(link);
    }));
    blocked
}

/// Gives [`Notice::RobotsBlocked`] when `robots.txt` disallowed URLs that
/// the crawl of `website` found. A page that only one of two sites
/// disallows shows as missing or new in a comparison, so the user must know.
/// `count` is the length of [`disallowed`], so the notice and the report
/// give the same number.
pub fn report_blocked(website: &Website, count: usize, notify: &Notify) {
    if count > 0 {
        notify.send(Notice::RobotsBlocked {
            origin: origin(website),
            count,
        });
    }
}

/// The URLs of `blocked`, sorted, each one time, with no credentials. A link
/// that is not a URL does not count.
pub fn disallowed(blocked: &Blocked) -> Vec<Url> {
    let mut urls: Vec<Url> = blocked
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(|link| Url::parse(link).ok())
        .map(|mut url| {
            // These calls fail only for a URL that cannot have credentials.
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url
        })
        .collect();
    urls.sort();
    urls.dedup();
    urls
}

/// The origin of the start URL of `website`, for a message.
fn origin(website: &Website) -> String {
    website.get_url_parsed().as_deref().map_or_else(
        || website.get_base_link().inner().to_string(),
        |url| url.origin().ascii_serialization(),
    )
}
