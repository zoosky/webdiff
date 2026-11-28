//! The page inventory comparison of two sites.
//!
//! The central question of a migration is: "Does each page of the old site
//! exist on the new site?" This module answers it for the crawls of the two
//! sites:
//!
//! 1. [`Normalizer`] gives each URL a comparison key, so two URLs of the
//!    same page compare as equal.
//! 2. [`UrlMapper`] gives, for each URL of the old site, the URL where its
//!    page is expected on the new site. It replaces the host and applies the
//!    [`MapRule`]s.
//! 3. [`compare`] puts each page into one class: matched, missing, or new.
//!
//! The module does no network I/O. The caller crawls the two sites and gives
//! each result as a list of [`CrawledPage`] values.
//!
//! # Example
//!
//! ```
//! use webdiff::inventory::{CrawledPage, Normalizer, UrlMapper, compare};
//! use webdiff::url::Url;
//!
//! let page = |url: &str, status| CrawledPage::new(Url::parse(url).unwrap(), status);
//! let old = [
//!     page("http://old.example/", 200),
//!     page("http://old.example/de/produkte/", 200),
//!     page("http://old.example/team.html", 200),
//! ];
//! let new = [
//!     page("http://new.example/", 200),
//!     page("http://new.example/de/products/", 200),
//!     page("http://new.example/blog/", 200),
//! ];
//! let mapper = UrlMapper::new(&Url::parse("http://new.example/").unwrap())
//!     .with_rule("/de/produkte/=/de/products/".parse().unwrap());
//!
//! let result = compare(&old, &new, &mapper, &Normalizer::new());
//! assert_eq!(result.matched.len(), 2);
//! assert_eq!(result.missing[0].old.url.path(), "/team.html");
//! assert_eq!(result.new[0].url.path(), "/blog/");
//! ```

mod mapping;
mod normalize;

use std::collections::{HashMap, HashSet};

use url::Url;

pub use self::mapping::{MapRule, RuleError, UrlMapper};
pub use self::normalize::{Normalizer, TrailingSlash};

/// One URL that a crawl requested, and the response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrawledPage {
    /// The URL that the crawl requested.
    pub url: Url,
    /// The HTTP status code of the final response, after the redirects.
    pub status: u16,
    /// The final URL, when one or more redirects sent the request to a
    /// different URL.
    pub redirect: Option<Url>,
    /// The `Content-Type` header of the final response.
    pub content_type: Option<String>,
}

impl CrawledPage {
    /// A page with no redirect and no content type.
    pub fn new(url: Url, status: u16) -> Self {
        Self {
            url,
            status,
            redirect: None,
            content_type: None,
        }
    }

    /// Sets the final URL after the redirects.
    pub fn with_redirect(mut self, redirect: Url) -> Self {
        self.redirect = Some(redirect);
        self
    }

    /// Sets the content type.
    pub fn with_content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// The URL where the page is: the final URL after the redirects.
    pub fn location(&self) -> &Url {
        self.redirect.as_ref().unwrap_or(&self.url)
    }

    /// True when the final status is 2xx. Only these responses are pages of
    /// the inventory.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// A page of the old site that exists on the new site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    /// The page of the old site.
    pub old: CrawledPage,
    /// The page of the new site. Its [`url`](CrawledPage::url) can redirect
    /// to a different [`location`](CrawledPage::location).
    pub new: CrawledPage,
}

