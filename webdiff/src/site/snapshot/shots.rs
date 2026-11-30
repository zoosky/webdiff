//! The screenshots of a snapshot (f0012): a full-page screenshot of each
//! found page at each width, in headless Chrome. A later check of the site
//! compares its screenshots with them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::StreamExt;
use url::Url;

use super::convert::SCREENSHOTS;
use super::disk;
use super::record::{ScreenshotsRecord, ShotRecord};
use crate::Error;
use crate::crawl::credentials;
use crate::inventory::CrawledPage;
use crate::site::{Notice, Notify, Site};
use crate::utils::shown;
use crate::visual::{self, Browser};

/// The default number of pages with screenshots.
pub const DEFAULT_LIMIT: usize = 100;

/// The default number of pages that get their screenshots at the same
/// time.
pub const DEFAULT_PARALLEL: usize = 4;

/// The settings of the screenshots of a snapshot
/// ([`Take::with_screenshots`](super::Take::with_screenshots)).
#[derive(Clone, Debug)]
pub struct Screenshots {
    /// The settings of Chrome: the widths, the hidden elements, the
    /// executable, the sandbox, and the timeout. The snapshot adds the
    /// access of the site from its crawl options: the headers, the cookies,
    /// the credentials of the start URL, the mappings of hosts, and the
    /// acceptance of an invalid certificate.
    pub options: visual::Options,
    /// The most pages with screenshots: the first HTML pages with a 2xx
    /// status, sorted by URL. The default is [`DEFAULT_LIMIT`].
    pub limit: usize,
    /// The pages that get their screenshots at the same time. The default
    /// is [`DEFAULT_PARALLEL`].
    pub parallel: usize,
}

impl Default for Screenshots {
    fn default() -> Self {
        Self {
            options: visual::Options::default(),
            limit: DEFAULT_LIMIT,
            parallel: DEFAULT_PARALLEL,
        }
    }
}

/// One screenshot of a snapshot
/// ([`Snapshot::screenshots`](super::Snapshot::screenshots)).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Shot {
    /// The URL of the page, with no credentials.
    pub url: Url,
    /// The viewport width, in CSS pixels.
    pub width: u32,
    /// The reason when the screenshot failed, else `None`.
    pub error: Option<String>,
}

/// The settings of the screenshots of a snapshot. A later check of the site
/// takes its screenshots with the same settings.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScreenshotSettings {
    /// The viewport widths, in CSS pixels.
    pub widths: Vec<u32>,
    /// The CSS selectors of the hidden elements.
    pub hide: Vec<String>,
}

/// The screenshots of a snapshot, and the place of their files.
pub(super) struct Taken {
    pub settings: ScreenshotSettings,
    /// Each screenshot, sorted by URL and width.
    pub shots: Vec<Shot>,
    /// The directory of the files: a temporary directory for a new
    /// snapshot, or the directory `screenshots` of a read snapshot.
    dir: PathBuf,
    /// The file of each screenshot in `dir`, by URL and width.
    files: HashMap<(String, u32), String>,
    /// The temporary directory of a new snapshot. Its drop removes it.
    _temp: Option<tempfile::TempDir>,
}

impl Taken {
    /// The PNG of the screenshot of `url` at `width`, or `None` when the
    /// snapshot has no such screenshot.
    pub(super) fn png(&self, url: &Url, width: u32) -> Option<Result<Vec<u8>, Error>> {
        let file = self.files.get(&(url.to_string(), width))?;
        Some(
            disk::read_bytes(&self.dir.join(file)).map_err(|reason| Error::Snapshot {
                path: self.dir.display().to_string(),
                reason,
            }),
        )
    }

