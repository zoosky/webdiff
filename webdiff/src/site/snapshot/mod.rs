//! A crawl saved as a directory, the snapshot of a site (f0013).
//!
//! A comparison needs two sites. After the cutover, the old site is gone,
//! and a regression check compares a site with an earlier state of itself.
//! So [`Snapshot::take`] saves the crawl of a site, and [`Check`] can use it
//! in place of a live site ([`Check::with_old_snapshot`],
//! [`Check::with_new_snapshot`]). The comparison then gives the same report
//! as with the live site at the time of the snapshot.
//!
//! A snapshot is a directory:
//!
//! - `manifest.json`: the schema version, the version of webdiff, the time,
//!   the crawl settings, and each page with its file.
//! - `pages/<slug>_<hash>.json`: one file for each requested URL, with its
//!   status, its redirect, its SEO metadata, its main text, and its links
//!   and assets.
//! - `robots.txt` and `sitemap.json`, when the site has them.
//! - `screenshots/<slug>_<hash>_<width>.png`: with the feature `visual` and
//!   `Take::with_screenshots`, a full-page screenshot of each HTML page at
//!   each width (f0012). The manifest lists them, and the reason of each
//!   failed screenshot.
//!
//! The pages are sorted, so two snapshots of the same content are the same,
//! byte for byte, except for the time in the manifest. git and a diff tool
//! show the changes between two snapshots.
//!
//! # Example
//!
//! ```no_run
//! use webdiff::site::snapshot::Snapshot;
//! use webdiff::site::{Check, Options, Site};
//! use webdiff::url::Url;
//!
//! # async fn run() -> webdiff::Result<()> {
//! let old = Site::new(Url::parse("https://www.old.example/").unwrap());
//! Snapshot::take(old).run().await?.write("old-2026-11-30".as_ref())?;
//!
//! // After the cutover:
//! let snapshot = Snapshot::read("old-2026-11-30".as_ref())?;
//! let new = Site::new(Url::parse("https://www.new.example/").unwrap());
//! let report = Check::new(snapshot.site(), new, Options::default())
//!     .with_old_snapshot(snapshot)
//!     .run()
//!     .await?;
//! # Ok(())
//! # }
//! ```
//!
//! [`Check`]: super::Check
//! [`Check::with_old_snapshot`]: super::Check::with_old_snapshot
//! [`Check::with_new_snapshot`]: super::Check::with_new_snapshot

mod convert;
mod disk;
mod names;
mod record;
#[cfg(feature = "visual")]
mod shots;

use std::fmt;
use std::path::Path;

use url::Url;

use super::files::{self, Files};
use super::{Notice, Notify, Site, crawled};
use crate::Error;
use crate::crawl::{self, Crawl, Crawler};
use crate::inventory::{CrawledPage, Inventory};
use crate::utils::shown;

#[cfg(feature = "visual")]
pub(crate) use names::pair_name;
#[cfg(feature = "visual")]
pub use shots::{DEFAULT_LIMIT, DEFAULT_PARALLEL, ScreenshotSettings, Screenshots, Shot};
#[cfg(feature = "visual")]
pub(crate) use shots::{Pace, Taken, browser_options, reason as reason_of};

/// The schema version of a snapshot. Change it when a field changes its
/// meaning, or when webdiff removes a field.
pub const SCHEMA_VERSION: u32 = 1;

/// The crawl of a site, saved for a later comparison. Its `Debug` form gives
/// the start URL, the time, and the number of pages.
pub struct Snapshot {
    /// The start URL, with no credentials.
    start: Url,
    /// The time of the snapshot, RFC 3339 in UTC.
    created: String,
    /// The `User-Agent` of the crawl.
    user_agent: String,
    /// True when the crawl respected `robots.txt`.
    respect_robots: bool,
    /// The page limit of the crawl.
    limit: Option<u32>,
    /// The crawl.
    crawl: Crawl,
    /// `robots.txt` and the sitemap.
    files: Files,
    /// The screenshots, or `None` for a snapshot with no screenshots.
    #[cfg(feature = "visual")]
    screenshots: Option<shots::Taken>,
}

