//! The comparison of an old site and a new site, for a migration check
//! (f0004, f0009, f0023). The features `crawl` and `seo`, both on by
//! default, give this module.
//!
//! [`Check::run`] crawls the two sites at the same time, and compares:
//!
//! - their page inventories ([`crate::inventory`]): the matched, missing,
//!   and new pages,
//! - the SEO metadata of each matched page pair ([`crate::seo`]),
//! - the main text of each matched page pair, and the mojibake of the new
//!   site ([`crate::content`], with the feature `content`),
//! - their `robots.txt` files and their sitemaps.
//!
//! The [`Report`] has the results, as JSON ([`Report::to_json`]) or as text
//! ([`Report::text`]).
//!
//! # Example
//!
//! ```no_run
//! use webdiff::site::{Check, Options, Site};
//! use webdiff::url::Url;
//!
//! # async fn run() -> webdiff::Result<()> {
//! let old = Site::new(Url::parse("https://www.example.com/").unwrap());
//! let new = Site::new(Url::parse("https://new.example.com/").unwrap());
//! let options = Options {
//!     rules: vec!["/de/produkte/=/de/products/".parse()?],
//!     ..Options::default()
//! };
//! let report = Check::new(old, new, options).run().await?;
//! print!("{}", report.text());
//! # Ok(())
//! # }
//! ```

#[cfg(feature = "content")]
pub mod content;
mod files;
mod json;
pub mod seo;
mod text;

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use url::Url;

use crate::Error;
use crate::crawl::{self, Crawl, Crawler};
use crate::inventory::{
    Comparison, CrawledPage, Inventory, MapRule, Normalizer, TrailingSlash, compare,
};
use crate::seo::Metadata;
use crate::utils::{shown, shown_text};
pub use text::TEXT_LIST_LIMIT;

/// A site of a comparison: its start URL, and the options of its crawl. Each
/// site has its own options, for example the credentials of a staging site.
/// Its `Debug` form hides the password and the secrets of the options.
#[derive(Clone)]
pub struct Site {
    /// The start URL. A user name and a password in it go with each request
    /// of the crawl, as Basic Auth.
    pub start: Url,
    /// The options of the crawl.
    pub options: crawl::Options,
    /// The selectors of the main text of the pages of the site (f0010).
    #[cfg(feature = "content")]
    pub content: crate::content::Selectors,
}

impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Site")
            .field("start", &shown(&self.start))
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl Site {
    /// The site at `start`, with the default crawl options, and the main
    /// text in the `main` element of each page.
    pub fn new(start: Url) -> Self {
        Self {
            start,
            options: crawl::Options::default(),
            #[cfg(feature = "content")]
            content: crate::content::Selectors::default(),
        }
    }
}

/// A result class that makes a comparison fail (see [`Options::fail_on`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FailClass {
    /// A page of the old site that does not exist on the new site.
    Missing,
    /// A page of the new site that no page of the old site maps to.
    New,
    /// An SEO result: a difference of a page pair, or a problem of the new
    /// site.
    Seo,
    /// A content result: a page pair whose text changed below the threshold,
    /// or a page of the new site with mojibake that its old page does not
    /// have (f0010).
    #[cfg(feature = "content")]
    Content,
}

impl FailClass {
    /// The name of the class in the report: `missing`, `new`, `seo`, or
    /// `content`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::New => "new",
            Self::Seo => "seo",
            #[cfg(feature = "content")]
            Self::Content => "content",
        }
    }
}

/// The options of a comparison.
#[derive(Clone, Debug)]
pub struct Options {
    /// The mapping rules of the old URLs to the new site, in order (see
    /// [`MapRule`]).
    pub rules: Vec<MapRule>,
    /// The rule for a trailing slash: by default, `/blog/` and `/blog` are
    /// the same page.
    pub trailing_slash: TrailingSlash,
    /// The result classes that make the comparison fail: a class with an
    /// entry is in [`Report::failing`]. An empty list never fails.
    pub fail_on: Vec<FailClass>,
    /// The threshold of a `changed` page pair, from 0 to 1: a pair whose
    /// text has a lower score is `changed` (f0010). The default is
    /// [`content::DEFAULT_THRESHOLD`], 0.95.
    #[cfg(feature = "content")]
    pub content_threshold: f64,
}

