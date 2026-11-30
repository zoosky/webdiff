//! The list of old URLs of a redirect check (f0005).
//!
//! [`Source::of`] names the list by its form: a sitemap, a site to crawl, a
//! snapshot (with the feature `seo`), or a text file with one URL on each
//! line. A program can also give the URLs ([`Source::Urls`]).

use std::collections::HashSet;
use std::path::PathBuf;

use regex::RegexSet;
use url::Url;

use super::Notify;
use crate::Error;
use crate::crawl::credentials::{self, Access};
use crate::crawl::sitemap::{self, Fetch};
use crate::crawl::{self, Crawler, NotStarted};
use crate::inventory::{CrawledPage, Inventory, Normalizer};
use crate::utils::{shown, shown_text};

/// Where the old URLs come from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    /// A sitemap: an `http` or `https` URL that ends with `.xml`.
    Sitemap(Url),
    /// A site to crawl: an other `http` or `https` URL. The check uses each
    /// page of the crawl on the origin of the URL with a 2xx status.
    Crawl(Url),
    /// A text file with one URL on each line. An empty line and a line that
    /// starts with `#` do not count.
    File(PathBuf),
    /// The URLs, in their order.
    Urls(Vec<Url>),
    /// The directory of a snapshot of `webdiff snapshot` (f0013): `from` is
    /// `snapshot:DIR`. After the cutover, the old site is gone, so the check
    /// uses the pages of the snapshot on its origin with a 2xx status, as
    /// for [`Source::Crawl`], with no request to the old site. The patterns
    /// `exclude` and `include` of the options of the old site apply to them.
    /// The read needs the feature `seo`.
    Snapshot(PathBuf),
}

impl Source {
    /// The source that `from` names, by its form. `snapshot:DIR` is a
    /// snapshot, with the path as it is written, in each build. So a text
    /// file with a name that starts with `snapshot:` needs a path such as
    /// `./snapshot:urls.txt`. An other text that is not an `http` or `https`
    /// URL is a path, also a Windows path such as `C:\urls.txt`, which
    /// parses as a URL with the scheme `c`.
    pub fn of(from: &str) -> Self {
        if let Some(dir) = from.strip_prefix("snapshot:") {
            return Self::Snapshot(PathBuf::from(dir));
        }
        match Url::parse(from) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => {
                if url.path().to_ascii_lowercase().ends_with(".xml") {
                    Self::Sitemap(url)
                } else {
                    Self::Crawl(url)
                }
            }
            _ => Self::File(PathBuf::from(from)),
        }
    }

    /// The source for a message, with a hidden password.
    pub fn describe(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Sitemap(url) | Self::Crawl(url) => shown(url),
            Self::Urls(_) => "the list".to_owned(),
            Self::Snapshot(dir) => format!("snapshot:{}", dir.display()),
        }
    }

    /// The source as a noun phrase for a message, with a hidden password:
    /// `the source urls.txt`, or `the list`.
    fn phrase(&self) -> String {
        match self {
            Self::Urls(_) => self.describe(),
            _ => format!("the source {}", self.describe()),
        }
    }
}

/// The old URLs of `source`, in their order, each one time. `normalizer`
/// decides which URLs are the same. `old` has the options of the old site,
/// and `new` those of the new site, for a source on the origin of `host`,
/// the host of the check. A sitemap source applies the patterns of
/// `exclude` of its own options.
///
/// # Errors
///
/// Returns an error when the source cannot be read, when a line of a text
/// file is not an `http` or `https` URL, or when the source has no URL.
pub(super) async fn old_urls(
    source: &Source,
    old: &crawl::Options,
    new: &crawl::Options,
    host: &Url,
    normalizer: &Normalizer,
    notify: &Notify,
) -> Result<Vec<Url>, Error> {
    // The source is the old site, with its options. A source on the origin
    // of the host is the new site, with the options of the check.
    let options = |url: &Url| {
        if url.origin() == host.origin() {
            new
        } else {
            old
        }
    };
    let urls = match source {
        Source::File(path) => from_file(path).await?,
        Source::Urls(urls) => {
            // A list has the rule of a file: only http and https URLs.
            if let Some(url) = urls.iter().find(|url| !super::is_http(url)) {
                return Err(Error::NotHttp { url: shown(url) });
            }
            urls.clone()
        }
        Source::Sitemap(url) => {
            let options = options(url);
            let (_, basic) = credentials::split(url.as_str());
            let mut access = Access::new(&options.headers, &options.cookies, basic)
                .map_err(|error| super::not_started(error.into()))?;
            // The URL of the sitemap has the credentials, and reqwest sends
            // them. The header is for the check of the conflict.
            if url.password().is_some() || !url.username().is_empty() {
                access.private.remove(reqwest::header::AUTHORIZATION);
            }
            // The guard of the reader refuses the redirects to the URLs of the
            // patterns of the site of the sitemap, for example of
            // `sites.old.crawl.exclude` of the project file of the CLI.
            let exclude = RegexSet::new(&options.exclude)
                .map_err(|error| super::not_started(NotStarted::Exclude(error)))?;
            let fetch = Fetch::of(options, access);
            sitemap::urls(url, url, &fetch, &exclude).await?
        }
        Source::Crawl(url) => from_crawl(url, options(url), notify).await?,
        Source::Snapshot(dir) => from_snapshot(dir, old).await?,
    };
    let mut seen = HashSet::new();
    let unique: Vec<Url> = urls
        .into_iter()
        .filter(|url| seen.insert(normalizer.key(url)))
        .collect();
    if unique.is_empty() {
        return Err(Error::NoOldUrl {
            from: source.phrase(),
        });
    }
    Ok(unique)
}

