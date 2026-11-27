//! webdiff compares websites, for website migration and redesign
//! verification.
//!
//! The library is at an early stage. It has a crawl configuration
//! ([`configuration::Configuration`]) and the fetch of one page
//! ([`utils::fetch_page_html_raw`]).

/// Application utils.
pub mod utils;

/// Configuration structure for `Website`.
pub mod configuration;

/// The asynchronous Client to make requests with.
pub type Client = reqwest::Client;
/// The asynchronous Client Builder.
pub type ClientBuilder = reqwest::ClientBuilder;
