//! The `robots.txt` files and the sitemaps of the two sites of a comparison
//! (f0023).
//!
//! A migration can block the search engines with a `robots.txt` of the
//! staging site, or lose pages from its sitemap. Each site gives its files
//! with its own options, with the guarded client of the sitemap reader. The
//! results go into the SEO results, so the class [`FailClass::Seo`] counts
//! them.
//!
//! [`FailClass::Seo`]: super::FailClass::Seo

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::inventory::{Inventory, MapRule, Normalizer, UrlMapper};
use crate::seo::Check;
use crate::seo::robots::Robots;
use crate::url::Url;
use regex::RegexSet;

use super::seo::SiteProblem;
use super::{Notice, Notify};
use crate::crawl::Options;
use crate::crawl::credentials::{self, Access};
use crate::crawl::sitemap::{self, Fetch, File, Listing};
use crate::utils::shown;

/// The sitemap of one site.
#[derive(Default)]
pub(super) enum Sitemap {
    /// The URLs of the sitemap.
    Urls(Vec<Url>),
    /// The 4xx status of the sitemap: the site has none.
    NotFound(u16),
    /// The sitemap cannot be read. A notice says why.
    #[default]
    Unknown,
}

/// The files of one site. A file that cannot be read gives a notice, and its
/// comparison has no effect.
#[derive(Default)]
pub(super) struct Files {
    /// The rules of `robots.txt`, or `None` when the file cannot be read. A
    /// site with no file (4xx) allows each path, so it has empty rules. A
    /// 5xx status disallows each path (RFC 9309).
    pub robots: Option<Robots>,
    /// `robots.txt` as the read gave it, or `None` when it cannot be read. A
    /// snapshot keeps it (f0013).
    pub robots_file: Option<File>,
    /// The sitemap.
    pub sitemap: Sitemap,
    /// The URL of the sitemap.
    pub sitemap_url: Option<Url>,
}

impl Files {
    /// The files of a site, with the rules of `robots_file`: a file with no
    /// rule allows each path, a 4xx status too, and a 5xx status disallows
    /// each path (RFC 9309).
    pub(super) fn new(
        robots_file: Option<File>,
        sitemap: Sitemap,
        sitemap_url: Option<Url>,
    ) -> Self {
        let robots = robots_file.as_ref().map(|file| match file {
            File::Text(text) => Robots::parse(text),
            File::NotFound(_) => Robots::default(),
            File::Unavailable(_) => Robots::disallow_all(),
        });
        Self {
            robots,
            robots_file,
            sitemap,
            sitemap_url,
        }
    }
}

/// The files of the site at `start`, the URL that the user gave. `origin` is
/// where the crawl landed: the files are there. `options` are the options of
/// the site, for its headers, its cookies, and its addresses. The two files
/// are read at the same time, but one after the other with a concurrency
/// of 1.
pub(super) async fn read(start: &Url, origin: &Url, options: &Options, notify: &Notify) -> Files {
    let mut base = origin.clone();
    base.set_path("/");
    if base.origin() == start.origin() {
        credentials::with_credentials_of(&mut base, start);
    }
    let access = match Access::new(&options.headers, &options.cookies, None) {
        Ok(access) => access,
        Err(reason) => {
            notify.send(Notice::FilesUnreadable {
                url: shown(start),
                reason: reason.to_string(),
            });
            return Files::default();
        }
    };
    let fetch = Fetch::of(options, access);
    let exclude = RegexSet::new(&options.exclude).unwrap_or_else(|_| RegexSet::empty());
    let (Ok(robots_url), Ok(sitemap_url)) = (base.join("/robots.txt"), base.join("/sitemap.xml"))
    else {
        return Files::default();
    };
    let robots = sitemap::robots(&robots_url, start, &fetch, &exclude);
    let sitemap = sitemap::listing(&sitemap_url, start, &fetch, &exclude);
    // With a concurrency of 1, the site gets 1 request at a time (b0020).
    let (robots, sitemap) = if options.concurrency > 1 {
        tokio::join!(robots, sitemap)
    } else {
        (robots.await, sitemap.await)
    };
    let robots = match robots {
        Ok(file) => {
            if let File::Unavailable(status) = file {
                notify.send(Notice::RobotsUnavailable {
                    url: shown(&robots_url),
                    status,
                });
            }
            Some(file)
        }
        Err(error) => {
            notify.send(Notice::RobotsUnreadable {
                reason: error.to_string(),
            });
            None
        }
    };
    let sitemap = match sitemap {
        Ok(Listing::Urls(urls)) => Sitemap::Urls(urls),
        Ok(Listing::NotFound(status)) => Sitemap::NotFound(status),
        Err(error) => {
            notify.send(Notice::SitemapUnreadable {
                reason: error.to_string(),
            });
            Sitemap::Unknown
        }
    };
    Files::new(robots, sitemap, Some(sitemap_url))
}

/// One site for the comparison of the files: its files, its inventory, and
/// the user agent of its crawl.
pub(super) struct Side<'a> {
    /// The files.
    pub files: &'a Files,
    /// The inventory of the crawl.
    pub inventory: &'a Inventory,
    /// The `User-Agent` of the crawl, for the group of `robots.txt`.
    pub user_agent: &'a str,
}