impl Default for Options {
    /// No mapping rule, a trailing slash that does not count, no class that
    /// fails, and the default threshold of the content check.
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            trailing_slash: TrailingSlash::default(),
            fail_on: Vec::new(),
            #[cfg(feature = "content")]
            content_threshold: content::DEFAULT_THRESHOLD,
        }
    }
}

/// A notice of a comparison: a fact that changes the result, for the user.
/// [`Check::on_notice`] gives each notice to a callback, at the time that it
/// occurs.
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Notice {
    /// A notice of the crawl of the old site or of the new site.
    #[error("{0}")]
    Crawl(crawl::Notice),
    /// The headers of a site are not valid, so its files cannot be read.
    #[error("the files of {url} cannot be read: {reason}")]
    FilesUnreadable {
        /// The start URL of the site, with its password hidden.
        url: String,
        /// The reason.
        reason: String,
    },
    /// `robots.txt` gives a 5xx status. RFC 9309 takes this as a disallow
    /// of each path.
    #[error("{url} gives HTTP {status}. RFC 9309 takes this as a disallow of each path")]
    RobotsUnavailable {
        /// The URL of `robots.txt`, with its password hidden.
        url: String,
        /// The status.
        status: u16,
    },
    /// `robots.txt` cannot be read, so the comparison of the `robots.txt`
    /// files has no effect.
    #[error("{reason}. The comparison of the robots.txt files has no effect")]
    RobotsUnreadable {
        /// Why the file cannot be read.
        reason: String,
    },
    /// The sitemap cannot be read, so the comparison of the sitemaps has no
    /// effect.
    #[error("{reason}. The comparison of the sitemaps has no effect")]
    SitemapUnreadable {
        /// Why the sitemap cannot be read.
        reason: String,
    },
    /// The sitemap of a site lists URLs, but none on the origin of its
    /// crawl, for example the URLs of the production host on a staging
    /// site. So the comparison of the sitemaps has no effect.
    #[error(
        "the sitemap of {origin} lists no URL on that origin, so the comparison of the sitemaps has no effect"
    )]
    SitemapOffOrigin {
        /// The origin of the crawl.
        origin: String,
    },
    /// No element matched the main selector on one site or both, for some
    /// compared page pairs. Their text comes from the whole page, with no
    /// `header`, `nav`, `footer`, and `aside` (f0010).
    #[cfg(feature = "content")]
    #[error(
        "{pairs} of {compared} compared page pairs have no element of the main selector on a site, so their text comes from the whole page. Give the selector of the main text of each site"
    )]
    ContentFallback {
        /// The number of these pairs.
        pairs: usize,
        /// The number of compared pairs.
        compared: usize,
    },
}

/// A callback of the notices of a comparison (see [`Check::on_notice`]).
type Callback = Arc<dyn Fn(&Notice) + Send + Sync>;

/// The callback of the notices of a comparison, or none.
#[derive(Clone, Default)]
struct Notify(Option<Callback>);

impl Notify {
    /// Gives `notice` to the callback.
    fn send(&self, notice: Notice) {
        if let Some(callback) = &self.0 {
            callback(&notice);
        }
    }
}

/// A comparison of an old site and a new site that is ready to start.
pub struct Check {
    /// The old site.
    old: Site,
    /// The new site.
    new: Site,
    /// The options of the comparison.
    options: Options,
    /// The callback of the notices.
    notify: Notify,
}

impl Check {
    /// The comparison of `old` with `new`, with `options`.
    pub fn new(old: Site, new: Site, options: Options) -> Self {
        Self {
            old,
            new,
            options,
            notify: Notify::default(),
        }
    }

    /// Gives each notice of the comparison to `callback`, at the time that
    /// it occurs. See [`Notice`]. Without a callback, the comparison gives no
    /// notice.
    pub fn on_notice(mut self, callback: impl Fn(&Notice) + Send + Sync + 'static) -> Self {
        self.notify = Notify(Some(Arc::new(callback)));
        self
    }

