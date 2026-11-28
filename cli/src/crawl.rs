//! The crawl of one site with `spider`, as a list of crawled pages.

use std::sync::{Arc, Mutex, PoisonError};

use spider::page::Page;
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
/// (b0013). A fixed limit also gives the same load on each machine, which is
/// polite to the site.
///
/// `cli/tests/large_site.rs` has a copy of this value. Change both.
pub const CONCURRENCY: usize = 16;

/// The result of one crawl.
#[derive(Debug, Default)]
pub struct Crawl {
    /// One entry for each URL that the crawl requested.
    pub pages: Vec<CrawledPage>,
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
/// The collector is a callback of `spider` that runs in the crawl task of
/// each page, before the crawl follows the links of the page. So the
/// collector cannot fall behind and lose a page, as the earlier page channel
/// did (b0012), and `spider` holds no page for a subscriber.
pub async fn crawl(mut website: Website) -> Crawl {
    let collected = Arc::new(Mutex::new(Crawl::default()));
    let sink = Arc::clone(&collected);
    website.with_on_should_crawl_callback_closure(Some(move |page: &Page| {
        let mut crawl = sink.lock().unwrap_or_else(PoisonError::into_inner);
        if crawl.first_error.is_none() {
            crawl.first_error = page.error_status.as_ref().map(ToString::to_string);
        }
        crawl.pages.extend(crawled_page(page));
        // True: follow the links of the page.
        true
    }));

    website.crawl().await;

    // `website` holds the callback, and with it the other `Arc`.
    drop(website);
    let mut crawl = collected.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut *crawl)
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
