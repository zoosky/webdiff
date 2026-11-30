//! The notices of a site comparison ([`Notice`]), and the callback that
//! gets them ([`super::Check::on_notice`]).

use std::sync::Arc;

use crate::crawl;

/// A notice of a comparison: a fact that changes the result, for the user.
/// [`Check::on_notice`](super::Check::on_notice) gives each notice to a callback, at the time that it
/// occurs.
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Notice {
    /// A notice of the crawl of the old site or of the new site.
    #[error("{0}")]
    Crawl(crawl::Notice),
    /// The headers of a site are not valid, so its files cannot be read.
    #[error("the files of {url} cannot be read: {reason}")]
    FilesUnreadable {
        /// The start URL of the site, with its password hidden.
        url: String,
        /// The reason.
        reason: String,
    },
    /// The link check cannot send its requests, so the assets of the new
    /// site get no status (f0011).
    #[error("the links and the assets of {url} cannot be checked: {reason}")]
    LinksUnchecked {
        /// The start URL of the site, with its password hidden.
        url: String,
        /// The reason.
        reason: String,
    },
    /// `robots.txt` gives a 5xx status. RFC 9309 takes this as a disallow
    /// of each path.
    #[error("{url} gives HTTP {status}. RFC 9309 takes this as a disallow of each path")]
    RobotsUnavailable {
        /// The URL of `robots.txt`, with its password hidden.
        url: String,
        /// The status.
        status: u16,
    },
    /// `robots.txt` cannot be read, so the comparison of the `robots.txt`
    /// files has no effect.
    #[error("{reason}. The comparison of the robots.txt files has no effect")]
    RobotsUnreadable {
        /// Why the file cannot be read.
        reason: String,
    },
    /// The sitemap cannot be read, so the comparison of the sitemaps has no
    /// effect.
    #[error("{reason}. The comparison of the sitemaps has no effect")]
    SitemapUnreadable {
        /// Why the sitemap cannot be read.
        reason: String,
    },
    /// The sitemap of a site lists URLs, but none on the origin of its
    /// crawl, for example the URLs of the production host on a staging
    /// site. So the comparison of the sitemaps has no effect.
    #[error(
        "the sitemap of {origin} lists no URL on that origin, so the comparison of the sitemaps has no effect"
    )]
    SitemapOffOrigin {
        /// The origin of the crawl.
        origin: String,
    },
    /// A screenshot of a page failed (f0012). The other screenshots continue.
    #[cfg(feature = "visual")]
    #[error("no screenshot of {url} at {width} px: {reason}")]
    ScreenshotFailed {
        /// The URL of the page, with its password hidden.
        url: String,
        /// The viewport width, in CSS pixels.
        width: u32,
        /// The reason.
        reason: String,
    },
    /// The screenshots continue: `done` of `total` pages have their
    /// screenshots (f0012). It comes after each 10 pages, and after the
    /// last page.
    #[cfg(feature = "visual")]
    #[error("screenshots of {done} of {}", super::text::pages(*total))]
    ScreenshotProgress {
        /// The pages with their screenshots.
        done: usize,
        /// The pages to take.
        total: usize,
    },
    /// No element matched the main selector on one site or both, for some
    /// compared page pairs. Their text comes from the whole page, with no
    /// `header`, `nav`, `footer`, and `aside` (f0010).
    #[cfg(feature = "content")]
    #[error("in {}", super::text::fallback(*pairs, *compared))]
    ContentFallback {
        /// The number of these pairs.
        pairs: usize,
        /// The number of compared pairs.
        compared: usize,
    },
}

/// A callback of the notices of a comparison (see [`Check::on_notice`](super::Check::on_notice)).
pub(super) type Callback = Arc<dyn Fn(&Notice) + Send + Sync>;

/// The callback of the notices of a comparison, or none.
#[derive(Clone, Default)]
pub(super) struct Notify(pub(super) Option<Callback>);

impl Notify {
    /// Gives `notice` to the callback.
    pub(super) fn send(&self, notice: Notice) {
        if let Some(callback) = &self.0 {
            callback(&notice);
        }
    }
}

// Each test needs the notice of a feature.
#[cfg(all(test, any(feature = "content", feature = "visual")))]
mod tests {
    use super::*;

    #[cfg(feature = "content")]
    #[test]
    fn the_fallback_notice_gives_the_singular_for_one_pair() {
        let notice = |pairs, compared| Notice::ContentFallback { pairs, compared }.to_string();
        assert_eq!(
            notice(1, 1),
            "in 1 of 1 compared page pair, no element matched the main selector on a site. Its text comes from the whole page, with no header, nav, footer, and aside"
        );
        assert!(
            notice(2, 7).starts_with(
                "in 2 of 7 compared page pairs, no element matched the main selector on a site. Their text"
            ),
            "{}",
            notice(2, 7)
        );
    }

    #[cfg(feature = "visual")]
    #[test]
    fn the_progress_notice_gives_the_singular_for_one_page() {
        let notice = |done, total| Notice::ScreenshotProgress { done, total }.to_string();
        assert_eq!(notice(1, 1), "screenshots of 1 of 1 page");
        assert_eq!(notice(10, 100), "screenshots of 10 of 100 pages");
    }
}
