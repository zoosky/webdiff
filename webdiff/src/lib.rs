#![warn(missing_docs)]
//! webdiff compares websites, for website migration and redesign
//! verification.
//!
//! The library is at an early stage. It has:
//!
//! - The page inventory comparison of two sites ([`inventory`]): URL
//!   normalization, the mapping of old URLs to the new site, and the classes
//!   matched, missing, and new.
//! - The fetch of one page ([`utils::fetch_page_html_raw`]).
//! - The check of the redirects of old URLs ([`redirects`]).
//! - A load test plan for driller from the pages of a crawl (`plan`, with
//!   the Cargo feature `plan`, on by default).
//! - Full-page screenshots in headless Chrome, and their comparison
//!   (`visual`, with the Cargo feature `visual`, off by default).
//! - The crawl of a site, with a guard against requests to internal
//!   services (`crawl`, with the Cargo feature `crawl`, on by default).
//! - The SEO metadata of a page, and the comparison of a page pair
//!   (`seo`, with the Cargo feature `seo`, on by default).
//! - The main text of a page, the comparison of the text of a page pair, and
//!   the check for mojibake (`content`, with the Cargo feature `content`, on
//!   by default).
//! - The comparison of an old site and a new site, with a report as JSON or
//!   as text (`site`, with the features `crawl` and `seo`). With the feature
//!   `html`, on by default, also as an HTML report, and as an HTML page of
//!   the content changes.

/// The fetch of one page ([`utils::fetch_page_html_raw`]).
pub mod utils;

#[cfg(any(feature = "crawl", feature = "visual"))]
mod address;

#[cfg(feature = "content")]
pub mod content;
#[cfg(feature = "crawl")]
pub mod crawl;
mod error;
#[cfg(any(feature = "seo", feature = "content"))]
mod html;
pub mod inventory;
#[cfg(feature = "plan")]
pub mod plan;

pub mod redirects;

#[cfg(feature = "visual")]
pub mod visual;

#[cfg(feature = "seo")]
pub mod seo;

#[cfg(all(feature = "crawl", feature = "seo"))]
pub mod site;

#[cfg(all(feature = "crawl", feature = "seo"))]
pub mod page;

/// The HTTP client crate. The public API uses its types: [`Client`],
/// [`ClientBuilder`], the `StatusCode` of [`utils::PageResponse`], and the
/// `Error` in the source of [`Error`]. With this re-export, a user
/// of webdiff can name these types with no own `reqwest` dependency.
pub use reqwest;

/// The URL crate. The [`inventory`] API uses its [`Url`](url::Url) type.
/// With this re-export, a user of webdiff can name it with no own `url`
/// dependency.
pub use url;

/// The regular expression crate. The `crawl` API takes its `RegexSet`
/// for the patterns of the URLs that a crawl or a check does not request.
/// With this re-export, a user of webdiff can make one with no own `regex`
/// dependency.
pub use regex;

pub use error::{Error, Result};

/// The asynchronous Client to make requests with.
pub type Client = reqwest::Client;
/// The asynchronous Client Builder.
pub type ClientBuilder = reqwest::ClientBuilder;
