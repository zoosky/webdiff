//! The HTML pages of a site comparison: the content diff page
//! ([`super::Report::content_html`], f0010) and the HTML report
//! ([`super::Report::to_html`], f0014).
//!
//! The environment also has the templates of a comparison of two pages
//! (`crate::page`, f0020), so all pages share the style and the diff table.
//!
//! The templates are MiniJinja 3, embedded in the binary. They read the data
//! of the JSON report ([`super::json`]) and the facts of the page, and they
//! compute nothing, as f0003 defines. So the JSON report and each page show
//! the same results. MiniJinja escapes each value of a template whose name
//! ends in `.html.j2`, because the text and the URLs come from the crawled
//! sites.

use minijinja::value::{Serde, Value};
use minijinja::{Environment, UndefinedBehavior};
use serde::Serialize;

use super::{FailClass, Report, json};
use crate::Error;
use crate::content::{MAX_DIFF_LINES, MAX_TEXT_BYTES};

/// The limit of the page pairs of each section of an HTML page: the
/// `changed` pairs, and the `edited` pairs. The JSON report lists all of
/// them. A browser cannot show a page with the diffs of thousands of pairs.
pub const MAX_PAGE_PAIRS: usize = 500;

/// The limit of the rows of each table of the HTML report, for example of
/// the matched pages. The JSON report lists all of them.
pub const MAX_TABLE_ROWS: usize = 1000;

/// The limit of the pages of one SEO problem in the HTML report, for example
/// of the pages with the same title.
const MAX_ROW_PAGES: usize = 20;

/// The limit of the findings of one page with mojibake in an HTML page.
const MAX_PAGE_FINDINGS: usize = 5;

/// The limit of the pages with mojibake in an HTML page. With
/// [`MAX_PAGE_FINDINGS`], the table has at most [`MAX_TABLE_ROWS`] rows.
const MAX_MOJIBAKE_PAGES: usize = MAX_TABLE_ROWS / MAX_PAGE_FINDINGS;

/// The templates, by name. The pages include the partials, whose names start
/// with `_`. The templates of `webdiff::page` are here too, so all pages
/// share the style and the diff table.
const TEMPLATES: [(&str, &str); 8] = [
    ("_style.html.j2", include_str!("templates/_style.html.j2")),
    ("_diff.html.j2", include_str!("templates/_diff.html.j2")),
    (
        "_content.html.j2",
        include_str!("templates/_content.html.j2"),
    ),
    ("content.html.j2", include_str!("templates/content.html.j2")),
    ("report.html.j2", include_str!("templates/report.html.j2")),
    // The pages of a comparison of two pages (f0020).
    (
        "_page_text.html.j2",
        include_str!("../page/templates/_page_text.html.j2"),
    ),
    (
        "page.html.j2",
        include_str!("../page/templates/page.html.j2"),
    ),
    (
        "page_content.html.j2",
        include_str!("../page/templates/page_content.html.j2"),
    ),
];

/// The data of a page: the JSON report, with at most [`MAX_PAGE_PAIRS`]
/// pairs and [`MAX_TABLE_ROWS`] rows in each list, and the facts of the
/// page.
#[derive(Serialize)]
struct Page<'a> {
    /// The JSON report, at the root of the data.
    #[serde(flatten)]
    report: &'a json::Report,
    /// The facts of the page.
    page: PageFacts,
}

