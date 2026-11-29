//! The list of old URLs of the `redirects` command (f0005).
//!
//! `--from` names the list by its form (see [`Source::of`]): a sitemap, a
//! site to crawl, or a text file with one URL on each line.

use std::collections::HashSet;
use std::path::PathBuf;

use regex::RegexSet;
use webdiff::inventory::{CrawledPage, Inventory, Normalizer};
use webdiff::url::Url;

use crate::crawl::{self, shown};
use crate::options::Cli;

/// Where the old URLs come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A sitemap: an `http` or `https` URL that ends with `.xml`.
    Sitemap(Url),
    /// A site to crawl: an other `http` or `https` URL.
    Crawl(Url),
    /// A text file with one URL on each line.
    File(PathBuf),
}

impl Source {
    /// The source that `from` names, by its form. A text that is not an
    /// `http` or `https` URL is a path, also a Windows path such as
    /// `C:\urls.txt`, which parses as a URL with the scheme `c`.
    pub fn of(from: &str) -> Self {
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
}

/// The old URLs of `source`, in their order, each one time. `normalizer`
/// decides which URLs are the same, so `--strict-trailing-slash` keeps
/// `/blog` and `/blog/`. `host` is the host of the check: only a source on
/// its origin gets the credential headers and the cookies. `user` has the
/// patterns of `--exclude`, for
/// the fetch of a sitemap.
///
/// # Errors
///
/// Returns a message for the user when the source cannot be read, when a
/// line of a text file is not an `http` or `https` URL, or when the source
/// has no URL.
pub async fn old_urls(
    source: &Source,
    cli: &Cli,
    host: &Url,
    normalizer: &Normalizer,
    user: &RegexSet,
) -> Result<Vec<Url>, String> {
    let urls = match source {
        Source::File(path) => from_file(path)?,
        Source::Sitemap(url) => {
            // The credential headers and the cookies are for --host. A
            // sitemap on an other origin gets only the other headers.
            let access = if url.origin() == host.origin() {
                let (_, basic) = crate::crawl::credentials::split(url.as_str());
                let mut access = crate::crawl::credentials::access(cli, basic)
                    .map_err(|reason| format!("The redirect check cannot start: {reason}."))?;
                // The URL of the sitemap has the credentials, and reqwest
                // sends them. The header is for the check of the conflict.
                if url.password().is_some() || !url.username().is_empty() {
                    access
                        .private
                        .remove(webdiff::reqwest::header::AUTHORIZATION);
                }
                access
            } else {
                crate::crawl::credentials::access_public(cli, None)
            };
            crate::sitemap::urls(url, url, &crate::sitemap::Fetch::of(cli, access), user).await?
        }
        Source::Crawl(url) => from_crawl(url, cli, host).await?,
    };
    let mut seen = HashSet::new();
    let unique: Vec<Url> = urls
        .into_iter()
        .filter(|url| seen.insert(normalizer.key(url)))
        .collect();
    if unique.is_empty() {
        return Err(format!("The source {} has no URL.", describe(source)));
    }
    Ok(unique)
}

/// The source for a message, with a hidden password.
pub fn describe(source: &Source) -> String {
    match source {
        Source::File(path) => path.display().to_string(),
        Source::Sitemap(url) | Source::Crawl(url) => shown(url),
    }
}

/// The URLs of a text file: one URL on each line. An empty line and a line
/// that starts with `#` do not count.
fn from_file(path: &PathBuf) -> Result<Vec<Url>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("The file {} cannot be read: {error}.", path.display()))?;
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
            .ok_or_else(|| {
                format!(
                    "Line {} of {} is not an http or https URL: {}",
                    index + 1,
                    path.display(),
                    crawl::shown_text(line)
                )
            })?;
        urls.push(url);
    }
    Ok(urls)
}

/// The pages of a crawl of `start`: the pages on its origin with a success
/// status.
async fn from_crawl(start: &Url, cli: &Cli, host: &Url) -> Result<Vec<Url>, String> {
    let crawler = crawl::prepare_source(start.as_str(), cli, host)?;
    let crawl = crawl::crawl(crawler).await;
    let message = crawl.failure_message(&shown(start));
    let inventory = Inventory::new(start, crawl.pages);
    let pages: Vec<Url> = inventory
        .pages()
        .iter()
        .filter(|page| page.is_success())
        .map(CrawledPage::location)
        .cloned()
        .collect();
    if pages.is_empty() {
        return Err(message);
    }
    Ok(pages)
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
