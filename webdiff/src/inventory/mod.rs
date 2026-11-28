//! The page inventory comparison of two sites.
//!
//! The central question of a migration is: "Does each page of the old site
//! exist on the new site?" This module answers it for the crawls of the two
//! sites:
//!
//! 1. [`Inventory`] holds the crawl of one site: the origin where the crawl
//!    landed, and the [`CrawledPage`]s on that origin.
//! 2. [`Normalizer`] gives each URL a comparison key, so two URLs of the
//!    same page compare as equal.
//! 3. [`UrlMapper`] gives the expected URL on the new site for each URL of
//!    the old site. It replaces the origin and applies the [`MapRule`]s.
//! 4. [`compare`] puts each page into one class: matched, missing, or new.
//!
//! The module does no network I/O. The caller crawls the two sites and gives
//! each result as a list of [`CrawledPage`] values.
//!
//! # Example
//!
//! ```
//! use webdiff::inventory::{CrawledPage, Inventory, Normalizer, compare};
//! use webdiff::url::Url;
//!
//! let url = |text: &str| Url::parse(text).unwrap();
//! let page = |text: &str| CrawledPage::new(url(text), 200);
//! let old = Inventory::new(
//!     &url("http://old.example/"),
//!     vec![
//!         page("http://old.example/"),
//!         page("http://old.example/de/produkte/"),
//!         page("http://old.example/team.html"),
//!     ],
//! );
//! let new = Inventory::new(
//!     &url("http://new.example/"),
//!     vec![
//!         page("http://new.example/"),
//!         page("http://new.example/de/products/"),
//!         page("http://new.example/blog/"),
//!     ],
//! );
//! let rules = ["/de/produkte/=/de/products/".parse().unwrap()];
//!
//! let result = compare(&old, &new, &rules, &Normalizer::new());
//! assert_eq!(result.matched.len(), 2);
//! assert_eq!(result.missing[0].old.url.path(), "/team.html");
//! assert_eq!(result.new[0].url.path(), "/blog/");
//! ```

mod mapping;
mod normalize;
mod pages;

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use url::Url;

pub use self::mapping::{MapRule, RuleError, UrlMapper};
pub use self::normalize::{Normalizer, TrailingSlash};
pub use self::pages::{CrawledPage, Inventory};

/// A page of the old site that exists on the new site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    /// The page of the old site.
    pub old: CrawledPage,
    /// The crawled page of the new site. Its [`url`](CrawledPage::url) can
    /// redirect to a different [`location`](CrawledPage::location).
    pub new: CrawledPage,
    /// The URL on the new site that matched the expected URL: the location
    /// of [`new`](Self::new) when the page is at the expected URL, else the
    /// requested URL of `new`, which redirects.
    pub found: Url,
    /// The final URL when [`found`](Self::found) redirects to an other
    /// location, or `None` when the page is at the expected URL.
    pub redirect: Option<Url>,
}

/// A page of the old site that does not exist on the new site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The page of the old site.
    pub old: CrawledPage,
    /// The expected URL of the page on the new site.
    pub expected: Url,
    /// The status of the expected URL on the new site. It is `None` when the
    /// crawl of the new site did not find the URL.
    pub status: Option<u16>,
}

/// The result of [`compare`].
///
/// Each list is sorted by URL, so two runs on the same sites give the same
/// order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    /// The number of pages of the old site.
    pub old_pages: usize,
    /// The number of pages of the new site.
    pub new_pages: usize,
    /// The pages of the old site that exist on the new site.
    pub matched: Vec<Matched>,
    /// The pages of the old site that do not exist on the new site.
    pub missing: Vec<Missing>,
    /// The pages of the new site that no page of the old site maps to.
    pub new: Vec<CrawledPage>,
}

