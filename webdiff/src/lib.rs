pub extern crate reqwest;
pub extern crate tokio;
pub extern crate tokio_stream;
pub extern crate url;

/// Application utils.
pub mod utils;
/// A case-insensitive string, used for the budget paths and the external
/// domains of a [`configuration::Configuration`].
pub use case_insensitive_string::CaseInsensitiveString;

pub extern crate string_concat;

/// Configuration structure for `Website`.
pub mod configuration;
/// The asynchronous Client to make requests with.
pub type Client = reqwest::Client;
/// The asynchronous Client Builder.
pub type ClientBuilder = reqwest::ClientBuilder;