impl fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Snapshot")
            .field("start", &shown(&self.start))
            .field("created", &self.created)
            .field("pages", &self.crawl.pages.len())
            .finish_non_exhaustive()
    }
}

/// The facts of a snapshot from its manifest ([`Snapshot::info`]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Info {
    /// The start URL of the crawl, with no credentials.
    pub start: Url,
    /// The time of the snapshot, RFC 3339 in UTC.
    pub created: String,
    /// The number of requested URLs.
    pub pages: usize,
}

/// A snapshot that is ready to start ([`Snapshot::take`]).
pub struct Take {
    site: Site,
    #[cfg(feature = "content")]
    selectors: crate::content::Selectors,
    notify: Notify,
    #[cfg(feature = "visual")]
    screenshots: Option<Screenshots>,
}

impl Take {
    /// The selectors of the main text of the pages (f0010). The default is
    /// the `main` element.
    #[cfg(feature = "content")]
    pub fn with_selectors(mut self, selectors: crate::content::Selectors) -> Self {
        self.selectors = selectors;
        self
    }

    /// Takes a full-page screenshot of the HTML pages with a 2xx status, at
    /// each width of `screenshots`, in headless Chrome (f0012). Chrome
    /// starts before the crawl, so a missing Chrome stops the snapshot
    /// before a long crawl. Chrome gets the access of the site: its headers,
    /// its cookies, the credentials of its start URL, its mappings of hosts,
    /// and the acceptance of an invalid certificate.
    #[cfg(feature = "visual")]
    pub fn with_screenshots(mut self, screenshots: Screenshots) -> Self {
        self.screenshots = Some(screenshots);
        self
    }

    /// Gives each notice of the crawl and of the files to `callback`.
    pub fn on_notice(mut self, callback: impl Fn(&Notice) + Send + Sync + 'static) -> Self {
        self.notify = Notify(Some(std::sync::Arc::new(callback)));
        self
    }

    /// Crawls the site, with the SEO metadata, the main text, and the links
    /// and assets of each page, and reads its `robots.txt` and its sitemap,
    /// as [`Check::run`](super::Check::run) does.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotHttp`] for a start URL that is not an `http` or
    /// `https` URL with a host, [`Error::NotStarted`] when the crawl cannot
    /// start, and [`Error::NoPage`] when it finds no page with a 2xx status
    /// on the origin of the site. With screenshots, it returns
    /// `Error::Visual` when Chrome does not start. A failed screenshot is
    /// a notice, not an error.
    pub async fn run(self) -> Result<Snapshot, Error> {
        let Self {
            site,
            #[cfg(feature = "content")]
            selectors,
            notify,
            #[cfg(feature = "visual")]
            screenshots,
        } = self;
        if !matches!(site.start.scheme(), "http" | "https") || !site.start.has_host() {
            return Err(Error::NotHttp {
                url: crate::utils::shown_text(site.start.as_str()),
            });
        }
        // Chrome, its temporary directory, and the pace of the screenshots
        // come before the crawl, so a missing Chrome or a full disk does not
        // lose a crawl.
        #[cfg(feature = "visual")]
        let browser = match screenshots {
            Some(settings) => {
                let temp = shots::temp_dir()?;
                let pace = shots::Pace::of(&settings, &site);
                let options = shots::browser_options(&site, &settings.options);
                let browser = crate::visual::Browser::launch(options).await?;
                Some((browser, temp, pace, settings))
            }
            None => None,
        };
        #[cfg(feature = "content")]
        let crawled = Self::crawl(site, selectors, &notify).await;
        #[cfg(not(feature = "content"))]
        let crawled = Self::crawl(site, &notify).await;
        #[cfg(feature = "visual")]
        let crawled = match browser {
            Some((browser, temp, pace, settings)) => {
                let crawled = match crawled {
                    Ok(mut snapshot) => {
                        let pages = snapshot.html_pages();
                        let taken =
                            shots::take(&browser, temp, pages, &settings, pace, &notify).await;
                        snapshot.screenshots = Some(taken);
                        Ok(snapshot)
                    }
                    Err(error) => Err(error),
                };
                browser.close().await;
                crawled
            }
            None => crawled,
        };
        crawled
    }