/// The facts that a page shows, so that a template computes nothing and has
/// no number of its own.
#[derive(Serialize)]
struct PageFacts {
    /// The number of `changed` pairs, also those over the limit.
    changed: usize,
    /// The number of `edited` pairs, also those over the limit.
    edited: usize,
    /// [`MAX_PAGE_PAIRS`].
    max_pairs: usize,
    /// The limit of the lines of a diff.
    max_diff_lines: usize,
    /// The limit of the text of a page, in KiB.
    max_text_kib: usize,
    /// [`MAX_TABLE_ROWS`].
    max_rows: usize,
    /// The number of matched pages, also those over the limit.
    matched: usize,
    /// The number of missing pages, also those over the limit.
    missing: usize,
    /// The number of new pages, also those over the limit.
    new: usize,
    /// The number of SEO problems, also those over the limit.
    checks: usize,
    /// [`MAX_ROW_PAGES`].
    max_row_pages: usize,
    /// For each SEO problem that the page shows: the number of its pages
    /// over [`MAX_ROW_PAGES`].
    check_more: Vec<usize>,
    /// The number of pages with mojibake, also those over the limit.
    mojibake: usize,
    /// [`MAX_MOJIBAKE_PAGES`].
    max_mojibake_pages: usize,
    /// [`MAX_PAGE_FINDINGS`].
    max_page_findings: usize,
    /// For each page with mojibake that the page shows: the number of its
    /// findings over [`MAX_PAGE_FINDINGS`].
    mojibake_more: Vec<usize>,
    /// The number of link results, also those over the limit (f0011).
    links: usize,
    /// For each link result that the page shows: the number of its pages
    /// over [`MAX_ROW_PAGES`].
    link_more: Vec<usize>,
    /// The number of SEO differences of all fields.
    seo_differences: usize,
    /// A table for each field of the SEO metadata, in the order of the JSON
    /// report.
    seo: Vec<SeoTable>,
    /// The result classes, in the order of the report.
    classes: Vec<ClassFacts>,
    /// True when the start URL of the old site redirects to an other origin.
    old_redirected: bool,
    /// True when the start URL of the new site redirects to an other origin.
    new_redirected: bool,
    /// The facts of the visual check (f0012), or `None` with no check.
    #[cfg(feature = "visual")]
    visual: Option<VisualFacts>,
}

/// The facts of the visual check that the HTML report shows (f0012).
#[cfg(feature = "visual")]
#[derive(Serialize)]
struct VisualFacts {
    /// The number of changed pairs, also those over the limit.
    changed: usize,
    /// The number of pairs with no comparison.
    unchecked: usize,
    /// The start of the links to the images of a changed pair, for example
    /// `visual/`, or `None` when the report has no images.
    images: Option<String>,
}

/// The table of one field of the SEO metadata.
#[derive(Serialize)]
struct SeoTable {
    /// The name of the field, for example `title`.
    field: &'static str,
    /// The number of differences, also those over the limit.
    total: usize,
}

/// One result class of the report, with its count and its status.
#[derive(Serialize)]
struct ClassFacts {
    /// The name of the class, for the filter: `missing`, `new`, `seo`,
    /// `content`, `links`, or `matched`.
    name: &'static str,
    /// The label of the class, for example `Missing pages`.
    label: &'static str,
    /// The ID of the first section of the class.
    section: &'static str,
    /// The number of results.
    count: usize,
    /// True when the class can make the comparison fail.
    can_fail: bool,
    /// True when the class is in `fail_on`.
    in_fail_on: bool,
    /// True when the class is in `fail_on` and has results.
    failing: bool,
    /// The status of the class as a text: `fails`, `passes`, or `no
    /// effect` for a class that is not in `fail_on`.
    status: &'static str,
}

impl Report {
    /// The content diff page: one self-contained HTML page with the page
    /// pairs whose text differs, and the mojibake of the new site (f0010).
    /// It marks the removed and the added words of each changed line. It
    /// has inline CSS, and it loads nothing. Each URL hides its password.
    /// Each section has at most [`MAX_PAGE_PAIRS`] pairs, and the JSON report
    /// has all of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Template`] when the template does not render, which
    /// is a defect of webdiff.
    pub fn content_html(&self) -> Result<String, Error> {
        content(self)
    }

    /// The HTML report: one self-contained HTML page with all results, for a
    /// person who does not read JSON (f0014). It has a summary with the
    /// count and the status of each result class, a filter for each class,
    /// and a table for each check. It has the content diffs of
    /// [`Report::content_html`] too. It has inline CSS and no script, and it
    /// loads nothing. Each URL hides its password. Each table has at most
    /// [`MAX_TABLE_ROWS`] rows, and the JSON report has all of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Template`] when the template does not render, which
    /// is a defect of webdiff.
    pub fn to_html(&self) -> Result<String, Error> {
        report(self)
    }
}

/// The content diff page of `report`.
///
/// # Errors
///
/// Returns [`Error::Template`] when the template does not render. That is a
/// defect of the template: a test renders it with the fixture sites.
fn content(report: &Report) -> Result<String, Error> {
    let (data, page) = prepare(report);
    render_page("content.html.j2", &data, page)
}

/// The HTML report of `report`.
///
/// # Errors
///
/// Returns [`Error::Template`] when the template does not render, as
/// [`content`] does.
fn report(report: &Report) -> Result<String, Error> {
    let (data, page) = prepare(report);
    render_page("report.html.j2", &data, page)
}

