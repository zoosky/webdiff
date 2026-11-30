//! The reader of a sitemap and of `robots.txt`, with the guard of the crawl:
//! the URLs of `sitemap.xml`, for the source of `webdiff redirects --from`
//! (f0005), for [`Options::from_sitemap`] (f0008), and for the comparison of
//! the files of two sites (f0023).
//!
//! # Example
//!
//! ```no_run
//! use webdiff::crawl::Options;
//! use webdiff::crawl::credentials::Access;
//! use webdiff::crawl::sitemap::{self, Fetch};
//! use webdiff::url::Url;
//!
//! # async fn run() -> webdiff::Result<()> {
//! let start = Url::parse("https://www.example.com/").unwrap();
//! let url = start.join("/sitemap.xml").unwrap();
//! let fetch = Fetch::of(&Options::default(), Access::default());
//! let urls = sitemap::urls(&url, &start, &fetch, &webdiff::regex::RegexSet::empty()).await?;
//! println!("{} URLs", urls.len());
//! # Ok(())
//! # }
//! ```

use regex::RegexSet;
use reqwest::ClientBuilder;
use url::Url;

use super::credentials::{Access, with_credentials_of};
use super::{Options, Resolve, guard};
use crate::Error;
use crate::utils::{DEFAULT_TIMEOUT, fetch_page_html_raw, shown};

/// The settings of the client of the sitemap reader: the options of the
/// requests.
#[derive(Clone, Debug)]
pub struct Fetch {
    /// True to accept a TLS certificate that is not valid.
    pub accept_invalid_certs: bool,
    /// The `User-Agent` header.
    pub user_agent: String,
    /// The headers of each request.
    pub access: Access,
    /// The addresses that replace the DNS answers of their hosts.
    pub resolve: Vec<Resolve>,
}

impl Fetch {
    /// The settings of `options`, with the headers of `access`.
    pub fn of(options: &Options, access: Access) -> Self {
        Self {
            accept_invalid_certs: options.accept_invalid_certs,
            user_agent: options.user_agent.clone(),
            access,
            resolve: options.resolve.clone(),
        }
    }
}

/// The largest number of sitemaps that a sitemap index can give.
pub const SITEMAP_LIMIT: usize = 50;

/// The URLs of the sitemap at `url`. A sitemap index gives the URLs of its
/// sitemaps, for one level and at most [`SITEMAP_LIMIT`] sitemaps.
///
/// One client fetches each sitemap. Its guard has `start` as the start: the
/// URL that the user gave, which the guard trusts. `url` is the same URL, or
/// a URL on an other origin, for example the origin where the start page of
/// a crawl landed. The guard decides about such a `url` as about a
/// redirect, so it gets no trust of its own. A sitemap of an index is a URL
/// of the site, and the guard decides about it in the same way. So a sitemap
/// on an internal service of an other host is an error. `user` has the
/// patterns of [`Options::exclude`]: the guard refuses a redirect to a URL
/// that matches one.
///
/// # Errors
///
/// Returns [`Error::Sitemap`] when the guard refuses `url` or a sitemap of
/// the index, when a request fails, or for a status other than 2xx.
pub async fn urls(
    url: &Url,
    start: &Url,
    fetch: &Fetch,
    user: &RegexSet,
) -> Result<Vec<Url>, Error> {
    match listing(url, start, fetch, user).await? {
        Listing::Urls(urls) => Ok(urls),
        Listing::NotFound(status) => Err(Error::Sitemap {
            url: shown(url),
            reason: format!("HTTP {status}"),
        }),
    }
}

/// The URLs of a sitemap, or the 4xx status of a site with no sitemap.
pub enum Listing {
    /// The URLs of the sitemap, and of the sitemaps of an index.
    Urls(Vec<Url>),
    /// The 4xx status of the sitemap: the site has none.
    NotFound(u16),
}

/// [`urls`], with a site that has no sitemap as [`Listing::NotFound`] (f0023).
///
/// # Errors
///
/// The errors of [`urls`], except a 4xx status of the sitemap at `url`.
pub async fn listing(
    url: &Url,
    start: &Url,
    fetch: &Fetch,
    user: &RegexSet,
) -> Result<Listing, Error> {
    let fail = |reason: String| Error::Sitemap {
        url: shown(url),
        reason,
    };
    let (client, guard) = client(url, start, fetch, user, true).await.map_err(&fail)?;
    let document = match file_with(&client, url).await.map_err(&fail)? {
        File::Text(text) => text,
        File::NotFound(status) => return Ok(Listing::NotFound(status)),
        File::Unavailable(status) => return Err(fail(format!("HTTP {status}"))),
    };
    if !document.contains("<sitemapindex") {
        return Ok(Listing::Urls(locations(&document)));
    }
    let mut urls = Vec::new();
    for mut sitemap in locations(&document).into_iter().take(SITEMAP_LIMIT) {
        // A sitemap of the index on the origin of `url` gets its
        // credentials, for a staging site behind Basic Auth.
        if sitemap.origin() == url.origin() {
            with_credentials_of(&mut sitemap, url);
        }
        guard.check_redirect(&sitemap, 1).map_err(|reason| {
            fail(format!(
                "the index lists {}, and the guard refuses it: {reason}",
                shown(&sitemap)
            ))
        })?;
        let document = fetch_sitemap(&client, &sitemap).await?;
        urls.extend(locations(&document));
    }
    Ok(Listing::Urls(urls))
}

/// A file of a site: its text, or the 4xx status of a site that has none.
pub enum File {
    /// The text of the file.
    Text(String),
    /// The 4xx status: the site has no such file.
    NotFound(u16),
    /// The 5xx status: the file is not available now.
    Unavailable(u16),
}

