//! The `page` command: it crawls the site of the first URL and prints its
//! links.
//!
//! The command does not use the second URL yet. f0010 compares the content
//! of two pages.

use std::io::{self, Write as _};

use crate::crawl;
use crate::options::Cli;

/// Crawls the site of `url1` and prints its links on stdout.
///
/// # Errors
///
/// Returns a message for the user when the crawl cannot start, or when the
/// result cannot be written. A closed stdout (for example
/// `webdiff page ... | head`) is not an error (b0007).
pub async fn run(cli: &Cli, url1: &str, url2: &str) -> Result<(), String> {
    write_out(&format!("Comparing pages: {url1} and {url2}\n"))?;

    let mut website = crawl::website(url1, cli)?;
    website.crawl().await;

    let links: Vec<String> = website
        .get_links()
        .iter()
        .map(|link| link.inner().to_string())
        .collect();
    write_out(&format!("{links:?}"))
}

/// Writes `text` to stdout.
///
/// # Errors
///
/// Returns a message when the write fails. A closed stdout is not an error.
fn write_out(text: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result.map_err(|error| format!("The result cannot be written: {error}")),
    }
}