/// The JSON report of `report` with the limits of a page, and the facts of
/// the page.
fn prepare(report: &Report) -> (json::Report, PageFacts) {
    let mut data = json::Report::new(report);
    let results = &mut data.results;
    let class = |class: Option<FailClass>, name, label, section, count| {
        let in_fail_on = class.is_some_and(|class| report.fail_on.contains(&class));
        let failing = class.is_some_and(|class| report.failing.contains(&class));
        ClassFacts {
            name,
            label,
            section,
            count,
            can_fail: class.is_some(),
            in_fail_on,
            failing,
            status: match (in_fail_on, failing) {
                (_, true) => "fails",
                (true, false) => "passes",
                (false, false) => "no effect",
            },
        }
    };
    let redirected =
        |site: &super::Crawled| site.inventory.origin().origin() != site.start.origin();
    let checks = results.seo.checks.len();
    let check_more = truncate_nested(
        &mut results.seo.checks,
        MAX_TABLE_ROWS,
        MAX_ROW_PAGES,
        |check| &mut check.pages,
    );
    let links = results.links.problems.len();
    let link_more = truncate_nested(
        &mut results.links.problems,
        MAX_TABLE_ROWS,
        MAX_ROW_PAGES,
        |problem| &mut problem.pages,
    );
    let mojibake = results.content.mojibake.len();
    let mojibake_more = truncate_nested(
        &mut results.content.mojibake,
        MAX_MOJIBAKE_PAGES,
        MAX_PAGE_FINDINGS,
        |page| &mut page.findings,
    );
    #[cfg_attr(not(feature = "visual"), allow(unused_mut))]
    let mut page = PageFacts {
        changed: results.content.changed.len(),
        edited: results.content.edited.len(),
        max_pairs: MAX_PAGE_PAIRS,
        max_diff_lines: MAX_DIFF_LINES,
        max_text_kib: MAX_TEXT_BYTES / 1024,
        max_rows: MAX_TABLE_ROWS,
        matched: results.matched.len(),
        missing: results.missing.len(),
        new: results.new.len(),
        checks,
        max_row_pages: MAX_ROW_PAGES,
        check_more,
        mojibake,
        max_mojibake_pages: MAX_MOJIBAKE_PAGES,
        max_page_findings: MAX_PAGE_FINDINGS,
        mojibake_more,
        links,
        link_more,
        seo_differences: results.seo.fields.values().map(Vec::len).sum(),
        seo: results
            .seo
            .fields
            .iter()
            .map(|(field, differences)| SeoTable {
                field,
                total: differences.len(),
            })
            .collect(),
        classes: vec![
            class(
                Some(FailClass::Missing),
                "missing",
                "Missing pages",
                "missing",
                report.count(FailClass::Missing),
            ),
            class(
                Some(FailClass::New),
                "new",
                "New pages",
                "new",
                report.count(FailClass::New),
            ),
            class(
                Some(FailClass::Seo),
                "seo",
                "SEO results",
                "seo",
                report.count(FailClass::Seo),
            ),
            class(
                Some(FailClass::Content),
                "content",
                "Content results",
                "changed",
                report.count(FailClass::Content),
            ),
            class(
                Some(FailClass::Links),
                "links",
                "Link results",
                "links",
                report.count(FailClass::Links),
            ),
            class(
                None,
                "matched",
                "Matched pages",
                "matched",
                report.comparison.matched.len(),
            ),
        ],
        old_redirected: redirected(&report.old),
        new_redirected: redirected(&report.new),
        #[cfg(feature = "visual")]
        visual: report.visual.as_ref().map(|visual| VisualFacts {
            changed: visual.count(),
            unchecked: visual.unchecked(),
            images: report.visual_images.clone(),
        }),
    };
    // The table of the visual check has the changed pairs only. The JSON
    // report has each pair.
    #[cfg(feature = "visual")]
    if let Some(visual) = &report.visual {
        let at = page.classes.len() - 1;
        page.classes.insert(
            at,
            class(
                Some(FailClass::Visual),
                "visual",
                "Visual changes",
                "visual",
                visual.count(),
            ),
        );
        if let Some(section) = results.visual.as_mut() {
            section.pairs.retain(|pair| pair.changed);
            section.pairs.truncate(MAX_TABLE_ROWS);
        }
    }
    results.content.changed.truncate(MAX_PAGE_PAIRS);
    results.content.edited.truncate(MAX_PAGE_PAIRS);
    results.matched.truncate(MAX_TABLE_ROWS);
    results.missing.truncate(MAX_TABLE_ROWS);
    results.new.truncate(MAX_TABLE_ROWS);
    for differences in results.seo.fields.values_mut() {
        differences.truncate(MAX_TABLE_ROWS);
    }
    (data, page)
}

