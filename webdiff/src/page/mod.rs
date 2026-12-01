//! The comparison of two single pages (f0020): `webdiff page A B`.
//!
//! [`PageCheck`] fetches the two pages, with no crawl of their sites, and
//! compares them:
//!
//! - the HTTP status of the final response,
//! - the redirect: a difference when only one page redirects,
//! - the SEO metadata (f0009, [`seo::compare`]),
//! - the main text (f0010, `content::compare`), with the feature `content`,
//! - the look of the pages in screenshots (f0012), with the feature
//!   `visual` and `PageCheck::with_screenshots`.
//!
//! The metadata, the text, and the screenshots are compared only when both
//! pages give a 2xx status and HTML. Each page gets the access of its [`Site`]: its headers,
//! its cookies, the credentials of its URL, its mappings of hosts, and the
//! guard of the crawl. The fetch does not read `robots.txt`: it requests
//! only the two URLs.
//!
//! [`PageReport`] gives the result in these forms:
//!
//! - a text summary ([`PageReport::text`]),
//! - the JSON report ([`PageReport::to_json`]),
//! - with the feature `html`, the HTML report (`PageReport::to_html`) and
//!   the content diff page of the texts (`PageReport::content_html`).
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

#[cfg(feature = "html")]
mod html;
mod json;
mod report;
#[cfg(feature = "visual")]
mod visual;

use url::Url;

#[cfg(feature = "content")]
pub use report::Content;
pub use report::{Fetched, PageReport};

use crate::Error;
use crate::crawl::NotStarted;
use crate::crawl::credentials::{self, Access};
use crate::crawl::sitemap::{self, Fetch};
use crate::inventory::{MapRule, Normalizer, UrlMapper};
use crate::regex::RegexSet;
use crate::seo::{self, Metadata};
use crate::site::Site;
use crate::utils::{Limits, fetch_page_html_raw_with, shown, shown_text};

