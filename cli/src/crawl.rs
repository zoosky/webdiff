//! The crawl of one site with `spider`, as a list of crawled pages.

use spider::page::Page;
use spider::tokio::sync::broadcast::error::RecvError;
use spider::website::Website;
use webdiff::inventory::CrawledPage;
use webdiff::url::Url;

use crate::options::Cli;

/// The number of pages that the page channel holds before the collector
/// receives them. The collector only copies the URL, the status, the
/// redirect target, and the content type of each page, so it keeps up with
/// the crawl.
const CHANNEL_CAPACITY: usize = 512;

/// The result of one crawl.
pub struct Crawl {
    /// One entry for each URL that the crawl requested.
    pub pages: Vec<CrawledPage>,
    /// The number of pages that the collector lost, because the channel was
    /// full. When it is not 0, the inventory is incomplete.
    pub lost: u64,
    /// The first request error of the crawl, for example "connection
    /// refused".
    pub first_error: Option<String>,
}

/// `url` for a message or for the output, with `***` in place of a
/// password. A CI log must not show the credentials of a staging site.
pub fn shown(url: &Url) -> String {
    let mut url = url.clone();
    if url.password().is_some() {
        // This call fails only for a URL that cannot have credentials.
        let _ = url.set_password(Some("***"));
    }
    url.into()
}

/// Builds the crawl of the site at `url` with the global crawl options.
///
/// # Errors
///
/// Returns a message for the user when `spider` cannot parse `url`. This is
/// the only reason why `Website::build` fails, and its error value is the
/// `Website` itself, with no detail.
pub fn website(url: &str, cli: &Cli) -> Result<Website, String> {
    let mut website = Website::new(url);

    website.with_tld(cli.tld);

    if let Some(delay) = cli.delay {
        website.with_delay(delay);
    }

    website.build().map_err(|_| {
        let url = Url::parse(url).map_or_else(|_| url.to_owned(), |url| shown(&url));
        format!("The crawl of {url} cannot start: spider cannot parse the URL.")
    })
}

/// Crawls `website` and collects each page that the crawl requested.
///
/// # Errors
///
/// Returns a message for the user when the collector task fails.
pub async fn crawl(mut website: Website) -> Result<Crawl, String> {
    let mut receiver = website.subscribe(CHANNEL_CAPACITY);
    let collector = tokio::spawn(async move {
        let mut crawl = Crawl {
            pages: Vec::new(),
            lost: 0,
            first_error: None,
        };
        loop {
            match receiver.recv().await {
                Ok(page) => {
                    if crawl.first_error.is_none() {
                        crawl.first_error = page.error_status.as_ref().map(ToString::to_string);
                    }
                    crawl.pages.extend(crawled_page(&page));
                }
                Err(RecvError::Lagged(count)) => crawl.lost += count,
                Err(RecvError::Closed) => return crawl,
            }
        }
    });

    website.crawl().await;
    // This drops the sender, so the collector receives `Closed` after the
    // last page.
    website.unsubscribe();

    collector
        .await
        .map_err(|error| format!("The page collector failed: {error}"))
}

/// The crawled page of a `spider` page, or `None` when its URL is not
/// valid.
fn crawled_page(page: &Page) -> Option<CrawledPage> {
    let url = Url::parse(page.get_url()).ok()?;
    let redirect = page
        .final_redirect_destination
        .as_deref()
        .and_then(|target| Url::parse(target).ok())
        .filter(|target| *target != url);
    let content_type = page
        .headers
        .as_ref()
        .and_then(|headers| headers.get("content-type"))
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    Some(CrawledPage {
        url,
        status: page.status_code.as_u16(),
        redirect,
        content_type,
    })
}
