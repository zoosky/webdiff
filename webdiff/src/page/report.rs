//! The result of a comparison of two pages ([`PageReport`], f0020): its
//! text summary and its JSON report.

use std::fmt::Write as _;

use url::Url;

use crate::seo;
use crate::utils::shown;

/// One page of a comparison, after its fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fetched {
    /// The requested URL, with no credentials.
    pub url: Url,
    /// The final URL, after the redirects.
    pub location: Url,
    /// The HTTP status of the final response.
    pub status: u16,
    /// The `Content-Type` header of the final response, or `None`.
    pub content_type: Option<String>,
}

impl Fetched {
    /// True when the page redirects to an other URL.
    pub fn redirects(&self) -> bool {
        self.location != self.url
    }

    /// True for a 2xx status.
    pub fn success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// True when the `Content-Type` of the page names HTML, as the crawl
    /// checks it. A page with no `Content-Type` is not HTML.
    pub fn is_html(&self) -> bool {
        self.content_type
            .as_deref()
            .is_some_and(|kind| kind.to_ascii_lowercase().contains("html"))
    }
}

/// The comparison of the main texts of the two pages (f0010).
#[cfg(feature = "content")]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Content {
    /// The score and the diff of the texts.
    pub comparison: crate::content::Comparison,
    /// Where the text of the old page comes from.
    pub old_source: crate::content::Source,
    /// Where the text of the new page comes from.
    pub new_source: crate::content::Source,
    /// True when the text of a page was longer than
    /// [`MAX_TEXT_BYTES`](crate::content::MAX_TEXT_BYTES). Then the
    /// comparison is of the first part of the texts.
    pub truncated: bool,
}

/// The result of a comparison of two pages
/// ([`PageCheck::run`](super::PageCheck::run)). Its `Debug` form gives the
/// pages and the number of differences.
#[non_exhaustive]
pub struct PageReport {
    /// The old page.
    pub old: Fetched,
    /// The new page.
    pub new: Fetched,
    /// The differences of the SEO metadata, in the order of
    /// [`seo::Field::ALL`]. Empty when a page gives no body.
    pub seo: Vec<seo::Difference>,
    /// The comparison of the main texts, or `None` when webdiff did not
    /// compare them: a page gives no 2xx status, or is not HTML (f0010).
    #[cfg(feature = "content")]
    pub content: Option<Content>,
    /// The score below which the text counts as changed.
    #[cfg(feature = "content")]
    pub threshold: f64,
    /// The comparison of the screenshots, one pair for each width, or
    /// `None` with no screenshots (f0012).
    #[cfg(feature = "visual")]
    pub visual: Option<crate::site::visual::VisualResults>,
    /// True when the check had screenshots, also when webdiff did not take
    /// them because a page is not a 2xx HTML page.
    #[cfg(feature = "visual")]
    pub(super) screenshots: bool,
    /// The start of the links of the HTML report to the images of the
    /// changed widths ([`PageReport::set_visual_images`]).
    #[cfg(feature = "visual")]
    pub(super) visual_images: Option<String>,
}

impl std::fmt::Debug for PageReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageReport")
            .field("old", &shown(&self.old.url))
            .field("new", &shown(&self.new.url))
            .field("differences", &self.differences())
            .finish_non_exhaustive()
    }
}

impl PageReport {
    /// True when the two pages give different HTTP statuses.
    pub fn status_changed(&self) -> bool {
        self.old.status != self.new.status
    }

    /// True when only one of the two pages redirects.
    pub fn redirect_changed(&self) -> bool {
        self.old.redirects() != self.new.redirects()
    }

    /// True when both pages give a 2xx status and only one of them is HTML,
    /// for example a page that became a PDF.
    pub fn html_changed(&self) -> bool {
        self.old.success() && self.new.success() && self.old.is_html() != self.new.is_html()
    }

    /// True when the score of the text is below the threshold.
    #[cfg(feature = "content")]
    pub fn text_changed(&self) -> bool {
        self.content
            .as_ref()
            .is_some_and(|content| content.comparison.score < self.threshold)
    }

    /// Lets the HTML report link to the images of each changed width. A link
    /// is `base`, then the [`name`](crate::site::visual::VisualPair::name)
    /// of the pair, then `-old.png`, `-new.png`, or `-diff.png`. `base` is
    /// relative to the HTML report and ends with `/`, for example
    /// `visual/`. The caller writes the images.
    #[cfg(feature = "visual")]
    pub fn set_visual_images(&mut self, base: impl Into<String>) {
        self.visual_images = Some(base.into());
    }

    /// The number of widths whose screenshots changed.
    #[cfg(feature = "visual")]
    pub fn visual_changed(&self) -> usize {
        self.visual
            .as_ref()
            .map_or(0, crate::site::visual::VisualResults::count)
    }

