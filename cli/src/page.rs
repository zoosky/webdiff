//! The `page` command: it crawls the site of the first URL and prints the
//! URLs of its pages.
//!
//! The command does not use the second URL yet. f0020 describes the
//! comparison of two pages.

use webdiff::url::Url;

use crate::crawl::{self, shown};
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
pub async fn run(cli: &Cli, url1: &Url, url2: &Url) -> Result<(), String> {
    eprintln!("Comparing pages: {} and {}", shown(url1), shown(url2));

    let website = crawl::website(url1.as_str(), cli)?;
    let crawl = crawl::crawl(website).await;
    if !crawl.found_a_page() {
        return Err(crawl::no_page_message(
            &shown(url1),
            &crawl.failure_reason(),
        ));
    }

    let urls: Vec<String> = crawl.pages.iter().map(|page| shown(&page.url)).collect();
    output::write_stdout(&format!("{urls:?}\n"))
}