/// Compares the page inventory of an old site with the inventory of a new
/// site.
///
/// The pages of a site are the responses with a 2xx status, one for each
/// [`location`](CrawledPage::location). A response with an other status is
/// not a page: a 404 of a broken link is no page of the old site, and it is
/// no new page of the new site. The pages on other hosts
/// ([`Inventory::other_hosts`]) are not part of the comparison.
///
/// For each page of the old site, [`compare`] gives the expected URL on the
/// new site. A [`UrlMapper`] to the [origin](Inventory::origin) of `new`
/// with `rules` gives it. Then [`compare`] looks for the expected URL in the
/// requested URLs and in the locations of `new`. So a new site that
/// redirects the expected URL to a page counts as a match. The page is:
///
/// - [matched](Comparison::matched) when the expected URL has a 2xx status
///   on the new site.
/// - [missing](Comparison::missing) when the crawl did not find the expected
///   URL, or when it has an other status.
///
/// The pages of the new site that no expected URL reached are
/// [new](Comparison::new).
///
/// All URLs compare with the keys of `normalizer`. The result does not
/// depend on the order of the pages.
pub fn compare(
    old: &Inventory,
    new: &Inventory,
    rules: &[MapRule],
    normalizer: &Normalizer,
) -> Comparison {
    let mapper = UrlMapper::new(new.origin()).with_rules(rules.iter().cloned());
    let new_pages = new.pages();
    let index = index_by_key(new_pages, normalizer);

    let mut result = Comparison::default();
    let mut reached: HashSet<String> = HashSet::new();
    // In URL order, so the same page of two URLs (`/a` and `/a/`) always
    // shows with the same URL.
    let mut old_pages: Vec<&CrawledPage> = old
        .pages()
        .iter()
        .filter(|page| page.is_success())
        .collect();
    old_pages.sort_by(|a, b| by_url(a, b));
    let mut seen: HashSet<String> = HashSet::new();
    for page in old_pages {
        if !seen.insert(normalizer.key(page.location())) {
            continue;
        }
        let expected = mapper.map(&normalizer.normalize(page.location()));
        let expected_key = normalizer.key(&expected);
        let found = index.get(&expected_key).map(|&i| &new_pages[i]);
        reached.insert(expected_key.clone());
        match found {
            Some(found) => {
                reached.insert(normalizer.key(&found.url));
                reached.insert(normalizer.key(found.location()));
                if found.is_success() {
                    let direct = normalizer.key(found.location()) == expected_key;
                    result.matched.push(Matched {
                        old: page.clone(),
                        new: found.clone(),
                        found: if direct {
                            found.location().clone()
                        } else {
                            found.url.clone()
                        },
                        redirect: (!direct).then(|| found.location().clone()),
                    });
                } else {
                    result.missing.push(Missing {
                        old: page.clone(),
                        expected,
                        status: Some(found.status),
                    });
                }
            }
            None => result.missing.push(Missing {
                old: page.clone(),
                expected,
                status: None,
            }),
        }
    }
    result.old_pages = seen.len();

    let mut seen: HashMap<String, &CrawledPage> = HashMap::new();
    for page in new_pages.iter().filter(|page| page.is_success()) {
        let key = normalizer.key(page.location());
        let slot = seen.entry(key).or_insert(page);
        if by_url(page, slot) == Ordering::Less {
            *slot = page;
        }
    }
    result.new_pages = seen.len();
    result.new = seen
        .into_iter()
        .filter(|(key, _)| !reached.contains(key))
        .map(|(_, page)| page.clone())
        .collect();

    result
        .matched
        .sort_by(|a, b| a.old.location().cmp(b.old.location()));
    result
        .missing
        .sort_by(|a, b| a.old.location().cmp(b.old.location()));
    result.new.sort_by(by_url);
    result
}

/// Orders pages by location, then by requested URL.
fn by_url(a: &CrawledPage, b: &CrawledPage) -> Ordering {
    a.location()
        .cmp(b.location())
        .then_with(|| a.url.cmp(&b.url))
}