    /// The screenshots of the snapshot in `dir`, from `record`.
    pub(super) fn read(dir: &Path, record: ScreenshotsRecord) -> Result<Self, String> {
        let shots_dir = dir.join(SCREENSHOTS);
        if record.shots.iter().any(|shot| shot.file.is_some()) {
            // A link in place of the directory would read files outside the
            // snapshot.
            match fs::symlink_metadata(&shots_dir) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err(format!("{SCREENSHOTS} is not a directory")),
                Err(error) => return Err(format!("{SCREENSHOTS}: {error}")),
            }
        }
        let mut files = HashMap::new();
        let mut shots = Vec::new();
        for shot in record.shots {
            let url = Url::parse(&shot.url)
                .map_err(|error| format!("the URL `{}` is not valid: {error}", shot.url))?;
            if let Some(file) = &shot.file {
                files.insert(
                    (url.to_string(), shot.width),
                    disk::plain_name(file)?.to_owned(),
                );
            }
            let error = match (&shot.file, shot.error) {
                (None, None) => Some("the snapshot has no file of it".to_owned()),
                (_, error) => error,
            };
            shots.push(Shot {
                url,
                width: shot.width,
                error,
            });
        }
        Ok(Self {
            settings: ScreenshotSettings {
                widths: record.widths,
                hide: record.hide,
            },
            shots,
            dir: shots_dir,
            files,
            _temp: None,
        })
    }

    /// Writes the files of the screenshots into the directory `SCREENSHOTS`
    /// of the new snapshot `dir`, and gives their record. The name of a file
    /// is the name of the file of its page, with the width:
    /// `de-produkte_9e2b5f4a3c1d7e60_375.png`. `page_files` gives the file
    /// of each page by its URL.
    pub(super) fn write(
        &self,
        dir: &Path,
        page_files: &HashMap<String, String>,
    ) -> Result<ScreenshotsRecord, String> {
        let target = dir.join(SCREENSHOTS);
        let mut records = Vec::new();
        for (index, shot) in self.shots.iter().enumerate() {
            let key = (shot.url.to_string(), shot.width);
            let Some(source) = self.files.get(&key) else {
                records.push(ShotRecord {
                    url: key.0,
                    width: shot.width,
                    file: None,
                    error: shot.error.clone(),
                });
                continue;
            };
            if records
                .iter()
                .all(|record: &ShotRecord| record.file.is_none())
            {
                fs::create_dir_all(&target)
                    .map_err(|error| format!("{}: {error}", target.display()))?;
            }
            let stem = page_files.get(&key.0).map_or_else(
                || format!("page-{index}"),
                |file| file.trim_end_matches(".json").to_owned(),
            );
            let name = format!("{stem}_{}.png", shot.width);
            let bytes = disk::read_bytes(&self.dir.join(source))?;
            disk::write_new(&target.join(&name), &bytes)?;
            records.push(ShotRecord {
                url: key.0,
                width: shot.width,
                file: Some(name),
                error: None,
            });
        }
        Ok(ScreenshotsRecord {
            widths: self.settings.widths.clone(),
            hide: self.settings.hide.clone(),
            shots: records,
        })
    }
}

/// The options of Chrome for the screenshots of `site`: `options`, with the
/// access of the site from its crawl options. As in the crawl, a credential
/// goes only to the origin of each page.
pub(super) fn browser_options(site: &Site, options: &visual::Options) -> visual::Options {
    let mut options = options.clone();
    let (_, basic) = credentials::split(site.start.as_str());
    if let Some(value) = basic.as_ref().and_then(|value| value.to_str().ok()) {
        options
            .headers
            .push(("Authorization".to_owned(), value.to_owned()));
    }
    for header in &site.options.headers {
        if let Ok(value) = header.value.to_str() {
            options
                .headers
                .push((header.name.as_str().to_owned(), value.to_owned()));
        }
    }
    if !site.options.cookies.is_empty() {
        options
            .headers
            .push(("Cookie".to_owned(), site.options.cookies.join("; ")));
    }
    for entry in &site.options.resolve {
        if let Some(address) = entry.addresses.first() {
            options.resolve.push((entry.host.clone(), *address));
        }
    }
    options.accept_invalid_certs |= site.options.accept_invalid_certs;
    options
}

/// True for a page that Chrome shows as a web page: an HTML content type,
/// or none.
pub(super) fn is_html(page: &CrawledPage) -> bool {
    page.content_type.as_deref().is_none_or(|kind| {
        let kind = kind
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        kind == "text/html" || kind == "application/xhtml+xml"
    })
}

