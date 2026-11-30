//! The missing pages and the new pages that `robots.txt` explains (f0022).
//!
//! The crawl of each site respects its `robots.txt` by default. The two
//! sites of a migration often have different files, for example a staging
//! site that disallows a part of the site. Then a page that only one site
//! disallows is in only one crawl:
//!
//! - A page of the old site is missing when the crawl of the new site found
//!   its expected URL, but `robots.txt` of the new site disallowed it.
//! - A page of the new site is new when the crawl of the old site found the
//!   URL that maps to it, but `robots.txt` of the old site disallowed it.
//!
//! Such a page still counts for its class: the crawl did not request it, so
//! the check cannot say that the page exists. [`Disallowed`] marks it, so the
//! report can say why. A crawl that ignores `robots.txt` marks no page.

use std::collections::{HashMap, HashSet};

use url::Url;

use super::Crawled;
use crate::inventory::{Comparison, CrawledPage, MapRule, Missing, Normalizer, UrlMapper};

/// The missing pages and the new pages of a comparison that `robots.txt`
/// explains ([`Report::robots_disallowed`](super::Report::robots_disallowed)).
///
/// # Example
///
/// ```no_run
/// # fn show(report: &webdiff::site::Report) {
/// let disallowed = report.robots_disallowed();
/// for missing in &report.comparison().missing {
///     if disallowed.missing(missing) {
///         println!("{}: robots.txt of the new site disallows it", missing.expected);
///     }
/// }
/// # }
/// ```
#[derive(Clone, Debug, Default)]
pub struct Disallowed {
    /// The expected URLs of the missing pages that `robots.txt` of the new
    /// site disallowed.
    missing: HashSet<Url>,
    /// For each new page, by its location: the URL on the old site that maps
    /// to it, which `robots.txt` of the old site disallowed.
    new: HashMap<Url, Url>,
}

impl Disallowed {
    /// The marks of `comparison`, from the disallowed URLs of the crawls of
    /// `old` and `new`. The URLs of the old site map to the new site with
    /// `rules`, and all URLs compare with the keys of `normalizer`, as in the
    /// inventory comparison.
    pub(super) fn new(
        old: &Crawled,
        new: &Crawled,
        comparison: &Comparison,
        rules: &[MapRule],
        normalizer: &Normalizer,
    ) -> Self {
        let new_keys: HashSet<String> = new
            .robots_disallowed
            .iter()
            .map(|url| normalizer.key(url))
            .collect();
        // A missing page with a status: the crawl requested its expected URL.
        let missing = comparison
            .missing
            .iter()
            .filter(|missing| {
                missing.status.is_none() && new_keys.contains(&normalizer.key(&missing.expected))
            })
            .map(|missing| missing.expected.clone())
            .collect();

        let mapper = UrlMapper::new(new.inventory.origin()).with_rules(rules.iter().cloned());
        let old_origin = old.inventory.origin().origin();
        let mut expected: HashMap<String, &Url> = HashMap::new();
        // The URLs are sorted, so the first old URL of a new page wins.
        for url in old
            .robots_disallowed
            .iter()
            .filter(|url| url.origin() == old_origin)
        {
            let key = normalizer.key(&mapper.map(&normalizer.normalize(url)));
            expected.entry(key).or_insert(url);
        }
        let new = comparison
            .new
            .iter()
            .filter_map(|page| {
                [page.location(), &page.url]
                    .into_iter()
                    .find_map(|url| expected.get(&normalizer.key(url)))
                    .map(|old| (page.location().clone(), (*old).clone()))
            })
            .collect();
        Self { missing, new }
    }

    /// True when `robots.txt` of the new site disallowed the expected URL of
    /// `missing`: the crawl of the new site found the URL, and did not
    /// request it.
    pub fn missing(&self, missing: &Missing) -> bool {
        self.missing.contains(&missing.expected)
    }

    /// The URL on the old site that maps to the new page `page`, when
    /// `robots.txt` of the old site disallowed it: the crawl of the old site
    /// found the URL, and did not request it. `None` for an other page.
    pub fn new_page(&self, page: &CrawledPage) -> Option<&Url> {
        self.new.get(page.location())
    }

    /// The number of missing pages that `robots.txt` of the new site
    /// explains.
    pub fn missing_count(&self) -> usize {
        self.missing.len()
    }

    /// The number of new pages that `robots.txt` of the old site explains.
    pub fn new_count(&self) -> usize {
        self.new.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{Inventory, compare};

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn page(text: &str) -> CrawledPage {
        CrawledPage::new(url(text), 200)
    }

    fn crawled(start: &str, pages: &[&str], disallowed: &[&str]) -> Crawled {
        Crawled {
            start: url(start),
            inventory: Inventory::new(&url(start), pages.iter().map(|p| page(p)).collect()),
            limit: None,
            limit_reached: None,
            robots_disallowed: disallowed.iter().map(|u| url(u)).collect(),
            metadata: HashMap::new(),
        }
    }

    #[test]
    fn a_disallowed_url_marks_its_missing_page_and_its_new_page() {
        let old = crawled(
            "https://old.example/",
            &["https://old.example/", "https://old.example/a/"],
            &["https://old.example/b/", "https://old.example/c/"],
        );
        let new = crawled(
            "https://new.example/",
            &["https://new.example/", "https://new.example/b2/"],
            &["https://new.example/a"],
        );
        let rules: Vec<MapRule> = vec!["/b/=/b2/".parse().unwrap()];
        let normalizer = Normalizer::new();
        let comparison = compare(&old.inventory, &new.inventory, &rules, &normalizer);

        let disallowed = Disallowed::new(&old, &new, &comparison, &rules, &normalizer);

        // /a/ is missing, and /a of the new site is disallowed: the trailing
        // slash does not count.
        assert_eq!(comparison.missing.len(), 1);
        assert!(disallowed.missing(&comparison.missing[0]));
        // /b2/ is new, and its old URL /b/ is disallowed with the rule.
        assert_eq!(comparison.new.len(), 1);
        assert_eq!(
            disallowed.new_page(&comparison.new[0]),
            Some(&url("https://old.example/b/"))
        );
        assert_eq!((disallowed.missing_count(), disallowed.new_count()), (1, 1));
    }

    #[test]
    fn a_missing_page_with_a_status_has_no_mark() {
        let old = crawled(
            "https://old.example/",
            &["https://old.example/", "https://old.example/a.html"],
            &[],
        );
        let mut new = crawled("https://new.example/", &["https://new.example/"], &[]);
        new.inventory = Inventory::new(
            &url("https://new.example/"),
            vec![
                page("https://new.example/"),
                CrawledPage::new(url("https://new.example/a.html"), 404),
            ],
        );
        new.robots_disallowed = vec![url("https://new.example/a.html")];
        let normalizer = Normalizer::new();
        let comparison = compare(&old.inventory, &new.inventory, &[], &normalizer);

        let disallowed = Disallowed::new(&old, &new, &comparison, &[], &normalizer);

        assert_eq!(comparison.missing[0].status, Some(404));
        assert!(!disallowed.missing(&comparison.missing[0]));
        assert_eq!(disallowed.missing_count(), 0);
    }
}