/// Keeps the first `max` entries of `items`, and the first `max_inner`
/// entries of the inner list of each entry that it keeps. Returns, for each
/// entry that it keeps, the number of inner entries over the limit, for the
/// note of the page.
fn truncate_nested<T, U>(
    items: &mut Vec<T>,
    max: usize,
    max_inner: usize,
    inner: impl Fn(&mut T) -> &mut Vec<U>,
) -> Vec<usize> {
    items.truncate(max);
    items
        .iter_mut()
        .map(|item| {
            let list = inner(item);
            let more = list.len().saturating_sub(max_inner);
            list.truncate(max_inner);
            more
        })
        .collect()
}

/// The template `name`, rendered with `data` and the facts `page`.
fn render_page(name: &str, data: &json::Report, page: PageFacts) -> Result<String, Error> {
    render(name, None, &Page { report: data, page })
}

/// The template `name` rendered with `data`. `source` is the source of a
/// template that is not one of [`TEMPLATES`], for a test. A value that the
/// data does not have is an error, so a typo in a template does not give an
/// empty value.
pub(crate) fn render<T: Serialize>(
    name: &str,
    source: Option<&str>,
    data: &T,
) -> Result<String, Error> {
    let mut environment = Environment::new();
    environment.set_undefined_behavior(UndefinedBehavior::Strict);
    let error = |error: minijinja::Error| Error::Template {
        name: name.to_owned(),
        reason: error.to_string(),
    };
    for (template, text) in TEMPLATES {
        environment.add_template(template, text).map_err(error)?;
    }
    if let Some(source) = source {
        environment.add_template(name, source).map_err(error)?;
    }
    environment
        .get_template(name)
        .and_then(|template| template.render(Value::from(Serde(data))))
        .map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_html_template_escapes_the_text_of_a_site() {
        let data = serde_json::json!({ "text": "<b onclick=\"x()\">A</b> & B" });
        let page = render("test.html.j2", Some("<p>{{ text }}</p>"), &data).unwrap();
        assert!(!page.contains("<b"), "{page}");
        assert!(
            page.contains("&lt;b onclick=&quot;x()&quot;&gt;A&lt;"),
            "{page}"
        );
        assert!(page.contains("&amp; B"), "{page}");
    }

    #[test]
    fn a_nested_list_keeps_its_limits_and_counts_the_rest() {
        let mut items = vec![vec![1, 2, 3], vec![1], vec![1, 2, 3, 4], vec![1, 2]];
        let more = truncate_nested(&mut items, 3, 2, |item| item);
        assert_eq!(items, vec![vec![1, 2], vec![1], vec![1, 2]]);
        assert_eq!(more, vec![1, 0, 2]);
    }

    #[test]
    fn the_mojibake_table_names_the_findings_over_its_limit() {
        let data = serde_json::json!({
            "results": { "content": {
                "changed": [],
                "edited": [],
                "mojibake": [{
                    "url": "https://b.example/",
                    "on_old_page": false,
                    "findings": [{ "line": 1, "before": "a ", "text": "x", "after": " b", "repaired": "y" }],
                }],
            }},
            "page": {
                "changed": 0,
                "edited": 0,
                "max_pairs": MAX_PAGE_PAIRS,
                "max_diff_lines": MAX_DIFF_LINES,
                "max_text_kib": 1,
                "mojibake": MAX_MOJIBAKE_PAGES + 1,
                "max_mojibake_pages": MAX_MOJIBAKE_PAGES,
                "mojibake_more": [7],
            },
        });
        let page = render("_content.html.j2", None, &data).unwrap();
        assert!(
            page.contains("and 7 more findings on this page in the JSON report"),
            "{page}"
        );
        assert!(
            page.contains(&format!(
                "The page shows the first {MAX_MOJIBAKE_PAGES} of {} pages with mojibake.",
                MAX_MOJIBAKE_PAGES + 1
            )),
            "{page}"
        );
    }

    #[test]
    fn a_value_that_the_data_does_not_have_is_an_error() {
        let data = serde_json::json!({ "text": "a" });
        let error = render("test.html.j2", Some("{{ txet }}"), &data).unwrap_err();
        assert!(matches!(error, Error::Template { .. }), "{error}");
    }
}