/// The URLs of a text file: one URL on each line. An empty line and a line
/// that starts with `#` do not count.
async fn from_file(path: &PathBuf) -> Result<Vec<Url>, Error> {
    let text = tokio::fs::read_to_string(path)
        .await
        .map_err(|source| Error::UrlFile {
            path: path.display().to_string(),
            source,
        })?;
    // An editor on Windows can write a byte order mark before the text.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut urls = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let url = Url::parse(line)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
            .ok_or_else(|| Error::UrlLine {
                path: path.display().to_string(),
                line: index + 1,
                text: shown_text(line),
            })?;
        urls.push(url);
    }
    Ok(urls)
}

/// The old URLs of the snapshot in `dir`: its pages on its origin with a
/// 2xx status, with the patterns `exclude` and `include` of `options`, as a
/// crawl has them. The read runs on a thread for blocking work, because a
/// large snapshot has many files.
///
/// # Errors
///
/// Returns [`Error::Snapshot`] for an empty directory name, when the
/// snapshot cannot be read, and with no feature `seo`.
#[cfg_attr(not(feature = "seo"), allow(clippy::unused_async, unused_variables))]
async fn from_snapshot(dir: &std::path::Path, options: &crawl::Options) -> Result<Vec<Url>, Error> {
    let fail = |reason: String| Error::Snapshot {
        path: dir.display().to_string(),
        reason,
    };
    if dir.as_os_str().is_empty() {
        return Err(fail(
            "`snapshot:` needs the directory of the snapshot, for example snapshot:./old"
                .to_owned(),
        ));
    }
    #[cfg(feature = "seo")]
    {
        let owned = dir.to_path_buf();
        let snapshot =
            tokio::task::spawn_blocking(move || crate::site::snapshot::Snapshot::read(&owned))
                .await
                .map_err(|error| fail(error.to_string()))??;
        let start = snapshot.start().clone();
        let exclude = RegexSet::new(&options.exclude)
            .map_err(|error| super::not_started(NotStarted::Exclude(error)))?;
        let include = RegexSet::new(&options.include)
            .map_err(|error| super::not_started(NotStarted::Include(error)))?;
        Ok(snapshot
            .found_pages()
            .into_iter()
            .filter(|url| !exclude.is_match(url.as_str()))
            .filter(|url| {
                options.include.is_empty() || include.is_match(url.as_str()) || *url == start
            })
            .collect())
    }
    #[cfg(not(feature = "seo"))]
    Err(fail(
        "this build of webdiff has no feature seo, which reads a snapshot".to_owned(),
    ))
}

/// The pages of a crawl of `start`: the pages on its origin with a success
/// status.
///
/// # Errors
///
/// Returns [`Error::NotStarted`] when the crawl cannot start, and
/// [`Error::NoPage`] when it finds no such page.
async fn from_crawl(
    start: &Url,
    options: &crawl::Options,
    notify: &Notify,
) -> Result<Vec<Url>, Error> {
    let notify = notify.clone();
    let crawl = Crawler::new(start.as_str(), options)?
        .on_notice(move |notice| notify.send(notice))
        .run()
        .await;
    let reason = crawl.failure_reason();
    let (not_started, hint) = (crawl.not_started, crawl.hint);
    let inventory = Inventory::new(start, crawl.pages);
    let pages: Vec<Url> = inventory
        .pages()
        .iter()
        .filter(|page| page.is_success())
        .map(CrawledPage::location)
        .cloned()
        .collect();
    if !pages.is_empty() {
        return Ok(pages);
    }
    let url = shown(start);
    Err(match not_started {
        Some(reason) => Error::NotStarted { url, reason },
        None => Error::NoPage { url, reason, hint },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_names_the_source() {
        let url = |text: &str| Url::parse(text).unwrap();
        assert_eq!(
            Source::of("https://www.old.example/sitemap.xml"),
            Source::Sitemap(url("https://www.old.example/sitemap.xml"))
        );
        assert_eq!(
            Source::of("https://www.old.example/SITEMAP-de.XML"),
            Source::Sitemap(url("https://www.old.example/SITEMAP-de.XML"))
        );
        assert_eq!(
            Source::of("https://www.old.example/"),
            Source::Crawl(url("https://www.old.example/"))
        );
        assert_eq!(Source::of("urls.txt"), Source::File("urls.txt".into()));
        // The path of a snapshot stays as it is written (f0013).
        assert_eq!(
            Source::of("snapshot:./old #1"),
            Source::Snapshot("./old #1".into())
        );
        assert_eq!(
            Source::of(r"C:\lists\urls.txt"),
            Source::File(r"C:\lists\urls.txt".into())
        );
        assert_eq!(
            Source::of("ftp://old.example/urls.txt"),
            Source::File("ftp://old.example/urls.txt".into())
        );
    }
}