    /// The number of differences: the status, the redirect, the HTML, each
    /// SEO field, the text, and each changed width of the screenshots.
    pub fn differences(&self) -> usize {
        #[allow(unused_mut)]
        let mut count = usize::from(self.status_changed())
            + usize::from(self.redirect_changed())
            + usize::from(self.html_changed())
            + self.seo.len();
        #[cfg(feature = "content")]
        {
            count += usize::from(self.text_changed());
        }
        #[cfg(feature = "visual")]
        {
            count += self.visual_changed();
        }
        count
    }

    /// True when the pages have a difference. The CLI then exits with
    /// status 1.
    pub fn failed(&self) -> bool {
        self.differences() > 0
    }

    /// True when neither page gives a 2xx status. Then the comparison has no
    /// page to compare, also when the statuses are the same, and the CLI
    /// exits with status 2.
    pub fn no_page(&self) -> bool {
        !self.old.success() && !self.new.success()
    }

    /// The note of the text summary when the metadata and the text are not
    /// compared and no difference says why: when neither page gives a 2xx
    /// status, or when neither page is HTML.
    pub(super) fn note(&self) -> Option<String> {
        if self.no_page() {
            return Some("neither page gives a 2xx status, so webdiff compares no page".to_owned());
        }
        if self.old.success() && self.new.success() && !self.old.is_html() && !self.new.is_html() {
            return Some(format!(
                "neither page is HTML ({} and {}), so webdiff compares only the status and the redirect",
                kind(&self.old),
                kind(&self.new)
            ));
        }
        None
    }

    /// The text summary: the two pages, one line for each difference, and
    /// the count. Each URL hides its password.
    pub fn text(&self) -> String {
        let (old, new) = (shown(&self.old.url), shown(&self.new.url));
        let mut out = format!(
            "Compared {old} (HTTP {}) with {new} (HTTP {}).\n",
            self.old.status, self.new.status
        );
        if self.status_changed() {
            let _ = writeln!(
                out,
                "status   the old page gives HTTP {}, and the new page HTTP {}",
                self.old.status, self.new.status
            );
        }
        if self.redirect_changed() {
            let line = |side: &str, page: &Fetched| {
                format!(
                    "redirect the {side} page redirects to {}",
                    shown(&page.location)
                )
            };
            let _ = writeln!(
                out,
                "{}",
                if self.old.redirects() {
                    line("old", &self.old)
                } else {
                    line("new", &self.new)
                }
            );
        }
        if self.html_changed() {
            let (html, other, page) = if self.old.is_html() {
                ("old", "new", &self.new)
            } else {
                ("new", "old", &self.old)
            };
            let _ = writeln!(
                out,
                "type     the {html} page is HTML, and the {other} page is not ({}). So webdiff compares only the status and the redirect",
                kind(page)
            );
        }
        if let Some(note) = self.note() {
            let _ = writeln!(out, "note     {note}");
        }
        for difference in &self.seo {
            let _ = writeln!(out, "seo      {}", crate::site::seo::describe(difference));
        }
        #[cfg(feature = "content")]
        if let Some(comparison) = self.content.as_ref().map(|content| &content.comparison)
            && !comparison.is_same()
        {
            let counts = crate::site::content::line_counts(comparison);
            if self.text_changed() {
                let _ = writeln!(
                    out,
                    "content  the text changed, score {} ({counts})",
                    comparison.score
                );
            } else {
                let _ = writeln!(
                    out,
                    "content  the text differs a little, score {} ({counts}). It is at or above the threshold {}, so it is no difference",
                    comparison.score, self.threshold
                );
            }
        }
        #[cfg(feature = "visual")]
        if let Some(results) = &self.visual {
            crate::site::visual::text(&mut out, results);
        }
        match self.differences() {
            // The note says that the comparison has no page.
            0 if self.no_page() => {}
            0 => out.push_str("No difference.\n"),
            1 => out.push_str("Differences: 1.\n"),
            count => {
                let _ = writeln!(out, "Differences: {count}.");
            }
        }
        out
    }

    /// The JSON report, pretty, with a final newline. `differences` has one
    /// entry for each difference, so two equal pages give an empty list.
    /// With the feature `content`, `content` has the score and the diff of
    /// the texts, or `null` when webdiff did not compare them.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(&self.json()).unwrap_or_default();
        json.push('\n');
        json
    }
}

/// The `Content-Type` of `page` for a line of the text summary.
pub(super) fn kind(page: &Fetched) -> String {
    page.content_type
        .clone()
        .unwrap_or_else(|| "no Content-Type".to_owned())
}
