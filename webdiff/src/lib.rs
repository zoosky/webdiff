//! webdiff compares websites, for website migration and redesign
//! verification.
//!
//! The library is at an early stage. It has a crawl configuration
//! ([`configuration::Configuration`]) and the fetch of one page
//! ([`utils::fetch_page_html_raw`]).

/// Application utils.
pub mod utils;

/// The crawl configuration.
pub mod configuration;

/// The HTTP client crate. The public API uses its types: [`Client`],
/// [`ClientBuilder`], and the `StatusCode`, `Response`, and `Error` of
/// [`utils::PageResponse`]. With this re-export, a user of webdiff can name
/// these types with no own `reqwest` dependency.
pub use reqwest;

/// The asynchronous Client to make requests with.
pub type Client = reqwest::Client;
/// The asynchronous Client Builder.
pub type ClientBuilder = reqwest::ClientBuilder;
