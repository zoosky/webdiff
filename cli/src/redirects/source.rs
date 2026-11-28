//! The list of old URLs of the `redirects` command (f0005).
//!
//! `--from` names the list by its form (see [`Source::of`]): a sitemap, a
//! site to crawl, or a text file with one URL on each line.

use std::collections::HashSet;
use std::path::PathBuf;

use regex::RegexSet;
use webdiff::inventory::{CrawledPage, Inventory, Normalizer};
use webdiff::reqwest::ClientBuilder;
use webdiff::url::Url;
use webdiff::utils::fetch_page_html_raw;

use crate::crawl::{self, shown};
use crate::guard;
use crate::options::Cli;

/// The largest number of sitemaps that a sitemap index can give.
const SITEMAP_LIMIT: usize = 50;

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
/// `/blog` and `/blog/`. `user` has the patterns of `--blacklist-url`, for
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
    normalizer: &Normalizer,
    user: &RegexSet,
) -> Result<Vec<Url>, String> {
    let urls = match source {
        Source::File(path) => from_file(path)?,
        Source::Sitemap(url) => from_sitemap(url, cli, user).await?,
        Source::Crawl(url) => from_crawl(url, cli).await?,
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
async fn from_crawl(start: &Url, cli: &Cli) -> Result<Vec<Url>, String> {
    let crawler = crawl::prepare(start.as_str(), cli)?;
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

/// The URLs of the sitemap at `url`. A sitemap index gives the URLs of its
/// sitemaps, for one level and at most [`SITEMAP_LIMIT`] sitemaps.
///
/// One client fetches each sitemap. Its guard has `url` as the start, the
/// URL that the user gave. A sitemap of an index is a URL of the site, so
/// the guard decides about it as about a redirect: a sitemap on an internal
/// service of an other host is an error.
async fn from_sitemap(url: &Url, cli: &Cli, user: &RegexSet) -> Result<Vec<Url>, String> {
    let builder = ClientBuilder::new()
        .danger_accept_invalid_certs(cli.accept_invalid_certs)
        .user_agent(concat!("webdiff/", env!("CARGO_PKG_VERSION")))
        .timeout(super::TIMEOUT);
    let (builder, guard) = guard::apply(builder, url, None, 10, guard::proxy_hosts(), user.clone());
    let client = builder
        .build()
        .map_err(|error| format!("The sitemap {} cannot be read: {error}.", shown(url)))?;
    guard.learn().await;

    let document = fetch_sitemap(&client, url).await?;
    if !document.contains("<sitemapindex") {
        return Ok(locations(&document));
    }
    let mut urls = Vec::new();
    for sitemap in locations(&document).into_iter().take(SITEMAP_LIMIT) {
        guard.check_redirect(&sitemap, 1).map_err(|reason| {
            format!(
                "The sitemap index {} lists {}, and the guard refuses it: {reason}.",
                shown(url),
                shown(&sitemap)
            )
        })?;
        let document = fetch_sitemap(&client, &sitemap).await?;
        urls.extend(locations(&document));
    }
    Ok(urls)
}

/// The text of the sitemap at `url`.
async fn fetch_sitemap(client: &webdiff::Client, url: &Url) -> Result<String, String> {
    let fail = |reason: String| format!("The sitemap {} cannot be read: {reason}.", shown(url));
    let page = fetch_page_html_raw(url.as_str(), client)
        .await
        .map_err(|error| fail(error.to_string()))?;
    let Some(content) = page.content else {
        return Err(fail(format!("HTTP {}", page.status_code)));
    };
    String::from_utf8(content.to_vec()).map_err(|_| fail("it is not UTF-8".to_owned()))
}

/// The URLs in the `<loc>` elements of a sitemap document.
///
/// The search reads the text, with no XML parser: the sitemap format has
/// no nested `<loc>`. It decodes the five entities of XML and a CDATA
/// section. A value that is not an `http` or `https` URL does not count.
fn locations(document: &str) -> Vec<Url> {
    let mut urls = Vec::new();
    let mut rest = document;
    while let Some(start) = rest.find("<loc>") {
        rest = &rest[start + "<loc>".len()..];
        let Some(end) = rest.find("</loc>") else {
            break;
        };
        let value = rest[..end].trim();
        let value = value
            .strip_prefix("<![CDATA[")
            .and_then(|inner| inner.strip_suffix("]]>"))
            .unwrap_or(value);
        let value = value
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&");
        if let Ok(url) = Url::parse(value.trim())
            && matches!(url.scheme(), "http" | "https")
        {
            urls.push(url);
        }
        rest = &rest[end..];
    }
    urls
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

    #[test]
    fn the_locations_of_a_sitemap_are_its_urls() {
        let document = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://www.old.example/</loc></url>
  <url><loc>
    https://www.old.example/a?x=1&amp;y=2
  </loc><lastmod>2024-01-01</lastmod></url>
  <url><loc><![CDATA[https://www.old.example/b]]></loc></url>
  <url><loc>mailto:a@example.com</loc></url>
  <url><loc>https://www.old.example/c
</urlset>"#;
        let urls: Vec<String> = locations(document).iter().map(Url::to_string).collect();
        assert_eq!(
            urls,
            [
                "https://www.old.example/",
                "https://www.old.example/a?x=1&y=2",
                "https://www.old.example/b"
            ]
        );
    }
}
