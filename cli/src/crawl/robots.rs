//! The respect for `robots.txt` of a crawl (f0008). `spider` reads the file
//! and refuses the URLs that it disallows. This module reads it before the
//! crawl, so webdiff can tell the user what the file changes.

use std::sync::{Arc, Mutex, PoisonError};

use spider::website::Website;

/// Reads `robots.txt` of the start origin with `client`, before the crawl.
///
/// - A `Crawl-delay` of the file replaces the delay of `spider` (at most
///   60 s). This keeps the larger of the two values, so `--delay` stays the
///   minimum. A longer wait of the file gives a message on stderr, so a slow
///   crawl does not look like a crawl that does not move.
/// - `spider` does not read the file again in the crawl: it reads it only
///   one time.
///
/// # Errors
///
/// Returns the reason for the user when the file disallows the start URL.
/// `spider` also refuses each URL when the request of the file gives HTTP
/// 401 or 403, for example for a staging site with a wrong password.
pub async fn prepare(website: &mut Website, client: &spider::Client) -> Result<(), String> {
    let delay = website.configuration.delay;
    // The connector of the client needs the background runtime of `spider`.
    // `Website::crawl` starts it, but this request comes first. Without it,
    // the request fails, and `spider` then allows each URL.
    spider::utils::connect::init_background_runtime();
    website.configure_robots_parser(client).await;
    let wait = website.configuration.delay;
    if wait > delay {
        eprintln!(
            "webdiff: robots.txt of {} asks for a Crawl-delay of {wait} ms, so the crawl waits {wait} ms between two requests. Use --ignore-robots for a site that you operate.",
            origin(website)
        );
    }
    website.configuration.delay = wait.max(delay);

    let start = website.get_base_link().inner().to_string();
    if !website.is_allowed_robots(&start) {
        return Err(format!(
            "robots.txt of the site disallows the start URL for the user agent `{}`, or the request of robots.txt gave HTTP 401 or 403. Use --ignore-robots for a site that you operate",
            website
                .configuration
                .user_agent
                .as_deref()
                .map_or("*", |agent| agent.as_str())
        ));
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

/// Gives a message on stderr when `robots.txt` disallowed URLs that the
/// crawl of `website` found. A page that only one of two sites disallows
/// shows as missing or new in a comparison, so the user must know.
pub fn report_blocked(website: &Website, blocked: &Blocked) {
    let count = blocked.lock().unwrap_or_else(PoisonError::into_inner).len();
    if count > 0 {
        eprintln!(
            "webdiff: robots.txt of {} disallows {count} URLs that the crawl found, so the crawl did not request them. Use --ignore-robots for a site that you operate.",
            origin(website)
        );
    }
}

/// The origin of the start URL of `website`, for a message.
fn origin(website: &Website) -> String {
    website.get_url_parsed().as_deref().map_or_else(
        || website.get_base_link().inner().to_string(),
        |url| url.origin().ascii_serialization(),
    )
}
