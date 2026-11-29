//! webdiff compares websites, for website migration and redesign
//! verification.
//!
//! The library is at an early stage. It has:
//!
//! - The page inventory comparison of two sites ([`inventory`]): URL
//!   normalization, the mapping of old URLs to the new site, and the classes
//!   matched, missing, and new.
//! - A crawl configuration ([`configuration::Configuration`]).
//! - The fetch of one page ([`utils::fetch_page_html_raw`]).
//! - The check of the redirects of old URLs ([`redirects`]).
//! - The SEO metadata of a page, and the comparison of a page pair
//!   (`seo`, with the Cargo feature `seo`).

/// The fetch of one page ([`utils::fetch_page_html_raw`]).
pub mod utils;

/// The crawl configuration.
pub mod configuration;

pub mod inventory;

pub mod redirects;

#[cfg(feature = "seo")]
pub mod seo;

/// The HTTP client crate. The public API uses its types: [`Client`],
/// [`ClientBuilder`], the `StatusCode` of [`utils::PageResponse`], and the
/// `Error` in the source of [`utils::FetchError`]. With this re-export, a user
/// of webdiff can name these types with no own `reqwest` dependency.
pub use reqwest;

/// The URL crate. The [`inventory`] API uses its [`Url`](url::Url) type.
/// With this re-export, a user of webdiff can name it with no own `url`
/// dependency.
pub use url;

/// The asynchronous Client to make requests with.
pub type Client = reqwest::Client;
/// The asynchronous Client Builder.
pub type ClientBuilder = reqwest::ClientBuilder;
