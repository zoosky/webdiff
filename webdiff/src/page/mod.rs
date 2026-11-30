//! The comparison of two single pages (f0020): `webdiff page A B`.
//!
//! [`PageCheck`] fetches the two pages, with no crawl of their sites, and
//! compares them:
//!
//! - the HTTP status of the final response,
//! - the redirect: a difference when only one page redirects,
//! - the SEO metadata (f0009, [`seo::compare`]),
//! - the main text (f0010, [`content::compare`](crate::content::compare)),
//!   with the feature `content`.
//!
//! Each page gets the access of its [`Site`]: its headers, its cookies, the
//! credentials of its URL, its mappings of hosts, and the guard of the
//! crawl. [`PageReport`] gives the result as text or as JSON.
//!
//! # Example
//!
//! ```no_run
//! use webdiff::page::PageCheck;
//! use webdiff::site::Site;
//! use webdiff::url::Url;
//!
//! # async fn run() -> webdiff::Result<()> {
//! let old = Site::new(Url::parse("https://www.old.example/about.html").unwrap());
//! let new = Site::new(Url::parse("https://www.new.example/about.html").unwrap());
//! let report = PageCheck::new(old, new).run().await?;
//! print!("{}", report.text());
//! # Ok(())
//! # }
//! ```

mod report;

use url::Url;

pub use report::{Fetched, PageReport};

use crate::Error;
use crate::crawl::credentials::{self, Access};
use crate::crawl::sitemap::{self, Fetch};
use crate::inventory::Normalizer;
use crate::regex::RegexSet;
use crate::seo::{self, Metadata};
use crate::site::Site;
use crate::utils::{Limits, fetch_page_html_raw_with, shown, shown_text};

/// A comparison of two pages that is ready to start.
pub struct PageCheck {
    old: Site,
    new: Site,
    #[cfg(feature = "content")]
    selectors: (crate::content::Selectors, crate::content::Selectors),
    #[cfg(feature = "content")]
    threshold: f64,
}

impl PageCheck {
    /// The comparison of the page at the start URL of `old` with the page
    /// at the start URL of `new`. Each page gets the options of its site.
    pub fn new(old: Site, new: Site) -> Self {
        Self {
            old,
            new,
            #[cfg(feature = "content")]
            selectors: Default::default(),
            #[cfg(feature = "content")]
            threshold: crate::site::content::DEFAULT_THRESHOLD,
        }
    }

    /// The selectors of the main text of the old page and of the new page
    /// (f0010). The default is the `main` element.
    #[cfg(feature = "content")]
    pub fn with_selectors(
        mut self,
        old: crate::content::Selectors,
        new: crate::content::Selectors,
    ) -> Self {
        self.selectors = (old, new);
        self
    }

    /// The score of the text below which the text counts as changed, from 0
    /// to 1. The default is 0.95, as for `webdiff site`.
    #[cfg(feature = "content")]
    pub fn with_content_threshold(mut self, threshold: f64) -> Self {
        self.threshold = threshold;
        self
    }

    /// Fetches the two pages at the same time, and compares them. The
    /// metadata and the text are compared only when both pages give a
    /// body, with a 2xx status.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotHttp`] for a URL that is not an `http` or `https`
    /// URL with a host, and [`Error::Page`] when the headers of a site are
    /// not valid or the guard refuses its URL. Returns the errors of the
    /// fetch, for example [`Error::Request`] when a page does not answer.
    /// With the feature `content`, returns [`Error::Threshold`] for a
    /// threshold that is not from 0 to 1.
    pub async fn run(self) -> Result<PageReport, Error> {
        #[cfg(feature = "content")]
        if !(0.0..=1.0).contains(&self.threshold) {
            return Err(Error::Threshold {
                value: self.threshold,
            });
        }
        let (old, new) = tokio::join!(fetch(&self.old), fetch(&self.new));
        let ((old, old_body), (new, new_body)) = (old?, new?);
        let mut seo = Vec::new();
        #[cfg(feature = "content")]
        let mut content = None;
        if let (Some(old_body), Some(new_body)) = (old_body, new_body) {
            let (old_html, new_html) = (decode(&old_body), decode(&new_body));
            let old_metadata = Metadata::parse(old_html.as_bytes(), &old.location);
            let new_metadata = Metadata::parse(new_html.as_bytes(), &new.location);
            let normalizer = Normalizer::new();
            let expected = |url: &Url| expected(url, &old.location, &new.location, &normalizer);
            seo = seo::compare(&old_metadata, &new_metadata, expected, &normalizer);
            #[cfg(feature = "content")]
            {
                let old_text =
                    crate::content::Text::extract(old_html.as_bytes(), &self.selectors.0);
                let new_text =
                    crate::content::Text::extract(new_html.as_bytes(), &self.selectors.1);
                content = Some(crate::content::compare(&old_text, &new_text));
            }
        }
        Ok(PageReport {
            old,
            new,
            seo,
            #[cfg(feature = "content")]
            content,
            #[cfg(feature = "content")]
            threshold: self.threshold,
        })
    }
}

