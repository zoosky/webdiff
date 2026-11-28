//! The `page` command: it crawls the site of the first URL and prints the
//! URLs of its pages.
//!
//! The command does not use the second URL yet. f0020 describes the
//! comparison of two pages.

use crate::crawl::{self, shown, shown_text};
use crate::options::Cli;
use crate::output;

/// Crawls the site of `url1` and prints the URLs of its pages on stdout.
///
/// A status line goes to stderr, so stdout holds only the result. Each URL
/// hides its password.
///
/// # Errors
///
/// Returns a message for the user when the crawl cannot start, when it
/// finds no page with a 2xx status, or when the result cannot be written. A
/// closed stdout is not an error.
pub async fn run(cli: &Cli, url1: &str, url2: &str) -> Result<(), String> {
    eprintln!(
        "Comparing pages: {} and {}",
        shown_text(url1),
        shown_text(url2)
    );

    let website = crawl::website(url1, cli)?;
    let crawl = crawl::crawl(website).await;
    if !crawl.found_a_page() {
        return Err(crawl::no_page_message(
            &shown_text(url1),
            &crawl.failure_reason(),
        ));
    }

    let urls: Vec<String> = crawl.pages.iter().map(|page| shown(&page.url)).collect();
    output::write_stdout(&format!("{urls:?}\n"))
}