/// The text of the `robots.txt` at `url` (f0023), with the client and the
/// guard of [`urls`]. A 4xx status means no file: RFC 9309 then allows each
/// path. A 5xx status gives [`File::Unavailable`]: RFC 9309 then takes a
/// complete disallow.
///
/// # Errors
///
/// Returns [`Error::RobotsTxt`] when the guard refuses `url`, when the
/// request fails, or for a status other than 2xx, 4xx, and 5xx.
pub async fn robots(url: &Url, start: &Url, fetch: &Fetch, user: &RegexSet) -> Result<File, Error> {
    let fail = |reason: String| Error::RobotsTxt {
        url: shown(url),
        reason,
    };
    let (client, _guard) = client(url, start, fetch, user, true).await.map_err(&fail)?;
    file_with(&client, url).await.map_err(&fail)
}

/// The text of the file at `url`, or its 4xx or 5xx status. A byte that is
/// not UTF-8 gives the replacement character.
///
/// # Errors
///
/// Returns the reason when the request fails, or for an other status.
async fn file_with(client: &crate::Client, url: &Url) -> Result<File, String> {
    // The report has the cause, for example a timeout.
    let page = fetch_page_html_raw(url.as_str(), client)
        .await
        .map_err(|error| error.report())?;
    match (page.status_code.as_u16(), page.content) {
        (200..=299, Some(content)) => {
            Ok(File::Text(String::from_utf8_lossy(&content).into_owned()))
        }
        (status @ 400..=499, _) => Ok(File::NotFound(status)),
        (status @ 500..=599, _) => Ok(File::Unavailable(status)),
        (status, _) => Err(format!("HTTP {status}")),
    }
}

/// The client of the reader of a file of the site at `start`, with its
/// guard. `start` is the URL that the user gave, which the guard trusts.
/// `url`, the file, on an other origin passes the check of the guard as a
/// redirect. With `follow`, the client follows the redirects that the guard
/// permits. Without it, the client follows none, and the caller asks
/// [`guard::Guard::check_redirect`] about each step (f0011).
///
/// # Errors
///
/// Returns the reason when the client cannot be built, or when the guard
/// refuses `url`.
pub(crate) async fn client(
    url: &Url,
    start: &Url,
    fetch: &Fetch,
    user: &RegexSet,
    follow: bool,
) -> Result<(crate::Client, guard::Guard), String> {
    let builder = ClientBuilder::new()
        .danger_accept_invalid_certs(fetch.accept_invalid_certs)
        .user_agent(&fetch.user_agent)
        .default_headers(fetch.access.all())
        .timeout(DEFAULT_TIMEOUT);
    let (builder, guard) = guard::apply(
        builder,
        start,
        None,
        10,
        guard::proxy_hosts(),
        user.clone(),
        &fetch.resolve,
    );
    // A credential header goes only to the origin of the start URL. So the
    // guard refuses a file and a redirect on an other origin.
    if fetch.access.has_credentials() {
        guard.with_credentials();
    }
    let builder = if follow {
        builder
    } else {
        builder.redirect(reqwest::redirect::Policy::none())
    };
    let client = builder.build().map_err(|error| error.to_string())?;
    guard.learn().await;
    if url.origin() != start.origin() {
        guard.check_redirect(url, 1).map_err(|reason| {
            format!(
                "it is not on the origin {} of the start URL, and the guard refuses it: {reason}",
                start.origin().ascii_serialization()
            )
        })?;
    }
    Ok((client, guard))
}

/// The text of the sitemap at `url`.
async fn fetch_sitemap(client: &crate::Client, url: &Url) -> Result<String, Error> {
    let fail = |reason: String| Error::Sitemap {
        url: shown(url),
        reason,
    };
    let page = fetch_page_html_raw(url.as_str(), client)
        .await
        .map_err(|error| fail(error.report()))?;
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

    #[tokio::test]
    async fn a_credential_header_keeps_the_reader_on_the_start_origin() {
        // Two public origins. Without credentials, the guard permits the
        // sitemap. With a cookie, it refuses it before a request.
        let start = Url::parse("http://93.184.215.14/").unwrap();
        let url = Url::parse("http://93.184.215.15/sitemap.xml").unwrap();
        let mut access = Access::default();
        access.private.insert(
            crate::reqwest::header::COOKIE,
            crate::reqwest::header::HeaderValue::from_static("session=abc"),
        );
        let fetch = Fetch {
            accept_invalid_certs: false,
            user_agent: "webdiff-test".to_owned(),
            access,
            resolve: Vec::new(),
        };

        let error = urls(&url, &start, &fetch, &RegexSet::empty())
            .await
            .unwrap_err()
            .to_string();

        assert!(error.contains("does not leave its origin"), "{error}");
    }

    #[tokio::test]
    async fn a_sitemap_on_an_other_origin_gets_no_trust_of_the_start() {
        // A public start URL, and a sitemap on an internal address, for
        // example after a redirect of the start page. The guard refuses the
        // sitemap before a request.
        let start = Url::parse("http://93.184.215.14/").unwrap();
        let url = Url::parse("http://127.0.0.1:9/sitemap.xml").unwrap();

        let fetch = Fetch {
            accept_invalid_certs: false,
            user_agent: "webdiff-test".to_owned(),
            access: Access::default(),
            resolve: Vec::new(),
        };
        let error = urls(&url, &start, &fetch, &RegexSet::empty())
            .await
            .unwrap_err()
            .to_string();

        assert!(error.contains("the guard refuses it"), "{error}");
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
