//! The error type of the library, [`Error`], and its [`Result`] (f0015).

use crate::inventory::RuleError;

/// The error of the library (f0015).
///
/// The fetch of a page ([`utils::fetch_page_html_raw`](crate::utils::fetch_page_html_raw))
/// gives the variants `Url`, `NotHttp`, `Request`, and `Body`. Each of their
/// messages has the requested URL with its password hidden (`***`). A
/// mapping rule that is not valid gives [`Error::Rule`].
///
/// The cause is in [`std::error::Error::source`], for a report of the whole
/// chain.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The URL is not a valid absolute URL.
    #[error("the URL `{url}` is not valid")]
    Url {
        /// The URL that the caller gave, with its password hidden.
        url: String,
        /// The error of the URL parser.
        source: url::ParseError,
    },
    /// The URL is valid, but it is not an `http` or `https` URL with a host,
    /// for example `mailto:a@example.com` or `ftp://example.com/`.
    #[error("the URL `{url}` is not an http or https URL with a host")]
    NotHttp {
        /// The URL that the caller gave, with its password hidden.
        url: String,
    },
    /// The request failed before a response: DNS, connection, TLS, timeout,
    /// or too many redirects.
    #[error("the request for {url} failed")]
    Request {
        /// The requested URL, with its password hidden.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
    /// The response started, but its body could not be read. For example,
    /// the server closed the connection, the compressed body was not valid,
    /// or the time limit expired while the body was read.
    #[error("the body of {url} could not be read")]
    Body {
        /// The requested URL, with its password hidden.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
    /// The body of a success response is larger than the size limit of the
    /// fetch (see [`Limits`](crate::utils::Limits)).
    #[error("the body of {url} is larger than {limit} bytes")]
    TooLarge {
        /// The requested URL, with its password hidden.
        url: String,
        /// The size limit, in bytes.
        limit: usize,
    },
    /// A CSS selector of the main text of a site is not valid, or the parser
    /// does not support it (see
    /// [`content::Selectors::new`](crate::content::Selectors::new)).
    #[cfg(feature = "content")]
    #[error("the selector `{selector}` is not valid: {reason}")]
    Selector {
        /// The selector as the caller gave it, with no space at the start
        /// and the end.
        selector: String,
        /// The error of the parser.
        reason: String,
    },
    /// The threshold of the content check is not from 0 to 1 (see
    /// [`site::Check::with_content_threshold`](crate::site::Check::with_content_threshold)).
    #[cfg(all(feature = "crawl", feature = "seo", feature = "content"))]
    #[error("the threshold of the content check must be from 0 to 1, not {value}")]
    Threshold {
        /// The threshold that the caller gave.
        value: f64,
    },
    /// A staging host of the link check is not a host, or a host and a port
    /// (see [`site::Check::with_staging_hosts`](crate::site::Check::with_staging_hosts)).
    #[cfg(all(feature = "crawl", feature = "seo"))]
    #[error("the staging host `{value}` is not valid: {reason}")]
    StagingHost {
        /// The value that the caller gave.
        value: String,
        /// The reason.
        reason: &'static str,
    },
    /// A snapshot cannot be written or read (f0013), for example a
    /// directory that is not a snapshot, a file that is not valid, or an
    /// other schema version. A build with no feature `seo` cannot read a
    /// snapshot either.
    #[cfg(feature = "crawl")]
    #[error("the snapshot {path}: {reason}")]
    Snapshot {
        /// The directory of the snapshot.
        path: String,
        /// The reason.
        reason: String,
    },
    /// A page of a comparison of two pages cannot be fetched (f0020), for
    /// example because the headers of its site are not valid, or the guard
    /// refuses its URL.
    #[cfg(all(feature = "crawl", feature = "seo"))]
    #[error("the page {url} cannot be fetched: {reason}")]
    Page {
        /// The URL of the page, with its password hidden.
        url: String,
        /// The reason.
        reason: String,
    },
    /// A screenshot or its comparison fails (f0012), for example a Chrome
    /// that does not start, a page that does not load, or an image that is
    /// not PNG.
    #[cfg(feature = "visual")]
    #[error("the visual check: {reason}")]
    Visual {
        /// The reason.
        reason: String,
    },
    /// A template of an HTML page does not render (see
    /// [`site::Report::content_html`](crate::site::Report::content_html)).
    /// This is a defect of webdiff, not of the sites.
    #[cfg(feature = "html")]
    #[error("the template {name} does not render: {reason}")]
    Template {
        /// The name of the template.
        name: String,
        /// The error of the template engine.
        reason: String,
    },
    /// A crawl cannot start (see
    /// [`Crawler::new`](crate::crawl::Crawler::new)).
    #[cfg(feature = "crawl")]
    #[error("the crawl of {url} cannot start: {reason}")]
    NotStarted {
        /// The start URL, with its password hidden.
        url: String,
        /// The reason.
        reason: crate::crawl::NotStarted,
    },
    /// A crawl found no page with a 2xx status on the origin of its site. The
    /// crawl is one of a site comparison, or the source of a redirect check.
    #[cfg(feature = "crawl")]
    #[error(
        "the crawl of {url} found no page: {reason}{}",
        hint.map(|hint| format!(". {hint}")).unwrap_or_default()
    )]
    NoPage {
        /// The start URL, with its password hidden.
        url: String,
        /// The first request error, or the status of the start URL.
        reason: String,
        /// Advice, when webdiff knows a likely cause (see
        /// [`Crawl::hint`](crate::crawl::Crawl::hint)).
        hint: Option<&'static str>,
    },
    /// A redirect check cannot start (see
    /// [`redirects::Check::run`](crate::redirects::Check::run)).
    #[cfg(feature = "crawl")]
    #[error("the redirect check cannot start: {reason}")]
    RedirectsNotStarted {
        /// The reason.
        reason: crate::crawl::NotStarted,
    },
    /// The file of the old URLs of a redirect check cannot be read.
    #[cfg(feature = "crawl")]
    #[error("the file {path} cannot be read: {source}")]
    UrlFile {
        /// The path of the file.
        path: String,
        /// The error of the read, for example `NotFound`.
        source: std::io::Error,
    },
    /// A line of the file of the old URLs of a redirect check is not an
    /// `http` or `https` URL.
    #[cfg(feature = "crawl")]
    #[error("line {line} of {path} is not an http or https URL: {text}")]
    UrlLine {
        /// The path of the file.
        path: String,
        /// The number of the line, from 1.
        line: usize,
        /// The text of the line, with a password hidden.
        text: String,
    },
    /// The source of the old URLs of a redirect check has no URL.
    #[cfg(feature = "crawl")]
    #[error("{from} has no URL")]
    NoOldUrl {
        /// The source as a noun phrase, with its password hidden, for
        /// example `the source urls.txt`.
        from: String,
    },
    /// A sitemap cannot be read (see [`crate::crawl::sitemap`]).
    #[cfg(feature = "crawl")]
    #[error("the sitemap {url} cannot be read: {reason}")]
    Sitemap {
        /// The URL of the sitemap, with its password hidden.
        url: String,
        /// The reason, for example `HTTP 500`.
        reason: String,
    },
    /// A `robots.txt` cannot be read (see
    /// [`sitemap::robots`](crate::crawl::sitemap::robots)).
    #[cfg(feature = "crawl")]
    #[error("the file {url} cannot be read: {reason}")]
    RobotsTxt {
        /// The URL of the file, with its password hidden.
        url: String,
        /// The reason, for example a refusal of the guard.
        reason: String,
    },
    /// A mapping rule is not valid (see
    /// [`MapRule`](crate::inventory::MapRule)).
    #[error(transparent)]
    Rule(#[from] RuleError),
}

impl Error {
    /// The message with each cause, for example `the request for
    /// https://a.example/ failed: operation timed out`. The [`Display`] form
    /// has only the first message, and [`std::error::Error::source`] the
    /// causes.
    ///
    /// [`Display`]: std::fmt::Display
    pub fn report(&self) -> String {
        chain(self)
    }
}

/// The message of `error` and of each of its causes, separated by `: `. A
/// cause whose message is already in the text does not repeat.
pub(crate) fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(inner) = source {
        let message = inner.to_string();
        if !text.contains(&message) {
            text.push_str(": ");
            text.push_str(&message);
        }
        source = inner.source();
    }
    text
}

/// A result with the [`Error`] of the library.
pub type Result<T, E = Error> = std::result::Result<T, E>;
