//! The HTML pages of a comparison of two pages (f0020): the report
//! ([`PageReport::to_html`]) and the content diff page
//! ([`PageReport::content_html`]).
//!
//! The templates are in `page/templates/`, and the environment of the site
//! pages (`site::html`) has them, so all pages share the style and the diff
//! table. They read the data of the JSON report and the facts of the page,
//! and compute nothing (f0003).

use serde::Serialize;

use super::PageReport;
use super::json::Json;
use crate::Error;
use crate::content::{MAX_DIFF_LINES, MAX_TEXT_BYTES};
use crate::site::html::render;

/// The data of a page: the JSON report, and the facts of the page.
#[derive(Serialize)]
struct Page {
    /// The JSON report, at the root of the data.
    #[serde(flatten)]
    report: Json,
    /// The facts of the page.
    page: Facts,
}

/// The facts that a page shows, so that a template computes nothing.
#[derive(Serialize)]
struct Facts {
    /// The number of differences.
    differences: usize,
    /// True when neither page gives a 2xx status.
    no_page: bool,
    /// The note of the comparison as a sentence, or `None`. It says why
    /// webdiff did not compare the metadata and the text. With no 2xx page,
    /// the summary says why, so the note is `None`.
    note: Option<String>,
    /// The limit of the lines of a diff.
    max_diff_lines: usize,
    /// The limit of the text of a page, in KiB.
    max_text_kib: usize,
    /// The facts of the screenshots, or `None` with none (f0012).
    #[cfg(feature = "visual")]
    visual: Option<VisualFacts>,
}

/// The facts of the screenshots that the HTML report shows.
#[cfg(feature = "visual")]
#[derive(Serialize)]
struct VisualFacts {
    /// The number of changed widths.
    changed: usize,
    /// The number of widths with no comparison.
    unchecked: usize,
    /// The start of the links to the images of a changed width, for example
    /// `visual/`, or `None` when the report has no images.
    images: Option<String>,
}

impl PageReport {
    /// The HTML report: one self-contained page with the two pages, the
    /// differences, and the diff of the texts. It has inline CSS, no
    /// script, and loads nothing. Each URL hides its password.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Template`] when the template does not render. That is
    /// a defect of the template: a test renders it with the fixture sites.
    pub fn to_html(&self) -> Result<String, Error> {
        render("page.html.j2", None, &self.page_data())
    }

    /// The content diff page: the score and the diff of the texts. It also
    /// shows a text that differs only a little. `webdiff site
    /// --content-diff` gives the same page for a site.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Template`] when the template does not render, as
    /// [`PageReport::to_html`] does.
    pub fn content_html(&self) -> Result<String, Error> {
        render("page_content.html.j2", None, &self.page_data())
    }

    /// The data of the HTML pages.
    fn page_data(&self) -> Page {
        Page {
            report: self.json(),
            page: Facts {
                differences: self.differences(),
                no_page: self.no_page(),
                note: self
                    .note()
                    .filter(|_| !self.no_page())
                    .map(|note| sentence(&note)),
                max_diff_lines: MAX_DIFF_LINES,
                max_text_kib: MAX_TEXT_BYTES / 1024,
                #[cfg(feature = "visual")]
                visual: self.visual.as_ref().map(|results| VisualFacts {
                    changed: results.count(),
                    unchecked: results.unchecked(),
                    images: self.visual_images.clone(),
                }),
            },
        }
    }
}

/// `text` with a capital first letter and a full stop.
fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::*;
    use crate::content::{Selectors, Source, Text, compare};
    use crate::page::{Content, Fetched};
    use crate::seo::{Change, Difference, Field};

    fn fetched(url: &str) -> Fetched {
        let url = Url::parse(url).unwrap();
        Fetched {
            location: url.clone(),
            url,
            status: 200,
            content_type: Some("text/html".to_owned()),
        }
    }

    fn report() -> PageReport {
        let text = |html: &str| Text::extract(html.as_bytes(), &Selectors::default());
        let old = text("<main><p>We answer each mail in one day.</p><p>Call us.</p></main>");
        let new = text("<main><p>Call us.</p></main>");
        PageReport {
            old: fetched("https://www.old.example/about.html"),
            new: fetched("https://www.new.example/about.html"),
            seo: vec![Difference {
                field: Field::Title,
                change: Change::Changed,
                old: Some("About us".to_owned()),
                new: Some("<script>alert(1)</script>".to_owned()),
            }],
            content: Some(Content {
                comparison: compare(&old, &new),
                old_source: Source::Main,
                new_source: Source::Main,
                truncated: false,
            }),
            threshold: 0.95,
            #[cfg(feature = "visual")]
            visual: None,
            #[cfg(feature = "visual")]
            visual_images: None,
        }
    }

    #[test]
    fn the_report_shows_the_differences_and_escapes_the_values() {
        let html = report().to_html().unwrap();

        assert!(html.contains("<h1>Page comparison</h1>"), "{html}");
        assert!(html.contains("The pages differ: 2 differences."), "{html}");
        assert!(html.contains("title: changed"), "{html}");
        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;&#x2f;script&gt;"),
            "{html}"
        );
        assert!(!html.contains("<script>"), "{html}");
        // The text section has the diff, with the removed line.
        assert!(html.contains("<tr class=\"removed\">"), "{html}");
        assert!(html.contains("We answer each mail in one day."), "{html}");
    }

    #[test]
    fn the_content_page_has_only_the_text() {
        let html = report().content_html().unwrap();

        assert!(html.contains("<h1>Text changes</h1>"), "{html}");
        assert!(
            html.contains("The text changed: the score is below the threshold 0.95."),
            "{html}"
        );
        assert!(!html.contains("id=\"differences\""), "{html}");
    }

    #[test]
    fn a_report_with_no_text_says_why() {
        let mut report = report();
        report.content = None;
        report.seo.clear();
        report.old.status = 404;
        report.new.status = 404;

        let html = report.to_html().unwrap();

        // The summary says it one time, and the differences do not say
        // "No difference."
        assert_eq!(html.matches("2xx status").count(), 2, "{html}");
        assert!(
            html.contains("The comparison has no page: neither page gives a 2xx status."),
            "{html}"
        );
        assert!(html.contains("webdiff has no page to compare."), "{html}");
        assert!(!html.contains("No difference."), "{html}");
        assert!(
            html.contains("webdiff compares the texts only when"),
            "{html}"
        );
    }
}