/// Takes the screenshots of the first `settings.limit` of `pages` with
/// `browser`, at each width of the browser. A failed screenshot gives a
/// notice, and its [`Shot`] has the reason.
///
/// # Errors
///
/// Returns [`Error::Visual`] when the temporary directory of the files
/// cannot be made.
pub(super) async fn take(
    browser: &Browser,
    pages: Vec<Url>,
    settings: &Screenshots,
    notify: &Notify,
) -> Result<Taken, Error> {
    let temp = tempfile::Builder::new()
        .prefix("webdiff-screenshots-")
        .tempdir()
        .map_err(|error| Error::Visual {
            reason: format!("no directory for the screenshots: {error}"),
        })?;
    let dir = temp.path().to_path_buf();
    let widths = browser.options().widths.clone();
    let pages: Vec<Url> = pages.into_iter().take(settings.limit).map(bare).collect();
    let total = pages.len();
    let done = AtomicUsize::new(0);
    let results: Vec<Vec<(Shot, Option<String>)>> =
        futures_util::stream::iter(pages.into_iter().enumerate())
            .map(|(index, url)| {
                let (widths, dir, done) = (&widths, &dir, &done);
                async move {
                    let mut shots = Vec::new();
                    for &width in widths {
                        let file = format!("{index}-{width}.png");
                        let result = match browser.screenshot(&url, width).await {
                            Ok(png) => disk::write_new(&dir.join(&file), &png),
                            Err(error) => Err(reason(error, &url)),
                        };
                        let (error, file) = match result {
                            Ok(()) => (None, Some(file)),
                            Err(reason) => {
                                notify.send(Notice::ScreenshotFailed {
                                    url: shown(&url),
                                    width,
                                    reason: reason.clone(),
                                });
                                (Some(reason), None)
                            }
                        };
                        let shot = Shot {
                            url: url.clone(),
                            width,
                            error,
                        };
                        shots.push((shot, file));
                    }
                    let done = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if done % 10 == 0 || done == total {
                        notify.send(Notice::ScreenshotProgress { done, total });
                    }
                    shots
                }
            })
            .buffer_unordered(settings.parallel.max(1))
            .collect()
            .await;
    let mut results: Vec<(Shot, Option<String>)> = results.into_iter().flatten().collect();
    results.sort_by(|(a, _), (b, _)| (a.url.as_str(), a.width).cmp(&(b.url.as_str(), b.width)));
    let mut files = HashMap::new();
    let mut shots = Vec::new();
    for (shot, file) in results {
        if let Some(file) = file {
            files.insert((shot.url.to_string(), shot.width), file);
        }
        shots.push(shot);
    }
    Ok(Taken {
        settings: ScreenshotSettings {
            widths,
            hide: browser.options().hide.clone(),
        },
        shots,
        dir,
        files,
        _temp: Some(temp),
    })
}

/// The reason of a failed screenshot of `url`, with no repeat of the URL.
fn reason(error: Error, url: &Url) -> String {
    match error {
        Error::Visual { reason } => {
            let prefix = format!("the screenshot of {}: ", shown(url));
            reason
                .strip_prefix(&prefix)
                .map_or_else(|| reason.clone(), str::to_owned)
        }
        other => other.to_string(),
    }
}

/// `url` with no user name and no password: Chrome gets the credentials as
/// a header, only for the origin of the page.
fn bare(mut url: Url) -> Url {
    // These calls fail only for a URL that cannot have credentials.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(content_type: Option<&str>) -> CrawledPage {
        CrawledPage {
            url: Url::parse("https://www.example.com/").unwrap(),
            status: 200,
            redirect: None,
            content_type: content_type.map(str::to_owned),
        }
    }

    #[test]
    fn only_an_html_page_gets_a_screenshot() {
        assert!(is_html(&page(Some("text/html; charset=utf-8"))));
        assert!(is_html(&page(Some("Application/XHTML+XML"))));
        assert!(is_html(&page(None)));
        assert!(!is_html(&page(Some("application/pdf"))));
        assert!(!is_html(&page(Some("image/png"))));
    }

    #[test]
    fn the_reason_does_not_repeat_the_url() {
        let url = Url::parse("https://www.example.com/a").unwrap();
        let error = Error::Visual {
            reason: "the screenshot of https://www.example.com/a: the page answers with the HTTP status 404".to_owned(),
        };
        assert_eq!(
            reason(error, &url),
            "the page answers with the HTTP status 404"
        );
    }

    #[test]
    fn chrome_gets_the_access_of_the_site() {
        let mut site = Site::new(Url::parse("https://review:secret@staging.example/").unwrap());
        site.options.cookies = vec!["a=1".to_owned(), "b=2".to_owned()];
        site.options.accept_invalid_certs = true;
        site.options.resolve = vec![crate::crawl::Resolve {
            host: "staging.example".to_owned(),
            port: 443,
            addresses: vec!["192.0.2.10".parse().unwrap()],
        }];

        let options = browser_options(&site, &visual::Options::default());

        assert_eq!(
            options.headers,
            [
                (
                    "Authorization".to_owned(),
                    "Basic cmV2aWV3OnNlY3JldA==".to_owned()
                ),
                ("Cookie".to_owned(), "a=1; b=2".to_owned()),
            ]
        );
        assert_eq!(
            options.resolve,
            [("staging.example".to_owned(), "192.0.2.10".parse().unwrap())]
        );
        assert!(options.accept_invalid_certs);
    }
}
