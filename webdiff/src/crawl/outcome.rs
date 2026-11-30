//! The result of a crawl ([`Crawl`]), why a crawl did not start
//! ([`NotStarted`]), and the notices of a crawl ([`Notice`]).

#[cfg(any(feature = "seo", feature = "content"))]
use std::collections::HashMap;
use std::time::Duration;

#[cfg(feature = "content")]
use crate::content::Text;
use crate::inventory::CrawledPage;
#[cfg(feature = "seo")]
use crate::seo::Metadata;
#[cfg(feature = "seo")]
use crate::site::links::References;
use url::Url;

use super::credentials::AccessError;

/// The result of one crawl. It has more fields with the features `seo` and
/// `content`, so code outside the crate cannot name all of them.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Crawl {
    /// One entry for each URL that the crawl requested.
    pub pages: Vec<CrawledPage>,
    /// The first request error of the crawl, for example "connection
    /// refused".
    pub first_error: Option<String>,
    /// Why the crawl did not start, for example a `robots.txt` that
    /// disallows the start URL. Then `pages` is empty.
    pub not_started: Option<NotStarted>,
    /// The limit of [`Options::limit`](super::Options::limit), when the
    /// crawl stopped at it. Then a page that the crawl did not reach is not
    /// in `pages`, so a comparison with an other site is partial.
    pub limit_reached: Option<u32>,
    /// Advice for a crawl that found no page, when webdiff knows a likely
    /// cause, for example a start URL with credentials that redirects to an
    /// other origin (b0021).
    pub hint: Option<&'static str>,
    /// The URLs that `robots.txt` disallowed, sorted, each one time, with no
    /// credentials: the crawl found a link to each one and did not follow
    /// the link. A redirect of an other link can still reach such a URL. It
    /// is empty when the crawl ignores `robots.txt`
    /// ([`Options::respect_robots`](super::Options::respect_robots)). A page
    /// that only one of two sites disallows shows as missing or new in a
    /// comparison (f0022).
    pub robots_disallowed: Vec<Url>,
    /// The SEO metadata of each HTML page with a 2xx status, by the URL where
    /// the page is ([`CrawledPage::location`]). The crawl reads it only after
    /// [`Crawler::with_metadata`](super::Crawler::with_metadata) (f0009).
    #[cfg(feature = "seo")]
    pub metadata: HashMap<Url, Metadata>,
    /// The main text of each HTML page with a 2xx status, by the URL where
    /// the page is ([`CrawledPage::location`]). The crawl reads it only after
    /// [`Crawler::with_content`](super::Crawler::with_content) (f0010).
    #[cfg(feature = "content")]
    pub content: HashMap<Url, Text>,
    /// The links and the assets of each HTML page with a 2xx status, by the
    /// URL where the page is ([`CrawledPage::location`]). The crawl reads
    /// them only after [`Crawler::with_links`](super::Crawler::with_links)
    /// (f0011).
    #[cfg(feature = "seo")]
    pub references: HashMap<Url, References>,
}

/// The advice for a crawl with credentials whose start page redirects. The
/// crawl follows no redirect to an other origin.
pub(super) const OFF_ORIGIN_HINT: &str = "The crawl has credentials: a user name or a password in the URL, a cookie, or an Authorization header. So it follows no redirect to an other origin. Give the start URL on its final origin, for example with https";

impl Crawl {
    /// True when the crawl found a page with a 2xx status.
    pub fn found_a_page(&self) -> bool {
        self.pages.iter().any(CrawledPage::is_success)
    }

    /// The reason why the crawl found no page: the first request error, or
    /// the status of the start URL.
    pub fn failure_reason(&self) -> String {
        match (&self.first_error, self.pages.first()) {
            (Some(error), _) => error.clone(),
            (None, Some(page)) => format!("the start URL gave HTTP {}", page.status),
            (None, None) => "the crawl sent no request".to_owned(),
        }
    }
}

/// Why a crawl cannot start: in [`Error::NotStarted`](crate::Error), or in
/// [`Crawl::not_started`].
///
/// Each message names the field of [`Options`](super::Options) that it is
/// about, so a program can give the name of its own setting instead.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NotStarted {
    /// [`Options::concurrency`](super::Options::concurrency) is less than
    /// `min`, [`MIN_CONCURRENCY`](super::MIN_CONCURRENCY).
    #[error("the concurrency must be {min} or more for a crawl")]
    Concurrency {
        /// The smallest concurrency of a crawl.
        min: usize,
    },
    /// [`Options::limit`](super::Options::limit) is `Some(0)`.
    #[error("the limit must be 1 or more. Give no limit for a crawl of each page")]
    ZeroLimit,
    /// The headers or the cookies are not valid.
    #[error(transparent)]
    Access(#[from] AccessError),
    /// The crawl has credentials and
    /// [`Options::tld`](super::Options::tld). It would send the credentials
    /// to the other hosts of the root domain.
    #[error(
        "credentials do not permit a crawl of the other hosts of the root domain (`tld`). The crawl would send them to those hosts. Credentials are a user name or a password in the URL, a cookie, or an Authorization header"
    )]
    CredentialsWithTld,
    /// The crawler cannot parse the start URL.
    #[error("the crawler cannot parse the URL")]
    Url,
    /// A pattern of [`Options::exclude`](super::Options::exclude) is not a
    /// valid regular expression.
    #[error("the patterns of `exclude` are not valid: {0}")]
    Exclude(regex::Error),
    /// The start URL matches `pattern` of
    /// [`Options::exclude`](super::Options::exclude).
    #[error("its start URL matches the pattern `{pattern}` of `exclude`")]
    StartExcluded {
        /// The pattern.
        pattern: String,
    },
    /// A pattern of [`Options::include`](super::Options::include) is not a
    /// valid regular expression.
    #[error("the patterns of `include` are not valid: {0}")]
    Include(regex::Error),
    /// The HTTP client cannot be built, for example because the TLS backend
    /// cannot start.
    #[error("{0}")]
    Client(reqwest::Error),
    /// The patterns of the links that the crawl must not follow are not
    /// valid.
    #[error("the link blacklist is not valid: {0}")]
    Blacklist(regex::Error),
    /// `robots.txt` disallows the start URL for `user_agent`.
    #[error(
        "robots.txt of the site disallows the start URL for the user agent `{user_agent}`, or the request of robots.txt gave HTTP 401 or 403"
    )]
    RobotsDisallow {
        /// The user agent of the group of `robots.txt`.
        user_agent: String,
    },
}