/// A page of the old site that does not exist on the new site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The page of the old site.
    pub old: CrawledPage,
    /// The URL where the page was expected on the new site.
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
/// no new page of the new site.
///
/// For each page of the old site, [`compare`] maps its location with
/// `mapper` and looks for the result on the new site. It looks at the
/// requested URLs and at the locations of `new`, so a new site that
/// redirects the expected URL to the page counts as a match. The page is:
///
/// - [matched](Comparison::matched) when the expected URL has a 2xx status
///   on the new site.
/// - [missing](Comparison::missing) when the crawl did not find the expected
///   URL, or when it has an other status.
///
/// The pages of the new site that no page of the old site reached are
/// [new](Comparison::new).
///
/// All URLs compare with the keys of `normalizer`.
pub fn compare(
    old: &[CrawledPage],
    new: &[CrawledPage],
    mapper: &UrlMapper,
    normalizer: &Normalizer,
) -> Comparison {
    let index = index_by_key(new, normalizer);

    let mut result = Comparison::default();
    let mut reached: HashSet<String> = HashSet::new();
    let mut seen: HashSet<String> = HashSet::new();
    for page in old.iter().filter(|page| page.is_success()) {
        if !seen.insert(normalizer.key(page.location())) {
            continue;
        }
        let expected = mapper.map(&normalizer.normalize(page.location()));
        match index.get(&normalizer.key(&expected)).map(|&i| &new[i]) {
            Some(found) => {
                reached.insert(normalizer.key(found.location()));
                if found.is_success() {
                    result.matched.push(Matched {
                        old: page.clone(),
                        new: found.clone(),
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

    let mut seen: HashSet<String> = HashSet::new();
    for page in new.iter().filter(|page| page.is_success()) {
        let key = normalizer.key(page.location());
        if seen.insert(key.clone()) && !reached.contains(&key) {
            result.new.push(page.clone());
        }
    }
    result.new_pages = seen.len();

    result
        .matched
        .sort_by(|a, b| a.old.location().cmp(b.old.location()));
    result
        .missing
        .sort_by(|a, b| a.old.location().cmp(b.old.location()));
    result.new.sort_by(|a, b| a.location().cmp(b.location()));
    result
}

/// Indexes `pages` by the keys of their requested URLs and of their
/// locations. When two pages have the same key, a 2xx page wins over a page
/// with an other status, and else the first page wins.
fn index_by_key(pages: &[CrawledPage], normalizer: &Normalizer) -> HashMap<String, usize> {
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, page) in pages.iter().enumerate() {
        for url in [&page.url, page.location()] {
            let slot = index.entry(normalizer.key(url)).or_insert(i);
            if !pages[*slot].is_success() && page.is_success() {
                *slot = i;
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

    fn mapper() -> UrlMapper {
        UrlMapper::new(&url("http://new.example/"))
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

        let result = compare(&old, &new, &mapper(), &Normalizer::new());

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

        let result = compare(&old, &new, &mapper(), &Normalizer::new());

        assert_eq!((result.old_pages, result.new_pages), (1, 1));
        assert!(result.missing.is_empty());
        assert!(result.new.is_empty());
    }

    #[test]
    fn a_mapping_rule_matches_a_moved_page() {
        let old = [page("http://old.example/de/produkte/", 200)];
        let new = [page("http://new.example/de/products/", 200)];

        let unmapped = compare(&old, &new, &mapper(), &Normalizer::new());
        assert_eq!(unmapped.missing.len(), 1);
        assert_eq!(paths(&unmapped.new), ["/de/products/"]);

        let mapped = mapper().with_rule("/de/produkte/=/de/products/".parse().unwrap());
        let result = compare(&old, &new, &mapped, &Normalizer::new());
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

        let result = compare(&old, &new, &mapper(), &Normalizer::new());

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

        let result = compare(&old, &new, &mapper(), &Normalizer::new());

        // Two requests reached one page.
        assert_eq!(result.old_pages, 1);
        assert_eq!(result.matched.len(), 1);
    }

    #[test]
    fn urls_compare_by_their_normalized_keys() {
        let old = [
            page("http://old.example/blog/?b=2&a=1", 200),
            page("http://old.example/blog?a=1&b=2#top", 200),
        ];
        let new = [page("http://new.example/blog?a=1&b=2", 200)];

        let result = compare(&old, &new, &mapper(), &Normalizer::new());
        assert_eq!(result.old_pages, 1);
        assert_eq!(result.matched.len(), 1);

        let strict = Normalizer::new().with_trailing_slash(TrailingSlash::Keep);
        let result = compare(&old, &new, &mapper(), &strict);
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

        let result = compare(&old, &new, &mapper(), &Normalizer::new());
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

        let result = compare(&old, &new, &mapper(), &Normalizer::new());
        let missing: Vec<_> = result.missing.iter().map(|m| m.old.url.path()).collect();
        assert_eq!(missing, ["/a", "/b", "/c"]);
        assert_eq!(paths(&result.new), ["/y", "/z"]);
    }
}