/// Fetches the page at the start URL of `site`, with the access of the site
/// and the guard of the crawl, and follows its redirects. It gives the page,
/// and its body for a 2xx status.
async fn fetch(site: &Site) -> Result<(Fetched, Option<Vec<u8>>), Error> {
    let fail = |reason: String| Error::Page {
        url: shown(&site.start),
        reason,
    };
    // The credentials of the URL go to the client as a header (b0021).
    let (bare, basic) = credentials::split(site.start.as_str());
    let url = Url::parse(&bare).map_err(|source| Error::Url {
        url: shown_text(&bare),
        source,
    })?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err(Error::NotHttp {
            url: shown_text(&bare),
        });
    }
    let access = Access::new(&site.options.headers, &site.options.cookies, basic)
        .map_err(|error| fail(error.to_string()))?;
    let fetch = Fetch::of(&site.options, access);
    let exclude = RegexSet::new(&site.options.exclude).unwrap_or_else(|_| RegexSet::empty());
    let (client, _guard) = sitemap::client(&url, &url, &fetch, &exclude, true)
        .await
        .map_err(fail)?;
    let response = fetch_page_html_raw_with(url.as_str(), &client, Limits::default()).await?;
    let location = match response.final_url {
        Some(text) => Url::parse(&text).map_err(|source| Error::Url {
            url: shown_text(&text),
            source,
        })?,
        None => url.clone(),
    };
    Ok((
        Fetched {
            url,
            location,
            status: response.status_code.as_u16(),
        },
        response.content.map(|body| body.to_vec()),
    ))
}

/// The HTML of `body` as UTF-8. A body in an other charset is decoded as
/// the crawl decodes it, with the charset detection of `spider`.
fn decode(body: &[u8]) -> String {
    match std::str::from_utf8(body) {
        Ok(text) => text.to_owned(),
        Err(_) => spider::auto_encoder::auto_encode_bytes(body),
    }
}

/// The URL on the site of `new` that `url`, a URL of the page `old`, maps
/// to: `new` for the old page itself, so a canonical link of a page to
/// itself is no difference. A URL on the origin of `old` keeps its path on
/// the origin of `new`. An other URL stays as it is.
fn expected(url: &Url, old: &Url, new: &Url, normalizer: &Normalizer) -> Url {
    if normalizer.key(url) == normalizer.key(old) {
        return new.clone();
    }
    if url.origin() != old.origin() {
        return url.clone();
    }
    let mut moved = url.clone();
    // These calls fail only for a URL that cannot be a base, and `url` has
    // the origin of an http page.
    let _ = moved.set_scheme(new.scheme());
    let _ = moved.set_host(new.host_str());
    let _ = moved.set_port(new.port());
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn an_old_url_maps_to_the_new_site() {
        let normalizer = Normalizer::new();
        let old = url("https://www.old.example/de/produkte/");
        let new = url("http://127.0.0.1:9000/de/products/");
        let map = |text: &str| expected(&url(text), &old, &new, &normalizer);

        // The old page itself, also as `/de/produkte` with no slash.
        assert_eq!(map("https://www.old.example/de/produkte"), new);
        // An other page of the old site keeps its path.
        assert_eq!(
            map("https://www.old.example/de/"),
            url("http://127.0.0.1:9000/de/")
        );
        // A URL of an other site stays.
        assert_eq!(
            map("https://cdn.example/a.png"),
            url("https://cdn.example/a.png")
        );
    }

    #[test]
    fn a_body_in_an_other_charset_is_decoded() {
        assert_eq!(decode("Grösse".as_bytes()), "Grösse");
        // "Grösse" in ISO-8859-1.
        let latin1 = [b'G', b'r', 0xF6, b's', b's', b'e'];
        assert_eq!(decode(&latin1), "Grösse");
    }
}