/// `count` URLs, in the singular for 1: `1 URL`, `2 URLs` (b0025).
fn urls(count: usize) -> String {
    if count == 1 {
        "1 URL".to_owned()
    } else {
        format!("{count} URLs")
    }
}

/// The pronoun of `count` things: `it` for 1, else `them`.
fn them(count: usize) -> &'static str {
    if count == 1 { "it" } else { "them" }
}

/// A notice of a crawl: a fact that changes the result, for the user. A
/// crawl gives each notice to the callback of
/// [`Crawler::on_notice`](super::Crawler::on_notice), at the time that it
/// occurs.
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Notice {
    /// `robots.txt` asks for a `Crawl-delay` longer than
    /// [`Options::delay`](super::Options::delay). The crawl waits `delay`
    /// between two requests. It gives the notice before the first page, so a
    /// slow crawl does not look like a crawl that does not move.
    #[error(
        "robots.txt of {origin} asks for a Crawl-delay of {} ms, so the crawl waits {} ms between two requests",
        delay.as_millis(),
        delay.as_millis()
    )]
    CrawlDelay {
        /// The origin of the start URL.
        origin: String,
        /// The wait between two requests.
        delay: Duration,
    },
    /// `robots.txt` disallows `count` URLs that the crawl found. A page that
    /// only one of two sites disallows shows as missing or new in a
    /// comparison.
    #[error(
        "robots.txt of {origin} disallows {} that the crawl found, so the crawl did not request {}",
        urls(*count),
        them(*count)
    )]
    RobotsBlocked {
        /// The origin of the start URL.
        origin: String,
        /// The number of URLs.
        count: usize,
    },
    /// The sitemap of [`Options::from_sitemap`](super::Options::from_sitemap)
    /// cannot be read. The crawl keeps the pages that the links reach.
    #[error("{reason}. The crawl uses no URL of the sitemap")]
    SitemapUnreadable {
        /// Why the sitemap cannot be read, for example `the sitemap ...
        /// cannot be read: HTTP 404`.
        reason: String,
    },
    /// The sitemap of [`Options::from_sitemap`](super::Options::from_sitemap)
    /// gives `listed` URLs to the crawl, but none on the origin of the crawl.
    /// For a sitemap index, `listed` counts the URLs of the child sitemaps
    /// that the crawl read.
    #[error(
        "the crawl read {} from the sitemap {sitemap}, but none on {origin}, so it does not use {}",
        urls(*listed),
        them(*listed)
    )]
    SitemapOffOrigin {
        /// The URL of the sitemap, with its password hidden.
        sitemap: String,
        /// The origin of the crawl.
        origin: String,
        /// The number of URLs of the sitemap.
        listed: usize,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_robots_notice_gives_the_singular_for_one_url() {
        let notice = |count| {
            Notice::RobotsBlocked {
                origin: "https://www.example.com".to_owned(),
                count,
            }
            .to_string()
        };
        assert_eq!(
            notice(1),
            "robots.txt of https://www.example.com disallows 1 URL that the crawl found, so the crawl did not request it"
        );
        assert_eq!(
            notice(2),
            "robots.txt of https://www.example.com disallows 2 URLs that the crawl found, so the crawl did not request them"
        );
    }

    #[test]
    fn a_sitemap_notice_gives_the_singular_for_one_url() {
        let notice = |listed| {
            Notice::SitemapOffOrigin {
                sitemap: "https://www.example.com/sitemap.xml".to_owned(),
                origin: "https://staging.example".to_owned(),
                listed,
            }
            .to_string()
        };
        assert_eq!(
            notice(1),
            "the crawl read 1 URL from the sitemap https://www.example.com/sitemap.xml, but none on https://staging.example, so it does not use it"
        );
        assert_eq!(
            notice(2),
            "the crawl read 2 URLs from the sitemap https://www.example.com/sitemap.xml, but none on https://staging.example, so it does not use them"
        );
    }
}
