//! The result of a comparison of two pages ([`PageReport`], f0020): its
//! text summary and its JSON report.

use std::fmt::Write as _;

use serde::Serialize;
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
    /// The comparison of the main texts, or `None` when a page gives no
    /// body (f0010).
    #[cfg(feature = "content")]
    pub content: Option<crate::content::Comparison>,
    /// The score below which the text counts as changed.
    #[cfg(feature = "content")]
    pub threshold: f64,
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
            .is_some_and(|comparison| comparison.score < self.threshold)
    }

    /// The number of differences: the status, the redirect, the HTML, each
    /// SEO field, and the text.
    pub fn differences(&self) -> usize {
        let text = {
            #[cfg(feature = "content")]
            {
                usize::from(self.text_changed())
            }
            #[cfg(not(feature = "content"))]
            {
                0
            }
        };
        usize::from(self.status_changed())
            + usize::from(self.redirect_changed())
            + usize::from(self.html_changed())
            + self.seo.len()
            + text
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
    fn note(&self) -> Option<String> {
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
                "type     the {html} page is HTML, and the {other} page is not ({}). So webdiff does not compare the metadata and the text",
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
        if let Some(comparison) = &self.content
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
    pub fn to_json(&self) -> String {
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
        if let Some(comparison) = self.content.as_ref().filter(|_| self.text_changed()) {
            differences.push(Entry::Content {
                score: comparison.score,
                threshold: self.threshold,
                diff: crate::site::json::content::content_diff(&comparison.diff),
            });
        }
        let report = Json {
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
        };
        let mut json = serde_json::to_string_pretty(&report).unwrap_or_default();
        json.push('\n');
        json
    }
}

/// The `Content-Type` of `page` for a line of the text summary.
fn kind(page: &Fetched) -> String {
    page.content_type
        .clone()
        .unwrap_or_else(|| "no Content-Type".to_owned())
}

/// The JSON report of a comparison of two pages.
#[derive(Serialize)]
struct Json {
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
    /// The text changed below the threshold.
    #[cfg(feature = "content")]
    Content {
        score: f64,
        threshold: f64,
        diff: crate::site::json::content::ContentDiff,
    },
}
