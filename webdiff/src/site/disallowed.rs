//! The missing pages and the new pages that `robots.txt` explains (f0022).
//!
//! The crawl of each site respects its `robots.txt` by default. The two
//! sites of a migration often have different files, for example a staging
//! site that disallows a part of the site. Then a page that only one site
//! disallows is in only one crawl:
//!
//! - A page of the old site is missing when `robots.txt` of the new site
//!   disallows its expected URL.
//! - A page of the new site is new when `robots.txt` of the old site
//!   disallows a URL of the old site that maps to it.
//!
//! Two sources give the disallowed URLs: the links that the crawl found and
//! did not follow ([`Crawled::robots_disallowed`]), and the rules of
//! `robots.txt`, also for a URL that the crawl found no link to. For a new
//! page, the rules apply to the same path on the old site, and to the old
//! path of each prefix rule that maps to the new path.
//!
//! Such a page still counts for its class: the crawl did not request it, so
//! the check cannot say that the page exists. [`Disallowed`] marks it, so the
//! report can say why. A crawl that ignores `robots.txt` marks no page.

use std::collections::{HashMap, HashSet};

use url::Url;

use super::files::path;
use super::{Crawled, Site};
use crate::inventory::{Comparison, CrawledPage, MapRule, Missing, Normalizer, UrlMapper};
use crate::seo::robots::Robots;

/// One site for [`Disallowed::new`]: its crawl, and the rules of its
/// `robots.txt` with the user agent of the crawl. The rules are `None` when
/// the crawl ignores `robots.txt`, or when the file cannot be read.
pub(super) struct Side<'a> {
    /// The crawled site.
    pub crawled: &'a Crawled,
    /// The rules of `robots.txt`, and the `User-Agent` of the crawl.
    pub robots: Option<(&'a Robots, &'a str)>,
}

impl<'a> Side<'a> {
    /// The side of `site` with its crawl and the rules of its `robots.txt`.
    /// The rules count only for a crawl that respects them.
    pub fn of(site: &'a Site, crawled: &'a Crawled, robots: Option<&'a Robots>) -> Self {
        Self {
            crawled,
            robots: robots
                .filter(|_| site.options.respect_robots)
                .map(|robots| (robots, site.options.user_agent.as_str())),
        }
    }

    /// True when the rules of `robots.txt` of the site disallow `url`.
    pub(super) fn disallows(&self, url: &Url) -> bool {
        self.robots
            .is_some_and(|(robots, user_agent)| !robots.allows(user_agent, &path(url)))
    }
}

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
    /// site disallows.
    missing: HashSet<Url>,
    /// The number of missing pages with a mark. Two old pages can have the
    /// same expected URL.
    missing_count: usize,
    /// For each new page, by its location: the URL on the old site that maps
    /// to it, which `robots.txt` of the old site disallows.
    new: HashMap<Url, Url>,
}

impl Disallowed {
    /// The marks of `comparison`. The URLs of the old site map to the new
    /// site with `rules`, and all URLs compare with the keys of
    /// `normalizer`, as in the inventory comparison.
    pub(super) fn new(
        old: &Side<'_>,
        new: &Side<'_>,
        comparison: &Comparison,
        rules: &[MapRule],
        normalizer: &Normalizer,
    ) -> Self {
        let new_keys: HashSet<String> = new
            .crawled
            .robots_disallowed
            .iter()
            .map(|url| normalizer.key(url))
            .collect();
        // A missing page with a status: the crawl requested its expected URL.
        let marked: Vec<&Missing> = comparison
            .missing
            .iter()
            .filter(|missing| {
                missing.status.is_none()
                    && (new_keys.contains(&normalizer.key(&missing.expected))
                        || new.disallows(&missing.expected))
            })
            .collect();
        let missing_count = marked.len();
        let missing = marked
            .into_iter()
            .map(|missing| missing.expected.clone())
            .collect();

        let mapper =
            UrlMapper::new(new.crawled.inventory.origin()).with_rules(rules.iter().cloned());
        let old_origin = old.crawled.inventory.origin();
        // The key on the new site of each disallowed link of the old crawl.
        // The URLs are sorted, so the first old URL of a new page wins.
        let mut expected: HashMap<String, &Url> = HashMap::new();
        for url in old
            .crawled
            .robots_disallowed
            .iter()
            .filter(|url| url.origin() == old_origin.origin())
        {
            let key = normalizer.key(&mapper.map(&normalizer.normalize(url)));
            expected.entry(key).or_insert(url);
        }
        // The requested URLs of each location of the new site: the inventory
        // comparison keeps one page for each location.
        let mut requested: HashMap<String, Vec<&Url>> = HashMap::new();
        for page in new
            .crawled
            .inventory
            .pages()
            .iter()
            .filter(|page| page.is_success())
        {
            requested
                .entry(normalizer.key(page.location()))
                .or_default()
                .push(&page.url);
        }
        let new_pages = comparison
            .new
            .iter()
            .filter_map(|page| {
                let location = page.location();
                let mut urls = vec![location];
                urls.extend(
                    requested
                        .get(&normalizer.key(location))
                        .into_iter()
                        .flatten()
                        .copied(),
                );
                let keys: HashSet<String> = urls.iter().map(|url| normalizer.key(url)).collect();
                let old_url = urls
                    .iter()
                    .find_map(|url| expected.get(&normalizer.key(url)).map(|old| (*old).clone()))
                    .or_else(|| {
                        urls.iter().find_map(|url| {
                            old_urls(url, old_origin, rules)
                                .into_iter()
                                .find(|candidate| {
                                    keys.contains(
                                        &normalizer
                                            .key(&mapper.map(&normalizer.normalize(candidate))),
                                    ) && old.disallows(candidate)
                                })
                        })
                    })?;
                Some((location.clone(), old_url))
            })
            .collect();
        Self {
            missing,
            missing_count,
            new: new_pages,
        }
    }

