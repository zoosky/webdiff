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
mod crawled;
mod files;
#[cfg(feature = "html")]
mod html;
mod json;
mod notice;
pub mod seo;
mod text;

use std::fmt;
use std::sync::Arc;

use url::Url;

use crate::Error;
use crate::crawl::{self, Crawler};
use crate::inventory::{Comparison, MapRule, Normalizer, TrailingSlash, compare};
use crate::utils::{shown, shown_text};
pub use crawled::Crawled;
use crawled::crawled;
#[cfg(feature = "html")]
pub use html::{MAX_PAGE_PAIRS, MAX_TABLE_ROWS};
pub use notice::Notice;
use notice::Notify;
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
}

impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Site")
            .field("start", &shown(&self.start))
            .field("options", &self.options)
            .finish()
    }
}

impl Site {
    /// The site at `start`, with the default crawl options.
    pub fn new(start: Url) -> Self {
        Self {
            start,
            options: crawl::Options::default(),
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
#[derive(Clone, Debug, Default)]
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
    /// The settings of the content check (f0010).
    #[cfg(feature = "content")]
    content: ContentSettings,
}

/// The settings of the content check of a comparison (f0010).
#[cfg(feature = "content")]
#[derive(Clone, Debug)]
struct ContentSettings {
    /// The selectors of the main text of the old site.
    old: crate::content::Selectors,
    /// The selectors of the main text of the new site.
    new: crate::content::Selectors,
    /// The threshold of a `changed` pair.
    threshold: f64,
    /// The number of threads of the comparison of the page pairs, or `None`
    /// for the parallelism of the machine.
    threads: Option<std::num::NonZeroUsize>,
}

#[cfg(feature = "content")]
impl Default for ContentSettings {
    fn default() -> Self {
        Self {
            old: crate::content::Selectors::default(),
            new: crate::content::Selectors::default(),
            threshold: content::DEFAULT_THRESHOLD,
            threads: None,
        }
    }
}

impl Check {
    /// The comparison of `old` with `new`, with `options`. With the feature
    /// `content`, the main text of each page is in its `main` element, and
    /// the threshold of a `changed` pair is 0.95. [`Check::with_selectors`]
    /// and [`Check::with_content_threshold`] change them.
    pub fn new(old: Site, new: Site, options: Options) -> Self {
        Self {
            old,
            new,
            options,
            notify: Notify::default(),
            #[cfg(feature = "content")]
            content: ContentSettings::default(),
        }
    }

    /// The selectors of the main text of the pages of the old site and of
    /// the new site (f0010). Each site has its own, because a redesign
    /// changes the markup.
    #[cfg(feature = "content")]
    pub fn with_selectors(
        mut self,
        old: crate::content::Selectors,
        new: crate::content::Selectors,
    ) -> Self {
        self.content.old = old;
        self.content.new = new;
        self
    }

    /// The threshold of a `changed` page pair, from 0 to 1: a pair whose text
    /// has a lower score is `changed`, and a pair with this score or a higher
    /// one, below 1, is `edited` (f0010). The default is
    /// [`content::DEFAULT_THRESHOLD`], 0.95. [`Check::run`] refuses a value
    /// outside 0 to 1.
    #[cfg(feature = "content")]
    pub fn with_content_threshold(mut self, threshold: f64) -> Self {
        self.content.threshold = threshold;
        self
    }

    /// The number of threads of the comparison of the text of the page
    /// pairs (f0024). The default is the parallelism of the machine. A
    /// program that runs other work at the same time can give less. The
    /// results are the same for each number of threads.
    #[cfg(feature = "content")]
    pub fn with_content_threads(mut self, threads: std::num::NonZeroUsize) -> Self {
        self.content.threads = Some(threads);
        self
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
    /// would report each page of the other site as missing or new. With the
    /// feature `content`, returns [`Error::Threshold`] before a request when
    /// the threshold of [`Check::with_content_threshold`] is not from 0 to 1.
    pub async fn run(self) -> Result<Report, Error> {
        let Self {
            old,
            new,
            options,
            notify,
            #[cfg(feature = "content")]
                content: settings,
        } = self;
        for site in [&old, &new] {
            if !matches!(site.start.scheme(), "http" | "https") || !site.start.has_host() {
                return Err(Error::NotHttp {
                    url: shown_text(site.start.as_str()),
                });
            }
        }
        #[cfg(feature = "content")]
        if !(0.0..=1.0).contains(&settings.threshold) {
            return Err(Error::Threshold {
                value: settings.threshold,
            });
        }
        let prepare = |site: &Site| -> Result<Crawler, Error> {
            let notify = notify.clone();
            Ok(Crawler::new(site.start.as_str(), &site.options)?
                .with_metadata()
                .on_notice(move |notice| notify.send(Notice::Crawl(notice.clone()))))
        };
        let (old_crawler, new_crawler) = (prepare(&old)?, prepare(&new)?);
        #[cfg(feature = "content")]
        let (old_crawler, new_crawler) = (
            old_crawler.with_content(settings.old.clone()),
            new_crawler.with_content(settings.new.clone()),
        );
        #[cfg_attr(not(feature = "content"), allow(unused_mut))]
        let (mut old_crawl, mut new_crawl) = tokio::join!(old_crawler.run(), new_crawler.run());
        // The texts of the pages are only for the content results, so the
        // report does not keep them.
        #[cfg(feature = "content")]
        let texts = (
            std::mem::take(&mut old_crawl.content),
            std::mem::take(&mut new_crawl.content),
        );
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
            let results = content::run(
                &comparison,
                texts,
                new_site.inventory.origin().clone(),
                settings.threshold,
                settings
                    .threads
                    .map_or_else(content::default_threads, std::num::NonZeroUsize::get),
                normalizer,
            )
            .await;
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

    /// The content diff page: one self-contained HTML page with the page
    /// pairs whose text differs, and the mojibake of the new site (f0010).
    /// It marks the removed and the added words of each changed line. It
    /// has inline CSS, and it loads nothing. Each URL hides its password.
    /// Each section has at most [`MAX_PAGE_PAIRS`] pairs, and the JSON report
    /// has all of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Template`] when the template does not render, which
    /// is a defect of webdiff.
    #[cfg(feature = "html")]
    pub fn content_html(&self) -> Result<String, Error> {
        html::content(self)
    }

    /// The HTML report: one self-contained HTML page with all results, for a
    /// person who does not read JSON (f0014). It has a summary with the
    /// count and the status of each result class, a filter for each class,
    /// and a table for each check. It has the content diffs of
    /// [`Report::content_html`] too. It has inline CSS and no script, and it
    /// loads nothing. Each URL hides its password. Each table has at most
    /// [`MAX_TABLE_ROWS`] rows, and the JSON report has all of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Template`] when the template does not render, which
    /// is a defect of webdiff.
    #[cfg(feature = "html")]
    pub fn to_html(&self) -> Result<String, Error> {
        html::report(self)
    }

    /// The text summary: a header line, the notes about the crawls, one line
    /// for each of the first [`TEXT_LIST_LIMIT`] entries of each class, and
    /// the counts. Each URL hides its password.
    pub fn text(&self) -> String {
        text::text(self)
    }
}