/// The problems of the files of `new` against those of `old`:
///
/// - The pages of the old site that the old `robots.txt` allows, and whose
///   URL on the new site the new `robots.txt` disallows, grouped by the rule
///   of the new file.
/// - Each URL of the old sitemap whose URL on the new site the new sitemap
///   does not list. The page of the problem is the URL on the new site, and
///   the detail is the old URL, so each problem sorts by a URL of the new
///   site.
/// - A new site with no sitemap (4xx) when the old site has one.
/// - Each URL of the new sitemap that the crawl of the new site found with a
///   status other than 2xx. A URL that the crawl did not reach is no problem:
///   the crawl can stop at its limit.
///
/// The URLs of the old site map to the new site with `rules`, as in the
/// inventory comparison.
pub(super) fn problems(
    old: &Side<'_>,
    new: &Side<'_>,
    rules: &[MapRule],
    normalizer: &Normalizer,
    notify: &Notify,
) -> Vec<SiteProblem> {
    let mapper = UrlMapper::new(new.inventory.origin()).with_rules(rules.iter().cloned());
    let mut problems = Vec::new();

    if let (Some(old_robots), Some(new_robots)) = (&old.files.robots, &new.files.robots) {
        let mut blocked: BTreeMap<String, Vec<Url>> = BTreeMap::new();
        for page in old
            .inventory
            .pages()
            .iter()
            .filter(|page| page.is_success())
        {
            let location = page.location();
            if !old_robots.allows(old.user_agent, &path(location)) {
                continue;
            }
            let expected = mapper.map(location);
            if let Some(rule) = new_robots.decision(new.user_agent, &path(&expected))
                && !rule.allow
            {
                blocked.entry(rule.line()).or_default().push(expected);
            }
        }
        for (rule, mut pages) in blocked {
            pages.sort();
            pages.dedup();
            problems.push(SiteProblem {
                check: Check::RobotsDisallow,
                pages,
                detail: rule,
            });
        }
    }

    match (&old.files.sitemap, &new.files.sitemap) {
        (Sitemap::Urls(old_urls), Sitemap::Urls(new_urls)) => {
            problems.extend(sitemaps(
                old, new, old_urls, new_urls, &mapper, normalizer, notify,
            ));
        }
        // The new site lost its sitemap.
        (Sitemap::Urls(old_urls), Sitemap::NotFound(status)) if !old_urls.is_empty() => {
            if let Some(url) = &new.files.sitemap_url {
                problems.push(SiteProblem {
                    check: Check::NoSitemap,
                    pages: vec![url.clone()],
                    detail: format!("HTTP {status}"),
                });
            }
        }
        _ => {}
    }
    problems
}

/// The problems of the two sitemaps (see [`problems`]).
///
/// A sitemap that lists URLs, but none on the origin of its crawl, for
/// example the URLs of the production host on a staging site, gives a
/// notice and no comparison. An old URL that the old crawl found with an
/// error status does not count, and an old URL that redirects counts with
/// its target.
fn sitemaps(
    old: &Side<'_>,
    new: &Side<'_>,
    old_urls: &[Url],
    new_urls: &[Url],
    mapper: &UrlMapper,
    normalizer: &Normalizer,
    notify: &Notify,
) -> Vec<SiteProblem> {
    let old_origin = old.inventory.origin().origin();
    let new_origin = new.inventory.origin().origin();
    let on = |urls: &[Url], origin: &crate::url::Origin| -> Vec<Url> {
        urls.iter()
            .filter(|url| url.origin() == *origin)
            .cloned()
            .collect()
    };
    let (old_on, new_on) = (on(old_urls, &old_origin), on(new_urls, &new_origin));
    for (urls, on_origin, inventory) in [
        (old_urls, &old_on, old.inventory),
        (new_urls, &new_on, new.inventory),
    ] {
        if !urls.is_empty() && on_origin.is_empty() {
            notify.send(Notice::SitemapOffOrigin {
                origin: inventory.origin().origin().ascii_serialization(),
            });
            return Vec::new();
        }
    }
    let mut problems = Vec::new();
    let listed: HashSet<String> = new_on.iter().map(|url| normalizer.key(url)).collect();
    // The pages of each crawl, by the normal form of the requested URL.
    let crawled = |inventory: &Inventory| -> HashMap<String, (u16, Url)> {
        inventory
            .pages()
            .iter()
            .map(|page| {
                (
                    normalizer.key(&page.url),
                    (page.status, page.location().clone()),
                )
            })
            .collect()
    };
    let old_crawl = crawled(old.inventory);
    let mut seen = HashSet::new();
    for url in &old_on {
        if !seen.insert(normalizer.key(url)) {
            continue;
        }
        // An old URL with an error status is no page. An old URL that
        // redirects counts with its target on the old site.
        let page = match old_crawl.get(&normalizer.key(url)) {
            Some((status, _)) if !(200..300).contains(status) => continue,
            Some((_, location)) if location.origin() != old_origin => continue,
            Some((_, location)) => location.clone(),
            None => url.clone(),
        };
        let expected = mapper.map(&page);
        if !listed.contains(&normalizer.key(&expected)) {
            problems.push(SiteProblem {
                check: Check::SitemapMissing,
                pages: vec![expected],
                detail: shown(url),
            });
        }
    }
    // The status of each URL of the new crawl, also of a URL that redirects.
    let mut status: HashMap<String, u16> = HashMap::new();
    for page in new.inventory.pages() {
        status.insert(normalizer.key(page.location()), page.status);
        status
            .entry(normalizer.key(&page.url))
            .or_insert(page.status);
    }
    let mut seen = HashSet::new();
    for url in &new_on {
        let key = normalizer.key(url);
        if let Some(status) = status.get(&key)
            && !(200..300).contains(status)
            && seen.insert(key)
        {
            problems.push(SiteProblem {
                check: Check::SitemapBroken,
                pages: vec![url.clone()],
                detail: format!("HTTP {status}"),
            });
        }
    }
    problems
}

/// The path and the query of `url`, as a rule of `robots.txt` matches them.
pub(super) fn path(url: &Url) -> String {
    match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_owned(),
    }
}
