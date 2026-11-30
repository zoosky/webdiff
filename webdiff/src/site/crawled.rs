//! One crawled site of a comparison ([`Crawled`]).

use std::collections::HashMap;
use std::fmt;

use url::Url;

use super::Site;
use crate::Error;
use crate::crawl::Crawl;
use crate::inventory::{CrawledPage, Inventory};
use crate::seo::Metadata;
use crate::utils::shown;

/// One crawled site of a comparison. Its `Debug` form hides the password
/// of the start URL, and gives only the number of pages.
#[non_exhaustive]
pub struct Crawled {
    /// The start URL.
    pub start: Url,
    /// The inventory of the crawl.
    pub inventory: Inventory,
    /// The page limit of the crawl, or `None`.
    pub limit: Option<u32>,
    /// The limit, when the crawl stopped at it. Then the comparison is
    /// partial: a page that the crawl did not reach shows as missing or new.
    pub limit_reached: Option<u32>,
    /// The URLs that `robots.txt` of the site disallowed in the crawl
    /// ([`Crawl::robots_disallowed`]).
    pub robots_disallowed: Vec<Url>,
    /// The SEO metadata of each page, by the URL where the page is.
    pub metadata: HashMap<Url, Metadata>,
}

impl fmt::Debug for Crawled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Crawled")
            .field("start", &shown(&self.start))
            .field("origin", &shown(self.inventory.origin()))
            .field("pages", &self.inventory.pages().len())
            .field("limit", &self.limit)
            .field("limit_reached", &self.limit_reached)
            .field("robots_disallowed", &self.robots_disallowed.len())
            .finish_non_exhaustive()
    }
}

/// The crawled site of `site`, from its `crawl`.
///
/// # Errors
///
/// Returns [`Error::NotStarted`] for a crawl that did not start, and
/// [`Error::NoPage`] for a crawl with no page with a 2xx status on the
/// origin of the site.
pub(super) fn crawled(site: &Site, crawl: Crawl) -> Result<Crawled, Error> {
    let reason = crawl.failure_reason();
    let Crawl {
        pages,
        not_started,
        limit_reached,
        hint,
        metadata,
        robots_disallowed,
        ..
    } = crawl;
    let inventory = Inventory::new(&site.start, pages);
    if inventory.pages().iter().any(CrawledPage::is_success) {
        return Ok(Crawled {
            start: site.start.clone(),
            inventory,
            limit: site.options.limit,
            limit_reached,
            robots_disallowed,
            metadata,
        });
    }
    let url = shown(&site.start);
    Err(match not_started {
        Some(reason) => Error::NotStarted { url, reason },
        None => Error::NoPage { url, reason, hint },
    })
}
