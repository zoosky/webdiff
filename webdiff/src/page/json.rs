//! The JSON report of a comparison of two pages (f0020). The HTML pages
//! read the same data (f0003).

use serde::Serialize;

use super::report::{Fetched, PageReport};
use crate::utils::shown;

impl PageReport {
    /// The data of the JSON report. The HTML pages read the same data, so
    /// each form shows the same results (f0003).
    pub(super) fn json(&self) -> Json {
        let page = |page: &Fetched| Page {
            url: shown(&page.url),
            location: shown(&page.location),
            status: page.status,
            content_type: page.content_type.clone(),
        };
        let mut differences = Vec::new();
        if self.status_changed() {
            differences.push(Entry::Status {
                old: self.old.status,
                new: self.new.status,
            });
        }
        if self.redirect_changed() {
            differences.push(Entry::Redirect {
                old: shown(&self.old.location),
                new: shown(&self.new.location),
            });
        }
        if self.html_changed() {
            differences.push(Entry::ContentType {
                old: self.old.content_type.clone(),
                new: self.new.content_type.clone(),
            });
        }
        for difference in &self.seo {
            differences.push(Entry::Seo {
                field: difference.field.name(),
                change: difference.change.name(),
                old_value: difference.old.clone(),
                new_value: difference.new.clone(),
            });
        }
        #[cfg(feature = "content")]
        if let Some(content) = self.content.as_ref().filter(|_| self.text_changed()) {
            differences.push(Entry::Content {
                score: content.comparison.score,
                threshold: self.threshold,
            });
        }
        #[cfg(feature = "visual")]
        let visual = self
            .visual
            .as_ref()
            .map(crate::site::json::visual::visual_section);
        #[cfg(feature = "visual")]
        if let Some(section) = &visual {
            for pair in section.pairs.iter().filter(|pair| pair.changed) {
                differences.push(Entry::Visual {
                    width: pair.width,
                    percent: pair.percent.unwrap_or_default(),
                    threshold_percent: section.threshold_percent,
                });
            }
        }
        Json {
            schema_version: 1,
            tool: Tool {
                name: "webdiff",
                version: env!("CARGO_PKG_VERSION"),
            },
            command: "page",
            pages: Pages {
                old: page(&self.old),
                new: page(&self.new),
            },
            failed: !differences.is_empty(),
            differences,
            #[cfg(feature = "content")]
            content: self.content.as_ref().map(|content| ContentJson {
                score: content.comparison.score,
                threshold: self.threshold,
                changed: self.text_changed(),
                old_source: content.old_source.name(),
                new_source: content.new_source.name(),
                truncated: content.truncated,
                diff: crate::site::json::content::content_diff(&content.comparison.diff),
            }),
            #[cfg(feature = "visual")]
            visual: self.screenshots.then_some(visual),
        }
    }
}

/// The JSON report of a comparison of two pages.
#[derive(Serialize)]
pub(super) struct Json {
    /// The version of the format of the report.
    schema_version: u32,
    tool: Tool,
    /// `page`.
    command: &'static str,
    pages: Pages,
    /// One entry for each difference.
    differences: Vec<Entry>,
    /// True when the pages have a difference.
    failed: bool,
    /// The comparison of the texts, or `None` when webdiff did not compare
    /// them.
    #[cfg(feature = "content")]
    content: Option<ContentJson>,
    /// The comparison of the screenshots, one pair for each width, in the
    /// form of the visual check of `webdiff site`. No field with no
    /// screenshots. `null` when webdiff did not take them, because a page is
    /// not a 2xx HTML page.
    #[cfg(feature = "visual")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) visual: Option<Option<crate::site::json::visual::Visual>>,
}

/// The comparison of the texts: also a text that differs only a little, so
/// the content diff page can show it.
#[cfg(feature = "content")]
#[derive(Serialize)]
struct ContentJson {
    /// The similarity of the words, from 0 to 1.
    score: f64,
    /// The score below which the text counts as changed.
    threshold: f64,
    /// True when the score is below the threshold: a difference.
    changed: bool,
    /// `main` or `body`: where the text of the old page comes from.
    old_source: &'static str,
    /// `main` or `body`: where the text of the new page comes from.
    new_source: &'static str,
    /// True when the text of a page was longer than the limit of 512 KiB.
    truncated: bool,
    /// The diff of the lines of the texts, with no hunk when the texts have
    /// the same words.
    diff: crate::site::json::content::ContentDiff,
}

/// The program that wrote the report.
#[derive(Serialize)]
struct Tool {
    name: &'static str,
    version: &'static str,
}

/// The two pages.
#[derive(Serialize)]
struct Pages {
    old: Page,
    new: Page,
}

/// One page: the requested URL, the final URL, the status, and the
/// `Content-Type`.
#[derive(Serialize)]
struct Page {
    url: String,
    location: String,
    status: u16,
    content_type: Option<String>,
}

/// One difference, with its kind.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Entry {
    /// The pages give different statuses.
    Status { old: u16, new: u16 },
    /// Only one page redirects: the final URL of each page.
    Redirect { old: String, new: String },
    /// Only one page is HTML: the `Content-Type` of each page.
    ContentType {
        old: Option<String>,
        new: Option<String>,
    },
    /// A field of the SEO metadata differs.
    Seo {
        field: &'static str,
        change: &'static str,
        old_value: Option<String>,
        new_value: Option<String>,
    },
    /// The text changed below the threshold. `content` of the report has
    /// its diff.
    #[cfg(feature = "content")]
    Content { score: f64, threshold: f64 },
    /// The screenshots at `width` differ by more than the threshold. The
    /// share is in percent, rounded up, as in `visual` of the report.
    #[cfg(feature = "visual")]
    Visual {
        width: u32,
        percent: f64,
        threshold_percent: f64,
    },
}
