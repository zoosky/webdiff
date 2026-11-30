//! The helpers of the crawl: the scheme of a start URL, the link blacklist
//! of `spider`, and the crawled page of a `spider` page.

use std::borrow::Cow;

use spider::compact_str::CompactString;
use spider::page::Page;
use spider::website::Website;
use url::Url;

use super::{NotStarted, guard};
use crate::inventory::CrawledPage;

/// `url` with `https://` at the start when it has no `://`, as spider
/// prepares a URL with no scheme. So `review:secret@staging.example/` is a
/// URL with credentials, not a URL with the scheme `review`.
pub(super) fn with_scheme(url: &str) -> Cow<'_, str> {
    if url.contains("://") {
        Cow::Borrowed(url)
    } else {
        Cow::Owned(format!("https://{url}"))
    }
}

/// Gives `website` the blacklist of the links that the crawl must not
/// follow: the patterns of the guard (b0019, see
/// [`guard::Guard::link_blacklist`]) and the patterns of
/// [`Options::exclude`] in `user` (b0005). Call it after
/// [`guard::Guard::learn`]. `spider` compiles the blacklist when the crawl
/// starts.
///
/// # Errors
///
/// Returns [`NotStarted::Blacklist`] when a pattern is not a valid regular
/// expression. `spider` uses an empty blacklist in that case, with no error,
/// so the crawl must not start.
pub(super) fn refuse_links(
    website: &mut Website,
    guard: &guard::Guard,
    user: Vec<String>,
) -> Result<(), NotStarted> {
    let mut patterns = guard.link_blacklist();
    patterns.extend(user);
    regex::RegexSet::new(&patterns).map_err(NotStarted::Blacklist)?;
    let blacklist: Vec<CompactString> = patterns.into_iter().map(CompactString::from).collect();
    website.with_blacklist_url(Some(blacklist));
    Ok(())
}

/// True when the content type of `crawled` is HTML, so the crawl reads its
/// metadata and its text.
#[cfg(any(feature = "seo", feature = "content"))]
pub(crate) fn is_html(crawled: &CrawledPage) -> bool {
    crawled
        .content_type
        .as_deref()
        .is_some_and(|kind| kind.to_ascii_lowercase().contains("html"))
}

/// The crawled page of a `spider` page, or `None` when its URL is not
/// valid.
pub(super) fn crawled_page(page: &Page) -> Option<CrawledPage> {
    let url = Url::parse(page.get_url()).ok()?;
    let status = page.status_code.as_u16();
    // A redirect response is a page only when the redirect policy stopped
    // at it: a crawl with Basic Auth stops at a redirect to an other origin
    // (b0021). Its `Location` is the final URL.
    let location = (300..400)
        .contains(&status)
        .then(|| page.headers.as_ref()?.get("location")?.to_str().ok())
        .flatten()
        .and_then(|location| url.join(location).ok());
    let redirect = page
        .final_redirect_destination
        .as_deref()
        .and_then(|target| Url::parse(target).ok())
        .or(location)
        .filter(|target| *target != url);
    let content_type = page
        .headers
        .as_ref()
        .and_then(|headers| headers.get("content-type"))
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    Some(CrawledPage {
        url,
        status,
        redirect,
        content_type,
    })
}