    /// True when `robots.txt` of the new site disallows the expected URL of
    /// `missing`, and the crawl of the new site did not request it.
    pub fn missing(&self, missing: &Missing) -> bool {
        missing.status.is_none() && self.missing.contains(&missing.expected)
    }

    /// The URL on the old site that maps to the new page `page`, when
    /// `robots.txt` of the old site disallows it. `None` for an other page.
    pub fn new_page(&self, page: &CrawledPage) -> Option<&Url> {
        self.new.get(page.location())
    }

    /// The number of missing pages that `robots.txt` of the new site
    /// explains.
    pub fn missing_count(&self) -> usize {
        self.missing_count
    }

    /// The number of new pages that `robots.txt` of the old site explains.
    pub fn new_count(&self) -> usize {
        self.new.len()
    }
}

/// The URLs on the old site at `origin` that can map to `url` of the new
/// site: the same path, and the old path of each prefix rule. Each one is a
/// candidate only, and keeps the query of `url`.
fn old_urls(url: &Url, origin: &Url, rules: &[MapRule]) -> Vec<Url> {
    std::iter::once(url.path().to_owned())
        .chain(rules.iter().filter_map(|rule| rule.reverse(url.path())))
        .map(|path| {
            let mut old = origin.clone();
            // These calls fail only for a URL that cannot have credentials.
            let _ = old.set_username("");
            let _ = old.set_password(None);
            old.set_path(&path);
            old.set_query(url.query());
            old.set_fragment(None);
            old
        })
        .collect()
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

    fn crawled(start: &str, pages: Vec<CrawledPage>, disallowed: &[&str]) -> Crawled {
        Crawled {
            start: url(start),
            inventory: Inventory::new(&url(start), pages),
            limit: None,
            limit_reached: None,
            robots_disallowed: disallowed.iter().map(|u| url(u)).collect(),
            metadata: HashMap::new(),
        }
    }

    fn pages(urls: &[&str]) -> Vec<CrawledPage> {
        urls.iter().map(|u| page(u)).collect()
    }

    /// The marks of `old` and `new`, with the rules of their `robots.txt`
    /// files, and the comparison.
    fn marks(
        old: &Crawled,
        old_robots: Option<&Robots>,
        new: &Crawled,
        new_robots: Option<&Robots>,
        rules: &[MapRule],
    ) -> (Comparison, Disallowed) {
        let normalizer = Normalizer::new();
        let comparison = compare(&old.inventory, &new.inventory, rules, &normalizer);
        fn side<'a>(crawled: &'a Crawled, robots: Option<&'a Robots>) -> Side<'a> {
            Side {
                crawled,
                robots: robots.map(|robots| (robots, "webdiff")),
            }
        }
        let disallowed = Disallowed::new(
            &side(old, old_robots),
            &side(new, new_robots),
            &comparison,
            rules,
            &normalizer,
        );
        (comparison, disallowed)
    }

    #[test]
    fn a_disallowed_link_marks_its_missing_page_and_its_new_page() {
        let old = crawled(
            "https://old.example/",
            pages(&["https://old.example/", "https://old.example/a/"]),
            &["https://old.example/b/", "https://old.example/c/"],
        );
        let new = crawled(
            "https://new.example/",
            pages(&["https://new.example/", "https://new.example/b2/"]),
            &["https://new.example/a"],
        );
        let rules: Vec<MapRule> = vec!["/b/=/b2/".parse().unwrap()];

        let (comparison, disallowed) = marks(&old, None, &new, None, &rules);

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
    fn the_rules_of_robots_txt_mark_the_pages_that_the_crawl_found_no_link_to() {
        // The new site disallows /de/, so the crawl found only the link to
        // /de/, and no link to the pages below it.
        let old = crawled(
            "https://old.example/",
            pages(&[
                "https://old.example/",
                "https://old.example/de/",
                "https://old.example/de/a.html",
                "https://old.example/x.html",
            ]),
            &[],
        );
        // The old site disallows /shop/ and /de/produkte/. The new site has
        // /shop/a.html, and /de/products/b.html with a prefix rule.
        let new = crawled(
            "https://new.example/",
            pages(&[
                "https://new.example/",
                "https://new.example/shop/a.html",
                "https://new.example/de/products/b.html",
                "https://new.example/other.html",
            ]),
            &["https://new.example/de/"],
        );
        let old_robots =
            Robots::parse("User-agent: *\nDisallow: /shop/\nDisallow: /de/produkte/\n");
        let new_robots = Robots::parse("User-agent: *\nDisallow: /de/\n");
        let rules: Vec<MapRule> = vec!["/de/produkte/=/de/products/".parse().unwrap()];

        let (comparison, disallowed) =
            marks(&old, Some(&old_robots), &new, Some(&new_robots), &rules);

        let marked: Vec<&str> = comparison
            .missing
            .iter()
            .filter(|missing| disallowed.missing(missing))
            .map(|missing| missing.expected.path())
            .collect();
        assert_eq!(marked, ["/de/", "/de/a.html"]);
        // /x.html is missing for an other reason.
        assert_eq!(comparison.missing.len(), 3);
        let new_marks: Vec<(&str, Option<&str>)> = comparison
            .new
            .iter()
            .map(|page| {
                (
                    page.location().path(),
                    disallowed.new_page(page).map(Url::path),
                )
            })
            .collect();
        assert_eq!(
            new_marks,
            [
                ("/de/products/b.html", Some("/de/produkte/b.html")),
                ("/other.html", None),
                ("/shop/a.html", Some("/shop/a.html")),
            ]
        );
    }

    #[test]
    fn a_crawl_that_ignores_robots_txt_has_no_rules_and_no_mark() {
        let old = crawled(
            "https://old.example/",
            pages(&["https://old.example/", "https://old.example/de/a.html"]),
            &[],
        );
        let new = crawled(
            "https://new.example/",
            pages(&["https://new.example/"]),
            &[],
        );

        let (comparison, disallowed) = marks(&old, None, &new, None, &[]);

        assert_eq!(comparison.missing.len(), 1);
        assert!(!disallowed.missing(&comparison.missing[0]));
    }

    #[test]
    fn the_count_has_each_missing_page_with_a_mark() {
        // Two old pages map to the same expected URL.
        let old = crawled(
            "https://old.example/",
            pages(&[
                "https://old.example/",
                "https://old.example/old-a/",
                "https://old.example/old-b/",
            ]),
            &[],
        );
        let new = crawled(
            "https://new.example/",
            pages(&["https://new.example/"]),
            &["https://new.example/new/"],
        );
        let rules: Vec<MapRule> = vec![
            "/old-a/=/new/".parse().unwrap(),
            "/old-b/=/new/".parse().unwrap(),
        ];

        let (comparison, disallowed) = marks(&old, None, &new, None, &rules);

        assert_eq!(comparison.missing.len(), 2);
        assert_eq!(disallowed.missing_count(), 2);
    }

    #[test]
    fn each_requested_url_of_a_new_page_counts() {
        // /alias and /old-name redirect to /new-name. The comparison keeps
        // the page of /alias, and the old site disallows /old-name.
        let old = crawled(
            "https://old.example/",
            pages(&["https://old.example/"]),
            &["https://old.example/old-name"],
        );
        let new = crawled(
            "https://new.example/",
            vec![
                page("https://new.example/"),
                page("https://new.example/alias")
                    .with_redirect(url("https://new.example/new-name")),
                page("https://new.example/old-name")
                    .with_redirect(url("https://new.example/new-name")),
            ],
            &[],
        );

        let (comparison, disallowed) = marks(&old, None, &new, None, &[]);

        assert_eq!(comparison.new.len(), 1);
        assert_eq!(comparison.new[0].url.path(), "/alias");
        assert_eq!(
            disallowed.new_page(&comparison.new[0]),
            Some(&url("https://old.example/old-name"))
        );
    }

    #[test]
    fn a_missing_page_with_a_status_has_no_mark() {
        let old = crawled(
            "https://old.example/",
            pages(&["https://old.example/", "https://old.example/a.html"]),
            &[],
        );
        let new = crawled(
            "https://new.example/",
            vec![
                page("https://new.example/"),
                CrawledPage::new(url("https://new.example/a.html"), 404),
            ],
            &["https://new.example/a.html"],
        );
        let robots = Robots::parse("User-agent: *\nDisallow: /a.html\n");

        let (comparison, disallowed) = marks(&old, None, &new, Some(&robots), &[]);

        assert_eq!(comparison.missing[0].status, Some(404));
        assert!(!disallowed.missing(&comparison.missing[0]));
        assert_eq!(disallowed.missing_count(), 0);
    }
}