    /// Crawls the two sites at the same time, and compares them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotHttp`] when a start URL is not an `http` or
    /// `https` URL with a host, for example `staging.example:8080/`, which
    /// parses with the scheme `staging.example`. Returns
    /// [`Error::NotStarted`] when a crawl cannot start, and
    /// [`Error::NoPage`] when a crawl finds no page with a 2xx status on the
    /// origin of its site. Then the site cannot be reached, and a comparison
    /// would report each page of the other site as missing or new.
    pub async fn run(self) -> Result<Report, Error> {
        let Self {
            old,
            new,
            options,
            notify,
        } = self;
        for site in [&old, &new] {
            if !matches!(site.start.scheme(), "http" | "https") || !site.start.has_host() {
                return Err(Error::NotHttp {
                    url: shown_text(site.start.as_str()),
                });
            }
        }
        #[cfg(feature = "content")]
        if !(0.0..=1.0).contains(&options.content_threshold) {
            return Err(Error::Threshold {
                value: options.content_threshold,
            });
        }
        let prepare = |site: &Site| -> Result<Crawler, Error> {
            let notify = notify.clone();
            let crawler = Crawler::new(site.start.as_str(), &site.options)?
                .with_metadata()
                .on_notice(move |notice| notify.send(Notice::Crawl(notice.clone())));
            #[cfg(feature = "content")]
            let crawler = crawler.with_content(site.content.clone());
            Ok(crawler)
        };
        let (old_crawler, new_crawler) = (prepare(&old)?, prepare(&new)?);
        let (old_crawl, new_crawl) = tokio::join!(old_crawler.run(), new_crawler.run());
        let old_site = crawled(&old, old_crawl)?;
        let new_site = crawled(&new, new_crawl)?;

        let normalizer = Normalizer::new().with_trailing_slash(options.trailing_slash);
        let comparison = compare(
            &old_site.inventory,
            &new_site.inventory,
            &options.rules,
            &normalizer,
        );
        let mut seo = seo::results(
            &comparison,
            &seo::Sites {
                old: &old_site.metadata,
                old_origin: old_site.inventory.origin(),
                new: &new_site.metadata,
                new_origin: new_site.inventory.origin(),
            },
            &options.rules,
            &normalizer,
        );
        // The robots.txt files and the sitemaps of both sites (f0023).
        let (old_files, new_files) = tokio::join!(
            files::read(
                &old.start,
                old_site.inventory.origin(),
                &old.options,
                &notify
            ),
            files::read(
                &new.start,
                new_site.inventory.origin(),
                &new.options,
                &notify
            )
        );
        seo.problems.extend(files::problems(
            &files::Side {
                files: &old_files,
                inventory: &old_site.inventory,
                user_agent: &old.options.user_agent,
            },
            &files::Side {
                files: &new_files,
                inventory: &new_site.inventory,
                user_agent: &new.options.user_agent,
            },
            &options.rules,
            &normalizer,
            &notify,
        ));
        seo.sort();
        #[cfg(feature = "content")]
        let content = {
            let results = content::results(
                &comparison,
                &content::Sites {
                    old: &old_site.content,
                    new: &new_site.content,
                    new_origin: new_site.inventory.origin(),
                },
                options.content_threshold,
                &normalizer,
            );
            if results.fallback > 0 {
                notify.send(Notice::ContentFallback {
                    pairs: results.fallback,
                    compared: results.compared,
                });
            }
            results
        };

        let mut report = Report {
            old: old_site,
            new: new_site,
            comparison,
            seo,
            #[cfg(feature = "content")]
            content,
            rules: options.rules,
            trailing_slash: options.trailing_slash,
            fail_on: Vec::new(),
            failing: Vec::new(),
        };
        for class in options.fail_on {
            if !report.fail_on.contains(&class) {
                report.fail_on.push(class);
            }
        }
        report.failing = report
            .fail_on
            .iter()
            .copied()
            .filter(|class| report.count(*class) > 0)
            .collect();
        Ok(report)
    }
}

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
    /// The SEO metadata of each page, by the URL where the page is.
    pub metadata: HashMap<Url, Metadata>,
    /// The main text of each page, by the URL where the page is (f0010).
    #[cfg(feature = "content")]
    pub content: HashMap<Url, crate::content::Text>,
}

