//! The comparison of an old site and a new site, for a migration check
//! (f0004, f0009, f0011, f0023). The features `crawl` and `seo`, both on by
//! default, give this module.
//!
//! [`Check::run`] crawls the two sites at the same time, and compares:
//!
//! - their page inventories ([`crate::inventory`]): the matched, missing,
//!   and new pages,
//! - the SEO metadata of each matched page pair ([`crate::seo`]),
//! - the main text of each matched page pair, and the mojibake of the new
//!   site (`crate::content`, with the feature `content`),
//! - their `robots.txt` files and their sitemaps, and the missing and new
//!   pages that a `robots.txt` explains ([`Disallowed`]).
//! - the links and the assets of the new site ([`links`], f0011).
//!
//! The [`Report`] has the results, as JSON ([`Report::to_json`]) or as text
//! ([`Report::text`]). With the feature `html`, it also gives the HTML report
//! (`Report::to_html`) and the content diff page (`Report::content_html`).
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
mod disallowed;
mod fail;
mod files;
#[cfg(feature = "html")]
pub(crate) mod html;
pub(crate) mod json;
pub mod links;
mod notice;
mod options;
mod report;
pub mod seo;
pub mod snapshot;
mod text;
#[cfg(feature = "visual")]
pub mod visual;

use std::sync::Arc;

use crate::Error;
use crate::crawl::{self, Crawler};
use crate::inventory::{Normalizer, compare};
use crate::utils::shown_text;
#[cfg(feature = "content")]
use content::ContentSettings;
pub use crawled::Crawled;
use crawled::crawled;
pub use disallowed::Disallowed;
pub use fail::FailClass;
#[cfg(feature = "html")]
pub use html::{MAX_PAGE_PAIRS, MAX_TABLE_ROWS};
pub use notice::Notice;
use notice::Notify;
pub use options::{Options, Site};
pub use report::Report;
pub use text::TEXT_LIST_LIMIT;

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
    /// The staging hosts of the link check (f0011).
    staging_hosts: Vec<String>,
    /// True when the link check also requests the URLs on other hosts.
    external_check: bool,
    /// The snapshot in place of the crawl of the old site (f0013).
    old_snapshot: Option<snapshot::Snapshot>,
    /// The snapshot in place of the crawl of the new site (f0013).
    new_snapshot: Option<snapshot::Snapshot>,
    /// The settings of the content check (f0010).
    #[cfg(feature = "content")]
    content: ContentSettings,
    /// The settings of the visual check (f0012), or `None`.
    #[cfg(feature = "visual")]
    visual: Option<visual::VisualCheck>,
}

impl Check {
    /// The comparison of `old` with `new`, with `options`. With the feature
    /// `content`, the main text of each page is in its `main` element, and
    /// the threshold of a `changed` pair is 0.95. `Check::with_selectors`
    /// and `Check::with_content_threshold` change them.
    pub fn new(old: Site, new: Site, options: Options) -> Self {
        Self {
            old,
            new,
            options,
            notify: Notify::default(),
            staging_hosts: Vec::new(),
            external_check: false,
            old_snapshot: None,
            new_snapshot: None,
            #[cfg(feature = "content")]
            content: ContentSettings::default(),
            #[cfg(feature = "visual")]
            visual: None,
        }
    }

    /// The staging hosts of the link check (f0011): a URL of the new site on
    /// one of them gives `to_staging`. A value is a host, or a host and a
    /// port, for example `staging.new.example:8443`. A value with no port
    /// matches each port. The host of the new site does not count.
    /// [`Check::run`] refuses a value with a scheme, a path, or no host, with
    /// [`Error::StagingHost`].
    pub fn with_staging_hosts(mut self, hosts: impl IntoIterator<Item = String>) -> Self {
        self.staging_hosts = hosts.into_iter().collect();
        self
    }

    /// With `external`, the link check also requests the URLs on other
    /// hosts (f0011 step 2). These requests go to third parties. So they go
    /// one at a time for each host, at least 1 s apart. They have no header
    /// and no credentials of the site. The default is no request to an
    /// other host.
    pub fn with_external_check(mut self, external: bool) -> Self {
        self.external_check = external;
        self
    }

