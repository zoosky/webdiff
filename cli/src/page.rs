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
use crate::site::entries;

/// Crawls the site of `url1` and prints the URLs of its pages on stdout,
/// one on each line, sorted (b0024). A page is as `webdiff site` counts it
/// with the default rule for a trailing slash: a URL with a 2xx status on
/// the origin where the crawl landed, at its final location, one time. So
/// a URL that redirects, that gives an error status, or that is on an
/// other origin, is not in the list.
///
/// A status line goes to stderr, so stdout holds only the result. Each URL
/// hides its password. `url2` is not used yet (f0020), and a note on stderr
/// says so.
///
/// # Errors
///
/// Returns a message for the user when the crawl cannot start, when it
/// finds no page with a 2xx status on the origin where it landed, or when
/// the result cannot be written. A closed stdout is not an error.
pub async fn run(cli: &Cli, url1: &Url, url2: Option<&Url>) -> Result<(), String> {
    eprintln!("webdiff: the crawl starts at {}.", shown(url1));
    if url2.is_some() {
        eprintln!("webdiff: the command does not use --url2 yet (f0020).");
    }

    let crawler = crawl::prepare(url1.as_str(), cli)?;
    let crawl = crawl::crawl(crawler).await;
    let message = crawl::failure_message(&crawl, &shown(url1));
    let limit_reached = crawl.limit_reached;
    let list = lines(url1, crawl.pages);
    // A crawl with each 2xx page on an other origin has no page of the
    // site, as for `webdiff site`.
    if list.is_empty() {
        return Err(message);
    }
    if let Some(limit) = limit_reached {
        eprintln!(
            "webdiff: the crawl stopped at the limit of {} (--limit). The list is partial.",
            entries(limit as usize, "page")
        );
    }
    output::write_stdout(&list)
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

    #[test]
    fn a_crawl_with_no_page_on_its_origin_gives_an_empty_list() {
        // The start answers 404, and its links go to an other host, as
        // with --tld.
        let start = url("https://example.com/");
        let crawled = vec![
            CrawledPage::new(url("https://example.com/"), 404),
            CrawledPage::new(url("https://www.example.com/a.html"), 200),
        ];

        assert_eq!(lines(&start, crawled), "");
    }
}