impl fmt::Debug for Crawled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Crawled")
            .field("start", &shown(&self.start))
            .field("origin", &shown(self.inventory.origin()))
            .field("pages", &self.inventory.pages().len())
            .field("limit", &self.limit)
            .field("limit_reached", &self.limit_reached)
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
fn crawled(site: &Site, crawl: Crawl) -> Result<Crawled, Error> {
    let reason = crawl.failure_reason();
    let Crawl {
        pages,
        not_started,
        limit_reached,
        hint,
        metadata,
        #[cfg(feature = "content")]
        content,
        ..
    } = crawl;
    let inventory = Inventory::new(&site.start, pages);
    if inventory.pages().iter().any(CrawledPage::is_success) {
        return Ok(Crawled {
            start: site.start.clone(),
            inventory,
            limit: site.options.limit,
            limit_reached,
            metadata,
            #[cfg(feature = "content")]
            content,
        });
    }
    let url = shown(&site.start);
    Err(match not_started {
        Some(reason) => Error::NotStarted { url, reason },
        None => Error::NoPage { url, reason, hint },
    })
}

/// The results of a comparison of two sites. Its `Debug` form gives the
/// sites and the counts, with no password.
pub struct Report {
    /// The old site.
    old: Crawled,
    /// The new site.
    new: Crawled,
    /// The inventory comparison.
    comparison: Comparison,
    /// The SEO results.
    seo: seo::Results,
    /// The content results (f0010).
    #[cfg(feature = "content")]
    content: content::Results,
    /// The mapping rules.
    rules: Vec<MapRule>,
    /// The rule for a trailing slash.
    trailing_slash: TrailingSlash,
    /// The classes of [`Options::fail_on`], each one time.
    fail_on: Vec<FailClass>,
    /// The classes of `fail_on` with an entry.
    failing: Vec<FailClass>,
}

impl fmt::Debug for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Report")
            .field("old", &self.old)
            .field("new", &self.new)
            .field("matched", &self.comparison.matched.len())
            .field("missing", &self.comparison.missing.len())
            .field("new_pages", &self.comparison.new.len())
            .field("seo", &self.seo.count())
            .field("failing", &self.failing)
            .finish_non_exhaustive()
    }
}

impl Report {
    /// The old site.
    pub fn old_site(&self) -> &Crawled {
        &self.old
    }

    /// The new site.
    pub fn new_site(&self) -> &Crawled {
        &self.new
    }

    /// The comparison of the page inventories.
    pub fn comparison(&self) -> &Comparison {
        &self.comparison
    }

    /// The SEO results: the differences of the page pairs, and the problems
    /// of the new site.
    pub fn seo(&self) -> &seo::Results {
        &self.seo
    }

    /// The content results: the page pairs whose text differs, and the
    /// pages of the new site with mojibake (f0010).
    #[cfg(feature = "content")]
    pub fn content(&self) -> &content::Results {
        &self.content
    }

    /// The number of entries of `class`.
    pub fn count(&self, class: FailClass) -> usize {
        match class {
            FailClass::Missing => self.comparison.missing.len(),
            FailClass::New => self.comparison.new.len(),
            FailClass::Seo => self.seo.count(),
            #[cfg(feature = "content")]
            FailClass::Content => self.content.count(),
        }
    }

    /// The classes of [`Options::fail_on`] that have an entry, in their
    /// order.
    pub fn failing(&self) -> &[FailClass] {
        &self.failing
    }

    /// True when a class of [`Options::fail_on`] has an entry.
    pub fn failed(&self) -> bool {
        !self.failing.is_empty()
    }

    /// The report as pretty JSON, with a final newline. `cli/README.md`
    /// describes the schema. Each URL hides its password.
    pub fn to_json(&self) -> String {
        json::json(self)
    }

    /// The text summary: a header line, the notes about the crawls, one line
    /// for each of the first [`TEXT_LIST_LIMIT`] entries of each class, and
    /// the counts. Each URL hides its password.
    pub fn text(&self) -> String {
        text::text(self)
    }
}