    /// The crawl of the site, and its files, as [`Take::run`] says.
    async fn crawl(
        site: Site,
        #[cfg(feature = "content")] selectors: crate::content::Selectors,
        notify: &Notify,
    ) -> Result<Snapshot, Error> {
        let crawl_notify = notify.clone();
        let crawler = Crawler::new(site.start.as_str(), &site.options)?
            .with_metadata()
            .with_links()
            .on_notice(move |notice| crawl_notify.send(Notice::Crawl(notice.clone())));
        #[cfg(feature = "content")]
        let crawler = crawler.with_content(selectors);
        let crawl = crawler.run().await;
        let inventory = Inventory::new(&site.start, crawl.pages.clone());
        if !inventory.pages().iter().any(CrawledPage::is_success) {
            return match crawled(&site, crawl) {
                Err(error) => Err(error),
                Ok(_) => Err(Error::NoPage {
                    url: shown(&site.start),
                    reason: "the crawl found no page".to_owned(),
                    hint: None,
                }),
            };
        }
        let files = files::read(&site.start, inventory.origin(), &site.options, notify).await;
        let mut start = site.start.clone();
        // These calls fail only for a URL that cannot have credentials.
        let _ = start.set_username("");
        let _ = start.set_password(None);
        Ok(Snapshot {
            start,
            created: names::now(),
            user_agent: site.options.user_agent.clone(),
            respect_robots: site.options.respect_robots,
            limit: site.options.limit,
            crawl,
            files,
            #[cfg(feature = "visual")]
            screenshots: None,
        })
    }
}

impl Snapshot {
    /// The snapshot of `site`, with its crawl options. Start it with
    /// [`Take::run`].
    pub fn take(site: Site) -> Take {
        Take {
            site,
            #[cfg(feature = "content")]
            selectors: crate::content::Selectors::default(),
            notify: Notify::default(),
            #[cfg(feature = "visual")]
            screenshots: None,
        }
    }

    /// The start URL of the crawl, with no credentials.
    pub fn start(&self) -> &Url {
        &self.start
    }

    /// The time of the snapshot, RFC 3339 in UTC, for example
    /// `2026-11-30T14:05:09Z`.
    pub fn created(&self) -> &str {
        &self.created
    }

    /// The number of requested URLs of the crawl.
    pub fn pages(&self) -> usize {
        self.crawl.pages.len()
    }

    /// The pages of the snapshot with a 2xx status on the origin where its
    /// crawl landed: their locations, in the order of the requested URLs.
    /// The redirect check after the cutover uses them as the old URLs
    /// (`redirects::Source::Snapshot`).
    pub fn found_pages(&self) -> Vec<Url> {
        let inventory = Inventory::new(&self.start, self.crawl.pages.clone());
        let mut pages: Vec<&CrawledPage> = inventory
            .pages()
            .iter()
            .filter(|page| page.is_success())
            .collect();
        pages.sort_by(|a, b| a.url.as_str().cmp(b.url.as_str()));
        pages
            .into_iter()
            .map(|page| page.location().clone())
            .collect()
    }

    /// The HTML pages of the snapshot with a 2xx status on the origin where
    /// its crawl landed, sorted by URL: the pages of the screenshots.
    #[cfg(feature = "visual")]
    fn html_pages(&self) -> Vec<Url> {
        let inventory = Inventory::new(&self.start, self.crawl.pages.clone());
        let origin = inventory.origin().origin();
        // A URL that redirects shows the page of its target, so the
        // screenshot is of the location, one time. A page that only a
        // redirect reaches gets its screenshot too.
        let mut pages: Vec<Url> = inventory
            .pages()
            .iter()
            .filter(|page| page.is_success() && crate::crawl::is_html(page))
            .map(|page| page.location().clone())
            .filter(|location| location.origin() == origin)
            .collect();
        pages.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        pages.dedup();
        pages
    }

    /// The screenshots of the snapshot (f0012), sorted by URL and width: an
    /// empty list for a snapshot with no screenshots. A failed screenshot
    /// has its reason.
    #[cfg(feature = "visual")]
    pub fn screenshots(&self) -> &[Shot] {
        self.screenshots
            .as_ref()
            .map_or(&[], |taken| taken.shots.as_slice())
    }

