//! The checks of the metadata of the pages of the new site.

use std::collections::BTreeMap;

use url::Url;

use super::Metadata;

/// A problem of a page of the new site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// The canonical link points to an other host, for example to the old
    /// host or to the staging host.
    CanonicalOtherHost,
    /// The page has `noindex`, and the old page does not.
    Noindex,
    /// More than one page has the same title.
    DuplicateTitle,
    /// The `robots.txt` of the new site disallows pages that the `robots.txt`
    /// of the old site allows (f0023).
    RobotsDisallow,
    /// A URL of the old sitemap maps to a URL that the new sitemap does not
    /// list (f0023).
    SitemapMissing,
    /// A URL of the new sitemap gives no 2xx status in the crawl (f0023).
    SitemapBroken,
    /// The new site has no sitemap, and the old site has one (f0023).
    NoSitemap,
}

impl Check {
    /// The name of the check in the report.
    pub fn name(self) -> &'static str {
        match self {
            Check::CanonicalOtherHost => "canonical_other_host",
            Check::Noindex => "noindex",
            Check::DuplicateTitle => "duplicate_title",
            Check::RobotsDisallow => "robots_disallow",
            Check::SitemapMissing => "sitemap_missing",
            Check::SitemapBroken => "sitemap_broken",
            Check::NoSitemap => "no_sitemap",
        }
    }
}

/// A problem of the page at `url` of the new site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The check.
    pub check: Check,
    /// The URL of the page.
    pub url: Url,
    /// The detail: the canonical link, the meta robots value, or the title.
    pub detail: String,
}

/// The problems of `new`, the page at `url` of the new site. `old` is the
/// old page of the pair, or `None` for a new page.
///
/// - A canonical link to an other host than `url`, or to an other port of
///   the same host with the same scheme.
/// - A `noindex` when the old page has none. A new page with `noindex` is no
///   problem.
pub fn check_page(url: &Url, new: &Metadata, old: Option<&Metadata>) -> Vec<Problem> {
    let mut problems = Vec::new();
    // An other port of the same host is an other site, for example a
    // development server. An other scheme of the same host is not.
    if let Some(canonical) = &new.canonical
        && (canonical.host_str() != url.host_str()
            || canonical.port_or_known_default() != url.port_or_known_default()
                && canonical.scheme() == url.scheme())
    {
        problems.push(Problem {
            check: Check::CanonicalOtherHost,
            url: url.clone(),
            detail: canonical.to_string(),
        });
    }
    if new.noindex() && old.is_some_and(|old| !old.noindex()) {
        problems.push(Problem {
            check: Check::Noindex,
            url: url.clone(),
            detail: new.robots.clone().unwrap_or_default(),
        });
    }
    problems
}

/// The titles that more than one page of `pages` has, each with its pages,
/// sorted by the title. Search engines show the title, so two pages with the
/// same title compete for it.
pub fn duplicate_titles<'a>(
    pages: impl IntoIterator<Item = (&'a Url, &'a Metadata)>,
) -> Vec<(String, Vec<Url>)> {
    let mut titles: BTreeMap<&str, Vec<Url>> = BTreeMap::new();
    for (url, metadata) in pages {
        if let Some(title) = &metadata.title {
            titles.entry(title.as_str()).or_default().push(url.clone());
        }
    }
    titles
        .into_iter()
        .filter(|(_, urls)| urls.len() > 1)
        .map(|(title, mut urls)| {
            urls.sort();
            (title.to_owned(), urls)
        })
        .collect()
}
