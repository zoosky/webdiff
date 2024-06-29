pub extern crate reqwest;
pub extern crate tokio;
pub extern crate tokio_stream;
pub extern crate url;

/// A page scraped.
pub mod page;
/// Application utils.
pub mod utils;
/// A website to crawl.
pub mod website;

pub use case_insensitive_string::CaseInsensitiveString;

#[macro_use]
pub extern crate string_concat;

/// Configuration structure for `Website`.
pub mod configuration;
/// The asynchronous Client to make requests with.
#[cfg(not(feature = "cache"))]
pub type Client = reqwest::Client;
#[cfg(not(feature = "cache"))]
/// The asynchronous Client Builder.
pub type ClientBuilder = reqwest::ClientBuilder;