/// Indexes `pages` by the keys of their requested URLs and of their
/// locations.
///
/// When two pages have the same key, the better page wins, so the result
/// does not depend on the crawl order:
///
/// 1. A 2xx page that the crawl requested at the key, with no redirect.
/// 2. A 2xx page at the key that the crawl reached with a redirect from an
///    other URL.
/// 3. A 2xx page that redirects from the key to an other location.
/// 4. A page with an other status.
///
/// Between two pages of the same rank, the page with the lower URL wins.
fn index_by_key(pages: &[CrawledPage], normalizer: &Normalizer) -> HashMap<String, usize> {
    let rank = |page: &CrawledPage, key: &str| {
        let at_key = normalizer.key(page.location()) == key;
        let requested = normalizer.key(&page.url) == key;
        match (page.is_success(), at_key, requested) {
            (true, true, true) => 0,
            (true, true, false) => 1,
            (true, false, _) => 2,
            (false, _, _) => 3,
        }
    };
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, page) in pages.iter().enumerate() {
        for url in [&page.url, page.location()] {
            let key = normalizer.key(url);
            let better = match index.get(&key) {
                None => true,
                Some(&j) => (rank(page, &key), &page.url) < (rank(&pages[j], &key), &pages[j].url),
            };
            if better {
                index.insert(key, i);
            }
        }
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn page(text: &str, status: u16) -> CrawledPage {
        CrawledPage::new(url(text), status)
    }

    fn rule(text: &str) -> MapRule {
        text.parse().unwrap()
    }

    /// Compares the crawls of `http://old.example/` and `http://new.example/`.
    fn run(
        old: &[CrawledPage],
        new: &[CrawledPage],
        rules: &[MapRule],
        normalizer: &Normalizer,
    ) -> Comparison {
        compare(
            &Inventory::new(&url("http://old.example/"), old.to_vec()),
            &Inventory::new(&url("http://new.example/"), new.to_vec()),
            rules,
            normalizer,
        )
    }

    fn paths(pages: &[CrawledPage]) -> Vec<&str> {
        pages.iter().map(|page| page.location().path()).collect()
    }

    #[test]
    fn each_page_goes_into_one_class() {
        let old = [
            page("http://old.example/", 200),
            page("http://old.example/team.html", 200),
            page("http://old.example/gone.html", 200),
        ];
        let new = [
            page("http://new.example/", 200),
            page("http://new.example/gone.html", 410),
            page("http://new.example/blog/", 200),
        ];

        let result = run(&old, &new, &[], &Normalizer::new());

        assert_eq!(result.old_pages, 3);
        assert_eq!(result.new_pages, 2);
        assert_eq!(result.matched.len(), 1);
        assert_eq!(result.matched[0].new.url.as_str(), "http://new.example/");
        let missing: Vec<_> = result
            .missing
            .iter()
            .map(|m| (m.old.url.path(), m.expected.as_str(), m.status))
            .collect();
        assert_eq!(
            missing,
            [
                ("/gone.html", "http://new.example/gone.html", Some(410)),
                ("/team.html", "http://new.example/team.html", None),
            ]
        );
        assert_eq!(paths(&result.new), ["/blog/"]);
    }

    #[test]
    fn a_response_without_a_2xx_status_is_not_a_page() {
        let old = [
            page("http://old.example/", 200),
            page("http://old.example/broken.html", 404),
        ];
        let new = [
            page("http://new.example/", 200),
            page("http://new.example/news/2023.html", 404),
        ];

        let result = run(&old, &new, &[], &Normalizer::new());

        assert_eq!((result.old_pages, result.new_pages), (1, 1));
        assert!(result.missing.is_empty());
        assert!(result.new.is_empty());
    }

    #[test]
    fn a_mapping_rule_matches_a_moved_page() {
        let old = [page("http://old.example/de/produkte/", 200)];
        let new = [page("http://new.example/de/products/", 200)];

        let unmapped = run(&old, &new, &[], &Normalizer::new());
        assert_eq!(unmapped.missing.len(), 1);
        assert_eq!(paths(&unmapped.new), ["/de/products/"]);

        let rules = [rule("/de/produkte/=/de/products/")];
        let result = run(&old, &new, &rules, &Normalizer::new());
        assert_eq!(result.matched.len(), 1);
        assert!(result.missing.is_empty());
        assert!(result.new.is_empty());
    }

    #[test]
    fn a_redirect_on_the_new_site_to_a_page_is_a_match() {
        let old = [page("http://old.example/de/produkte/", 200)];
        let new = [
            page("http://new.example/de/produkte/", 200)
                .with_redirect(url("http://new.example/de/products/")),
            page("http://new.example/de/products/", 200),
        ];

        let result = run(&old, &new, &[], &Normalizer::new());

        assert_eq!(result.matched.len(), 1);
        assert_eq!(
            result.matched[0].new.location().as_str(),
            "http://new.example/de/products/"
        );
        // The page that the redirect reached is not new.
        assert!(result.new.is_empty());
        assert_eq!(result.new_pages, 1);
    }

    #[test]
    fn the_location_of_an_old_page_is_mapped() {
        let old = [
            page("http://old.example/start", 200).with_redirect(url("http://old.example/")),
            page("http://old.example/", 200),
        ];
        let new = [page("http://new.example/", 200)];

        let result = run(&old, &new, &[], &Normalizer::new());

        // Two requests reached one page.
        assert_eq!(result.old_pages, 1);
        assert_eq!(result.matched.len(), 1);
    }

    #[test]
    fn the_mapping_uses_the_origin_where_the_new_crawl_landed() {
        let old = [
            page("http://old.example/", 200),
            page("http://old.example/about.html", 200),
        ];
        let new = Inventory::new(
            &url("http://new.example/"),
            vec![
                page("http://new.example/", 200).with_redirect(url("https://www.new.example/")),
                page("https://www.new.example/about.html", 200),
            ],
        );

        let result = compare(
            &Inventory::new(&url("http://old.example/"), old.to_vec()),
            &new,
            &[],
            &Normalizer::new(),
        );

        assert_eq!(result.matched.len(), 2);
        assert!(result.missing.is_empty());
        assert!(result.new.is_empty());
    }

    #[test]
    fn pages_on_other_hosts_are_not_compared() {
        let old = [
            page("http://old.example/", 200),
            page("http://old.example/go/partner", 200)
                .with_redirect(url("https://partner.example/landing")),
        ];
        let new = [
            page("http://new.example/", 200),
            page("http://new.example/shop", 200).with_redirect(url("https://shop.example/")),
        ];

        let result = run(&old, &new, &[], &Normalizer::new());

        assert_eq!((result.old_pages, result.new_pages), (1, 1));
        assert_eq!(result.matched.len(), 1);
        assert!(result.missing.is_empty());
        assert!(result.new.is_empty());
    }

    #[test]
    fn the_result_does_not_depend_on_the_crawl_order() {
        // `/x/` redirects to `/y`, and `/x` is a page. With the default
        // trailing-slash rule, `/x/` and `/x` have the same key.
        let old = [page("http://old.example/x", 200)];
        let redirect =
            page("http://new.example/x/", 200).with_redirect(url("http://new.example/y"));
        let direct = page("http://new.example/x", 200);

        let one = run(
            &old,
            &[redirect.clone(), direct.clone()],
            &[],
            &Normalizer::new(),
        );
        let other = run(&old, &[direct, redirect], &[], &Normalizer::new());

        assert_eq!(one, other);
        assert_eq!(one.matched[0].new.url.as_str(), "http://new.example/x");
        assert_eq!(paths(&one.new), ["/y"]);
    }

    #[test]
    fn a_direct_page_wins_over_an_alias_that_redirects_to_it() {
        // `/a-old` redirects to `/about.html`, and sorts before it.
        let old = [page("http://old.example/about.html", 200)];
        let alias = page("http://new.example/a-old", 200)
            .with_redirect(url("http://new.example/about.html"));
        let direct = page("http://new.example/about.html", 200);

        for new in [
            [alias.clone(), direct.clone()],
            [direct.clone(), alias.clone()],
        ] {
            let result = run(&old, &new, &[], &Normalizer::new());
            assert_eq!(result.matched.len(), 1);
            let matched = &result.matched[0];
            assert_eq!(matched.found.as_str(), "http://new.example/about.html");
            assert_eq!(matched.redirect, None);
            // The index picks the direct page, not the alias.
            assert_eq!(matched.new.url.as_str(), "http://new.example/about.html");
        }
    }

    #[test]
    fn a_match_through_a_redirect_names_the_redirect() {
        let old = [page("http://old.example/de/produkte/", 200)];
        let new = [page("http://new.example/de/produkte/", 200)
            .with_redirect(url("http://new.example/de/products/"))];

        let result = run(&old, &new, &[], &Normalizer::new());

        let matched = &result.matched[0];
        assert_eq!(matched.found.as_str(), "http://new.example/de/produkte/");
        assert_eq!(
            matched.redirect.as_ref().map(Url::as_str),
            Some("http://new.example/de/products/")
        );
    }

    #[test]
    fn urls_compare_by_their_normalized_keys() {
        let old = [
            page("http://old.example/blog/?b=2&a=1", 200),
            page("http://old.example/blog?a=1&b=2#top", 200),
        ];
        let new = [page("http://new.example/blog?a=1&b=2", 200)];

        let result = run(&old, &new, &[], &Normalizer::new());
        assert_eq!(result.old_pages, 1);
        assert_eq!(result.matched.len(), 1);

        let strict = Normalizer::new().with_trailing_slash(TrailingSlash::Keep);
        let result = run(&old, &new, &[], &strict);
        assert_eq!(result.old_pages, 2);
        assert_eq!(result.matched.len(), 1);
        assert_eq!(result.missing.len(), 1);
    }

    #[test]
    fn a_success_wins_over_an_error_with_the_same_key() {
        let old = [page("http://old.example/a", 200)];
        let new = [
            page("http://new.example/a", 503),
            page("http://new.example/a/", 200),
        ];

        let result = run(&old, &new, &[], &Normalizer::new());
        assert_eq!(result.matched.len(), 1);
        assert_eq!(result.matched[0].new.status, 200);
    }

    #[test]
    fn the_lists_are_sorted_by_url() {
        let old = [
            page("http://old.example/c", 200),
            page("http://old.example/a", 200),
            page("http://old.example/b", 200),
        ];
        let new = [
            page("http://new.example/z", 200),
            page("http://new.example/y", 200),
        ];

        let result = run(&old, &new, &[], &Normalizer::new());
        let missing: Vec<_> = result.missing.iter().map(|m| m.old.url.path()).collect();
        assert_eq!(missing, ["/a", "/b", "/c"]);
        assert_eq!(paths(&result.new), ["/y", "/z"]);
    }
}
