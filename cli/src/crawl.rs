//! The crawl of one site with `spider`, as a list of crawled pages.

use spider::page::Page;
use spider::tokio::sync::broadcast::error::RecvError;
use spider::website::Website;
use webdiff::inventory::CrawledPage;
use webdiff::url::Url;

use crate::options::Cli;

/// The maximum number of requests that the crawl of one site sends at the
/// same time.
///
/// Without a limit, `spider` derives the concurrency from the CPU count: 20
/// on a CI runner with 4 vCPUs, and 144 on a machine with 12 cores. With
/// 144, the crawl opened a new TCP connection for almost each request
/// (b0013), and the page channel overflowed (b0012). A fixed limit also
/// gives the same load on each machine, which is polite to the site.
pub const CONCURRENCY: usize = 16;

/// The number of pages that the page channel holds before the collector
/// receives them.
///
/// After each page, a crawl task waits until the collector confirms the
/// page (the channel guard of [`crawl`]). So the channel holds at most
/// [`CONCURRENCY`] pages, and a capacity of that size cannot overflow.
const CHANNEL_CAPACITY: usize = 512;

// The channel must hold one page of each crawl task.
const _: () = assert!(CHANNEL_CAPACITY >= CONCURRENCY);

/// The environment variable that sets an other channel capacity, for the
/// tests. A test sets the capacity to [`CONCURRENCY`], the smallest size
/// that must not lose a page.
const CAPACITY_VARIABLE: &str = "WEBDIFF_PAGE_CHANNEL_CAPACITY";

/// The capacity of the page channel: [`CAPACITY_VARIABLE`], or
/// [`CHANNEL_CAPACITY`].
fn channel_capacity() -> usize {
    std::env::var(CAPACITY_VARIABLE)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&capacity| capacity > 0)
        .unwrap_or(CHANNEL_CAPACITY)
}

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
    website.with_concurrency_limit(Some(CONCURRENCY));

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
    let mut receiver = website.subscribe(channel_capacity());
    // With the guard, a crawl task waits after each page until the collector
    // confirms it with `inc`, so at most CONCURRENCY pages wait in the
    // channel. Without it, a slow collector can lose pages (b0012).
    let mut guard = website.subscribe_guard();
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
                    if let Some(guard) = guard.as_mut() {
                        guard.inc();
                    }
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
