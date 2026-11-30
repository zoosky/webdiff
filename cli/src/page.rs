//! The `page` command: it crawls the site of the first URL and prints the
//! URLs of its pages, one on each line.
//!
//! The command does not use the second URL yet. f0020 describes the
//! comparison of two pages.

use std::collections::HashSet;

use webdiff::inventory::{CrawledPage, Inventory, Normalizer};
use webdiff::url::Url;

use crate::crawl::{self, shown};
use crate::options::Cli;
use crate::output;

/// Crawls the site of `url1` and prints the URLs of its pages on stdout,
/// one on each line, sorted (b0024). A page is as `webdiff site` counts it:
/// a URL with a 2xx status on the origin where the crawl landed, at its
/// final location, one time. So a URL that redirects, or that gives an
/// error status, is not in the list.
///
/// A status line goes to stderr, so stdout holds only the result. Each URL
/// hides its password.
///
/// # Errors
///
/// Returns a message for the user when the crawl cannot start, when it
/// finds no page with a 2xx status, or when the result cannot be written. A
/// closed stdout is not an error.
pub async fn run(cli: &Cli, url1: &Url) -> Result<(), String> {
    eprintln!("Crawling {}", shown(url1));

    let crawler = crawl::prepare(url1.as_str(), cli)?;
    let crawl = crawl::crawl(crawler).await;
    if !crawl.found_a_page() {
        return Err(crawl::failure_message(&crawl, &shown(url1)));
    }

    output::write_stdout(&lines(url1, crawl.pages))
}

/// The pages of the crawl of `start`, one on each line, as [`run`] says.
fn lines(start: &Url, crawled: Vec<CrawledPage>) -> String {
    let inventory = Inventory::new(start, crawled);
    let normalizer = Normalizer::new();
    let mut pages: Vec<&Url> = inventory
        .pages()
        .iter()
        .filter(|page| page.is_success())
        .map(CrawledPage::location)
        .collect();
    pages.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut seen = HashSet::new();
    let mut out = String::new();
    for page in pages {
        if seen.insert(normalizer.key(page)) {
            out.push_str(&shown(page));
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_list_has_each_page_one_time_and_no_other_url() {
        let start = url("https://www.example.com/");
        let crawled = vec![
            CrawledPage::new(url("https://www.example.com/b.html"), 200),
            CrawledPage::new(url("https://www.example.com/"), 200),
            // A redirect to a page that has its own entry.
            CrawledPage::new(url("https://www.example.com/old.html"), 200)
                .with_redirect(url("https://www.example.com/b.html")),
            CrawledPage::new(url("https://www.example.com/missing.html"), 404),
            // An other host is not a page of the site.
            CrawledPage::new(url("https://cdn.example/a.html"), 200),
        ];

        assert_eq!(
            lines(&start, crawled),
            "https://www.example.com/\nhttps://www.example.com/b.html\n"
        );
    }
}