    /// The widths and the hidden elements of the screenshots, or `None` for
    /// a snapshot with no screenshots. A later check takes its screenshots
    /// with the same settings.
    #[cfg(feature = "visual")]
    pub fn screenshot_settings(&self) -> Option<&ScreenshotSettings> {
        self.screenshots.as_ref().map(|taken| &taken.settings)
    }

    /// The PNG of the screenshot of `url` at `width`, or `None` when the
    /// snapshot has no such screenshot, also for a failed one. A read
    /// snapshot reads the file only now.
    ///
    /// # Errors
    ///
    /// Gives [`Error::Snapshot`] when the file cannot be read, or is not a
    /// regular file.
    #[cfg(feature = "visual")]
    pub fn screenshot(&self, url: &Url, width: u32) -> Option<Result<Vec<u8>, Error>> {
        self.screenshots.as_ref()?.png(url, width)
    }

    /// The site of the snapshot for a [`Check`](super::Check): its start
    /// URL, and the crawl settings that the comparison reads (the user
    /// agent, the respect for `robots.txt`, and the limit).
    pub fn site(&self) -> Site {
        Site {
            start: self.start.clone(),
            options: crawl::Options {
                user_agent: self.user_agent.clone(),
                respect_robots: self.respect_robots,
                limit: self.limit,
                ..crawl::Options::default()
            },
        }
    }

    /// The screenshots, out of the snapshot, for the visual check of a
    /// comparison (f0012), or `None` for a snapshot with no screenshots.
    #[cfg(feature = "visual")]
    pub(crate) fn take_screenshots(&mut self) -> Option<Taken> {
        self.screenshots.take()
    }

    /// The name of the screenshot files of the page at `url`, with no width
    /// and no extension, as the snapshot writes them: the name of the page
    /// file of `url` on `origin`.
    #[cfg(feature = "visual")]
    pub(crate) fn shot_name(url: &Url, origin: &Url) -> String {
        names::page_file(url, origin)
            .trim_end_matches(".json")
            .to_owned()
    }

    /// The crawl and the files, for a comparison.
    pub(super) fn into_parts(self) -> (Crawl, Files) {
        (self.crawl, self.files)
    }

    /// Checks, with no change, that [`Snapshot::write`] can write into
    /// `dir`: a new directory, an empty one, or a snapshot with only its own
    /// files. Call it before a long crawl.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Snapshot`] for a file, a symbolic link, a directory
    /// with other entries, and a `manifest.json` of an other tool.
    pub fn check_output(dir: &Path) -> Result<(), Error> {
        convert::check(dir).map_err(|reason| Error::Snapshot {
            path: dir.display().to_string(),
            reason,
        })
    }

    /// Writes the snapshot into the directory `dir`, which
    /// [`Snapshot::check_output`] accepts. The files go into a new directory
    /// next to `dir` first, which takes the place of `dir` only at the end.
    /// So an error leaves an old snapshot as it was.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Snapshot`] as [`Snapshot::check_output`] does, and
    /// when a file cannot be written.
    pub fn write(&self, dir: &Path) -> Result<(), Error> {
        convert::write(self, dir).map_err(|reason| Error::Snapshot {
            path: dir.display().to_string(),
            reason,
        })
    }

    /// The start URL, the time, and the number of requested URLs of the
    /// snapshot in `dir`, from its manifest only, for a message. A read of
    /// the manifest is fast, also for a large snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Snapshot`] when the manifest cannot be read or is not
    /// valid, and for an other schema version than [`SCHEMA_VERSION`].
    pub fn info(dir: &Path) -> Result<Info, Error> {
        let (start, created, pages) = convert::info(dir).map_err(|reason| Error::Snapshot {
            path: dir.display().to_string(),
            reason,
        })?;
        Ok(Info {
            start,
            created,
            pages,
        })
    }

    /// Reads the snapshot in the directory `dir`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Snapshot`] when a file cannot be read or is not
    /// valid, and for an other schema version than [`SCHEMA_VERSION`].
    pub fn read(dir: &Path) -> Result<Self, Error> {
        convert::read(dir).map_err(|reason| Error::Snapshot {
            path: dir.display().to_string(),
            reason,
        })
    }
}
