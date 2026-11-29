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
    /// the server closed the connection, or the compressed body was not
    /// valid.
    #[error("the body of {url} could not be read")]
    Body {
        /// The requested URL, with its password hidden.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
    /// A mapping rule is not valid (see
    /// [`MapRule`](crate::inventory::MapRule)).
    #[error(transparent)]
    Rule(#[from] RuleError),
}

/// A result with the [`Error`] of the library.
pub type Result<T, E = Error> = std::result::Result<T, E>;