    /// Takes the old site from `snapshot`, not from a crawl (f0013). The old
    /// site of the check becomes [`snapshot::Snapshot::site`].
    pub fn with_old_snapshot(mut self, snapshot: snapshot::Snapshot) -> Self {
        self.old = snapshot.site();
        self.old_snapshot = Some(snapshot);
        self
    }

    /// Compares the screenshots of the matched pages of the new site with the
    /// screenshots of the old site (f0012, f0026). Chrome starts before the
    /// crawl. [`Report::visual`] gives the results.
    ///
    /// - With [`Check::with_old_snapshot`], the old screenshots come from the
    ///   snapshot. The new screenshots use its widths and its hidden
    ///   elements, and the access of the new site.
    /// - With a live old site, each site gets its own Chrome, with its own
    ///   access, and the widths and the hidden elements of `settings`. The
    ///   check takes the first `settings.limit` matched pairs, sorted by the
    ///   old URL, whose two pages give a 2xx status and HTML.
    #[cfg(feature = "visual")]
    pub fn with_screenshots(mut self, settings: visual::VisualCheck) -> Self {
        self.visual = Some(settings);
        self
    }

    /// Takes the new site from `snapshot`, not from a crawl (f0013). The link
    /// check then sends no request: the site of a snapshot can be gone.
    pub fn with_new_snapshot(mut self, snapshot: snapshot::Snapshot) -> Self {
        self.new = snapshot.site();
        self.new_snapshot = Some(snapshot);
        self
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
    /// feature `content`, returns `Error::Threshold` before a request when
    /// the threshold of `Check::with_content_threshold` is not from 0 to 1.
    /// Returns [`Error::StagingHost`] before a request for a staging host of
    /// [`Check::with_staging_hosts`] that is not valid. With the feature
    /// `visual`, returns `Error::Visual` before a request when
    /// [`Options::fail_on`] has `Visual` with no screenshots, and for
    /// `Check::with_screenshots` when the threshold is not from 0 to 1, when
    /// the snapshot of the old site has no screenshots, when the new site is
    /// a snapshot, or when Chrome does not start.
    pub async fn run(self) -> Result<Report, Error> {
        let Self {
            old,
            new,
            options,
            notify,
            staging_hosts,
            external_check,
            old_snapshot,
            new_snapshot,
            #[cfg(feature = "content")]
                content: settings,
            #[cfg(feature = "visual")]
            visual,
        } = self;
        #[cfg_attr(not(feature = "visual"), allow(unused_mut))]
        let mut old_snapshot = old_snapshot;
        for site in [&old, &new] {
            if !matches!(site.start.scheme(), "http" | "https") || !site.start.has_host() {
                return Err(Error::NotHttp {
                    url: shown_text(site.start.as_str()),
                });
            }
        }
        for value in &staging_hosts {
            links::staging_host(value).map_err(|reason| Error::StagingHost {
                value: value.clone(),
                reason,
            })?;
        }
        #[cfg(feature = "content")]
        if !(0.0..=1.0).contains(&settings.threshold) {
            return Err(Error::Threshold {
                value: settings.threshold,
            });
        }
        // The visual check takes the screenshots out of the snapshot of the
        // old site, or starts a Chrome for the live old site. It starts
        // Chrome for the new site before the crawl.
        #[cfg(feature = "visual")]
        if visual.is_none() && options.fail_on.contains(&FailClass::Visual) {
            return Err(Error::Visual {
                reason: "`fail_on` has `visual`, but the comparison takes no screenshots"
                    .to_owned(),
            });
        }
        #[cfg(feature = "visual")]
        let visual = match visual {
            Some(settings) => Some(
                visual::prepare(
                    settings,
                    (&old, old_snapshot.as_mut()),
                    &new,
                    new_snapshot.is_some(),
                )
                .await?,
            ),
            None => None,
        };
        // An error between the start of Chrome and the visual check returns
        // through this block, so Chrome stops before the return.
        #[cfg(feature = "visual")]
        let mut visual = visual;
        let result = async {
            let prepare = |site: &Site| -> Result<Crawler, Error> {
                let notify = notify.clone();
                Ok(Crawler::new(site.start.as_str(), &site.options)?
                    .with_metadata()
                    .on_notice(move |notice| notify.send(Notice::Crawl(notice.clone()))))
            };
            // A snapshot gives its crawl and its files, and gets no crawler.
            let (old_saved, old_saved_files) =
                old_snapshot.map(snapshot::Snapshot::into_parts).unzip();
            let (new_saved, new_saved_files) =
                new_snapshot.map(snapshot::Snapshot::into_parts).unzip();
            let live = new_saved.is_none();
            let old_crawler = old_saved.is_none().then(|| prepare(&old)).transpose()?;
            let new_crawler = live
                .then(|| prepare(&new).map(Crawler::with_links))
                .transpose()?;
            #[cfg(feature = "content")]
            let (old_crawler, new_crawler) = (
                old_crawler.map(|crawler| crawler.with_content(settings.old.clone())),
                new_crawler.map(|crawler| crawler.with_content(settings.new.clone())),
            );
            let crawl = |crawler: Option<Crawler>, saved: Option<crawl::Crawl>| async move {
                match (saved, crawler) {
                    (Some(crawl), _) => crawl,
                    (None, Some(crawler)) => crawler.run().await,
                    (None, None) => crawl::Crawl::default(),
                }
            };
            #[cfg_attr(not(feature = "content"), allow(unused_mut))]
            let (mut old_crawl, mut new_crawl) =
                tokio::join!(crawl(old_crawler, old_saved), crawl(new_crawler, new_saved));
            // The texts of the pages are only for the content results, so the
            // report does not keep them.
            #[cfg(feature = "content")]
            let texts = (
                std::mem::take(&mut old_crawl.content),
                std::mem::take(&mut new_crawl.content),
            );
            // The links and the assets only for the link check.
            let references = std::mem::take(&mut new_crawl.references);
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
            let read = |site: &Site, crawled: &Crawled, saved: Option<files::Files>| {
                let notify = notify.clone();
                let (start, origin, options) = (
                    site.start.clone(),
                    crawled.inventory.origin().clone(),
                    site.options.clone(),
                );
                async move {
                    match saved {
                        Some(files) => files,
                        None => files::read(&start, &origin, &options, &notify).await,
                    }
                }
            };
            let (old_files, new_files) = tokio::join!(
                read(&old, &old_site, old_saved_files),
                read(&new, &new_site, new_saved_files)
            );
            let new_side = disallowed::Side::of(&new, &new_site, new_files.robots.as_ref());
            let disallowed = Disallowed::new(
                &disallowed::Side::of(&old, &old_site, old_files.robots.as_ref()),
                &new_side,
                &comparison,
                &options.rules,
                &normalizer,
            );
            let links = links::check(
                &links::Input {
                    old: &old_site,
                    new: &new_side,
                    site: &new,
                    references: &references,
                    staging_hosts: &staging_hosts,
                    external: external_check,
                    live,
                    normalizer: &normalizer,
                },
                &notify,
            )
            .await;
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

            #[cfg(feature = "visual")]
            let visual_results = match visual.take() {
                Some(prepared) => Some(
                    visual::run(prepared, &comparison, old_site.inventory.origin(), &notify).await,
                ),
                None => None,
            };

            let mut report = Report {
                old: old_site,
                new: new_site,
                comparison,
                disallowed,
                seo,
                links,
                #[cfg(feature = "content")]
                content,
                #[cfg(feature = "visual")]
                visual: visual_results,
                #[cfg(feature = "visual")]
                visual_images: None,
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
            Ok::<Report, Error>(report)
        }
        .await;
        #[cfg(feature = "visual")]
        if let Some(prepared) = visual {
            prepared.close().await;
        }
        result
    }
}