/// A comparison of two pages that is ready to start.
pub struct PageCheck {
    old: Site,
    new: Site,
    rules: Vec<MapRule>,
    #[cfg(feature = "visual")]
    visual: Option<crate::site::visual::VisualCheck>,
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
            rules: Vec::new(),
            #[cfg(feature = "visual")]
            visual: None,
            #[cfg(feature = "content")]
            selectors: Default::default(),
            #[cfg(feature = "content")]
            threshold: crate::site::content::DEFAULT_THRESHOLD,
        }
    }

    /// Compares the screenshots of the two pages at each width of
    /// `settings` (f0012). Each page gets its own headless Chrome, with the
    /// access of its site. A width whose share of different pixels is above
    /// the threshold is a difference. `settings.parallel` has no effect: the
    /// two pages get their screenshots at the same time, one width after the
    /// other. [`PageReport::visual`] gives the results.
    #[cfg(feature = "visual")]
    pub fn with_screenshots(mut self, settings: crate::site::visual::VisualCheck) -> Self {
        self.visual = Some(settings);
        self
    }

    /// The rules that change the path of a URL of the old site, as in
    /// `webdiff site` (f0005). The SEO comparison maps each URL of the
    /// metadata of the old page on the old origin with them, for example
    /// the `hreflang` link to an other page. With no rule, such a URL keeps
    /// its path on the new origin.
    pub fn with_rules(mut self, rules: impl IntoIterator<Item = MapRule>) -> Self {
        self.rules.extend(rules);
        self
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
    /// metadata, the text, and the screenshots are compared only when both
    /// pages give a 2xx status and HTML (a `Content-Type` with `html`), as
    /// the crawl reads them only for HTML pages.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotHttp`] for a URL that is not an `http` or `https`
    /// URL with a host, and [`Error::Page`] when the headers of a site or
    /// its patterns of `exclude` are not valid, or the guard refuses its
    /// URL. Returns the errors of the fetch, for example [`Error::Request`]
    /// when a page does not answer. With the feature `content`, returns
    /// `Error::Threshold` for a threshold that is not from 0 to 1.
    ///
    /// With the screenshots, returns `Error::Visual` before a request for a
    /// visual threshold that is not from 0 to 1, and for no width. After the fetch, it returns
    /// `Error::Visual` for a width of 0 or above `visual::MAX_WIDTH`, for a
    /// header or a user agent that is not valid, for a selector of
    /// `Options::hide` that is not valid, and when Chrome is not found or
    /// does not start. A failed screenshot is no error: its width has no
    /// comparison.
    pub async fn run(self) -> Result<PageReport, Error> {
        #[cfg(feature = "content")]
        if !(0.0..=1.0).contains(&self.threshold) {
            return Err(Error::Threshold {
                value: self.threshold,
            });
        }
        // As the visual check of a site: a threshold above 1, for example a
        // percent, would let no width count as changed.
        #[cfg(feature = "visual")]
        if let Some(check) = &self.visual {
            if !(0.0..=1.0).contains(&check.threshold) {
                return Err(Error::Visual {
                    reason: format!("the threshold must be from 0 to 1, not {}", check.threshold),
                });
            }
            // With no width, the check could compare nothing.
            if check.options.widths.is_empty() {
                return Err(Error::Visual {
                    reason: "the screenshots need one width or more".to_owned(),
                });
            }
        }
        let (old, new) = tokio::join!(fetch(&self.old), fetch(&self.new));
        let ((old, old_body), (new, new_body)) = (old?, new?);
        let mut seo = Vec::new();
        #[cfg(feature = "content")]
        let mut content = None;
        if let (Some(old_body), Some(new_body)) = (old_body, new_body)
            && old.is_html()
            && new.is_html()
        {
            let (old_html, new_html) = (decode(&old_body), decode(&new_body));
            let old_metadata = Metadata::parse(old_html.as_bytes(), &old.location);
            let new_metadata = Metadata::parse(new_html.as_bytes(), &new.location);
            let normalizer = Normalizer::new();
            let mapper = UrlMapper::new(&new.location).with_rules(self.rules.iter().cloned());
            let expected =
                |url: &Url| expected(url, &old.location, &new.location, &mapper, &normalizer);
            seo = seo::compare(&old_metadata, &new_metadata, expected, &normalizer);
            #[cfg(feature = "content")]
            {
                let old_text =
                    crate::content::Text::extract(old_html.as_bytes(), &self.selectors.0);
                let new_text =
                    crate::content::Text::extract(new_html.as_bytes(), &self.selectors.1);
                content = Some(Content {
                    comparison: crate::content::compare(&old_text, &new_text),
                    old_source: old_text.source(),
                    new_source: new_text.source(),
                    truncated: old_text.truncated() || new_text.truncated(),
                });
            }
        }
        // The screenshots, only of two pages that the comparison reads.
        #[cfg(feature = "visual")]
        let visual = match &self.visual {
            Some(check) if old.success() && new.success() && old.is_html() && new.is_html() => {
                Some(visual::run((&self.old, &old.url), (&self.new, &new.url), check).await?)
            }
            _ => None,
        };
        Ok(PageReport {
            old,
            new,
            seo,
            #[cfg(feature = "content")]
            content,
            #[cfg(feature = "content")]
            threshold: self.threshold,
            #[cfg(feature = "visual")]
            visual,
            #[cfg(feature = "visual")]
            screenshots: self.visual.is_some(),
            #[cfg(feature = "visual")]
            visual_images: None,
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
    let exclude = RegexSet::new(&site.options.exclude)
        .map_err(|error| fail(NotStarted::Exclude(error).to_string()))?;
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
            content_type: response.content_type,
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
/// itself is no difference. An other URL on the origin of `old` goes
/// through `mapper`, the mapping of `webdiff site` to the origin of `new`.
/// A URL on an other origin stays as it is.
fn expected(url: &Url, old: &Url, new: &Url, mapper: &UrlMapper, normalizer: &Normalizer) -> Url {
    if normalizer.key(url) == normalizer.key(old) {
        return new.clone();
    }
    if url.origin() != old.origin() {
        return url.clone();
    }
    mapper.map(url)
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
        let rule: MapRule = "/en/products/=/en/catalog/".parse().unwrap();
        let mapper = UrlMapper::new(&new).with_rules([rule]);
        let map = |text: &str| expected(&url(text), &old, &new, &mapper, &normalizer);

        // The old page itself, also as `/de/produkte` with no slash.
        assert_eq!(map("https://www.old.example/de/produkte"), new);
        // An other page of the old site keeps its path.
        assert_eq!(
            map("https://www.old.example/de/"),
            url("http://127.0.0.1:9000/de/")
        );
        // A rule of the mapping applies, as in `webdiff site`.
        assert_eq!(
            map("https://www.old.example/en/products/"),
            url("http://127.0.0.1:9000/en/catalog/")
        );
        // A URL of an other site stays.
        assert_eq!(
            map("https://cdn.example/a.png"),
            url("https://cdn.example/a.png")
        );
    }

    #[tokio::test]
    async fn an_exclude_pattern_that_is_not_valid_is_an_error() {
        // The CLI checks the patterns itself, so only a caller of the
        // library can give a pattern that is not valid.
        let mut old = Site::new(url("http://127.0.0.1:9/about.html"));
        old.options.exclude = vec!["(".to_owned()];
        let new = Site::new(url("http://127.0.0.1:9/about.html"));

        let error = PageCheck::new(old, new).run().await.unwrap_err();

        assert!(
            matches!(&error, Error::Page { reason, .. } if reason.contains("the patterns of `exclude` are not valid")),
            "{error}"
        );
    }

    #[cfg(feature = "visual")]
    #[tokio::test]
    async fn a_visual_threshold_above_1_is_an_error_before_a_request() {
        let site = || Site::new(url("http://127.0.0.1:9/about.html"));
        let settings = crate::site::visual::VisualCheck {
            threshold: 5.0,
            ..Default::default()
        };

        let error = PageCheck::new(site(), site())
            .with_screenshots(settings)
            .run()
            .await
            .unwrap_err();

        assert!(
            matches!(&error, Error::Visual { reason } if reason.contains("from 0 to 1, not 5")),
            "{error}"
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
