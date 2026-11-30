//! The scope of the crawl of the new site, and the status of a URL in the
//! crawl (f0011).

use std::collections::HashMap;

use regex::RegexSet;
use url::Url;

use super::Status;
use crate::inventory::{CrawledPage, Normalizer};
use crate::site::Crawled;

/// The scope of the crawl of the new site: the patterns of `--exclude` and
/// `--include`, and the depth.
pub(super) struct Scope {
    /// The patterns of the URLs that the crawl does not request.
    pub(super) exclude: RegexSet,
    /// The patterns of the links that the crawl follows, or `None` for each
    /// link.
    include: Option<RegexSet>,
    /// The largest number of path segments, or `None` for no limit.
    depth: Option<usize>,
}

impl Scope {
    pub(super) fn new(options: &crate::crawl::Options) -> Self {
        let set =
            |patterns: &[String]| RegexSet::new(patterns).unwrap_or_else(|_| RegexSet::empty());
        Self {
            exclude: set(&options.exclude),
            include: (!options.include.is_empty()).then(|| set(&options.include)),
            // The default of the crawler is 25, and 0 means no limit.
            depth: Some(options.depth.unwrap_or(25)).filter(|depth| *depth > 0),
        }
    }

    /// True when the crawl can follow a link to `url`: it matches
    /// `--include`, and it is in the depth.
    pub(super) fn includes(&self, url: &Url) -> bool {
        let segments = url.path_segments().map_or(0, |segments| {
            segments.filter(|segment| !segment.is_empty()).count()
        });
        self.include
            .as_ref()
            .is_none_or(|include| include.is_match(url.as_str()))
            && self.depth.is_none_or(|depth| segments <= depth)
    }
}

/// The pages of the crawl of the new site, also those on other hosts, by
/// the requested URL and by the location. Each map has the normal form of
/// the URL, and the key of the normalizer, which can ignore a trailing
/// slash.
pub(super) struct Crawl<'a> {
    requested: HashMap<String, &'a CrawledPage>,
    located: HashMap<String, &'a CrawledPage>,
    requested_key: HashMap<String, &'a CrawledPage>,
    located_key: HashMap<String, &'a CrawledPage>,
    normalizer: &'a Normalizer,
}

impl<'a> Crawl<'a> {
    pub(super) fn new(new: &'a Crawled, normalizer: &'a Normalizer) -> Self {
        let mut crawl = Self {
            requested: HashMap::new(),
            located: HashMap::new(),
            requested_key: HashMap::new(),
            located_key: HashMap::new(),
            normalizer,
        };
        let pages = new
            .inventory
            .pages()
            .iter()
            .chain(new.inventory.other_hosts());
        for page in pages {
            let exact = |url: &Url| normalizer.normalize(url).to_string();
            crawl.requested.entry(exact(&page.url)).or_insert(page);
            crawl.located.entry(exact(page.location())).or_insert(page);
            crawl
                .requested_key
                .entry(normalizer.key(&page.url))
                .or_insert(page);
            crawl
                .located_key
                .entry(normalizer.key(page.location()))
                .or_insert(page);
        }
        crawl
    }

    /// The status of `url` in the crawl, or `None` when the crawl did not
    /// request it. The exact URL comes first: `/blog` and `/blog/` can have
    /// two statuses.
    pub(super) fn status(&self, url: &Url) -> Option<Status> {
        let exact = self.normalizer.normalize(url).to_string();
        let key = self.normalizer.key(url);
        let requested = self
            .requested
            .get(&exact)
            .or_else(|| self.requested_key.get(&key));
        if let Some(page) = requested {
            let redirect = page
                .redirect
                .as_ref()
                .filter(|location| {
                    self.normalizer.normalize(location) != self.normalizer.normalize(&page.url)
                })
                .cloned();
            return Some(Status::Known(page.status, redirect));
        }
        self.located
            .get(&exact)
            .or_else(|| self.located_key.get(&key))
            .map(|page| Status::Known(page.status, None))
    }

    /// The status of a URL on an other host, when the crawl requested it
    /// itself, for example with `--tld`. A crawl with credentials stops at
    /// a redirect to an other origin (b0021), so a 3xx status does not
    /// count, and the location of an other page does not either.
    pub(super) fn requested_status(&self, url: &Url) -> Option<Status> {
        let page = self
            .requested
            .get(&self.normalizer.normalize(url).to_string())?;
        (!(300..400).contains(&page.status))
            .then(|| Status::Known(page.status, page.redirect.clone()))
    }
}
