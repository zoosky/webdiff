//! The HTML pages of a site comparison: the content diff page
//! ([`super::Report::content_html`], f0010) and the HTML report
//! ([`super::Report::to_html`], f0014).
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

/// The templates, by name. The pages include the partials, whose names start
/// with `_`.
const TEMPLATES: [(&str, &str); 4] = [
    ("_style.html.j2", include_str!("templates/_style.html.j2")),
    (
        "_content.html.j2",
        include_str!("templates/_content.html.j2"),
    ),
    ("content.html.j2", include_str!("templates/content.html.j2")),
    ("report.html.j2", include_str!("templates/report.html.j2")),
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
    /// `content`, or `matched`.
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
}

/// The content diff page of `report`.
///
/// # Errors
///
/// Returns [`Error::Template`] when the template does not render. That is a
/// defect of the template: a test renders it with the fixture sites.
pub(super) fn content(report: &Report) -> Result<String, Error> {
    let (data, page) = prepare(report);
    render_page("content.html.j2", &data, page)
}

/// The HTML report of `report`.
///
/// # Errors
///
/// Returns [`Error::Template`] when the template does not render, as
/// [`content`] does.
pub(super) fn report(report: &Report) -> Result<String, Error> {
    let (data, page) = prepare(report);
    render_page("report.html.j2", &data, page)
}

/// The JSON report of `report` with the limits of a page, and the facts of
/// the page.
fn prepare(report: &Report) -> (json::Report, PageFacts) {
    let mut data = json::Report::new(report);
    let results = &mut data.results;
    let class = |class: Option<FailClass>, name, label, section, count| ClassFacts {
        name,
        label,
        section,
        count,
        can_fail: class.is_some(),
        in_fail_on: class.is_some_and(|class| report.fail_on.contains(&class)),
        failing: class.is_some_and(|class| report.failing.contains(&class)),
    };
    let redirected =
        |site: &super::Crawled| site.inventory.origin().origin() != site.start.origin();
    let page = PageFacts {
        changed: results.content.changed.len(),
        edited: results.content.edited.len(),
        max_pairs: MAX_PAGE_PAIRS,
        max_diff_lines: MAX_DIFF_LINES,
        max_text_kib: MAX_TEXT_BYTES / 1024,
        max_rows: MAX_TABLE_ROWS,
        matched: results.matched.len(),
        missing: results.missing.len(),
        new: results.new.len(),
        checks: results.seo.checks.len(),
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
                None,
                "matched",
                "Matched pages",
                "matched",
                report.comparison.matched.len(),
            ),
        ],
        old_redirected: redirected(&report.old),
        new_redirected: redirected(&report.new),
    };
    results.content.changed.truncate(MAX_PAGE_PAIRS);
    results.content.edited.truncate(MAX_PAGE_PAIRS);
    results.matched.truncate(MAX_TABLE_ROWS);
    results.missing.truncate(MAX_TABLE_ROWS);
    results.new.truncate(MAX_TABLE_ROWS);
    results.seo.checks.truncate(MAX_TABLE_ROWS);
    for differences in results.seo.fields.values_mut() {
        differences.truncate(MAX_TABLE_ROWS);
    }
    (data, page)
}

/// The template `name`, rendered with `data` and the facts `page`.
fn render_page(name: &str, data: &json::Report, page: PageFacts) -> Result<String, Error> {
    render(name, None, &Page { report: data, page })
}

/// The template `name` rendered with `data`. `source` is the source of a
/// template that is not one of [`TEMPLATES`], for a test. A value that the
/// data does not have is an error, so a typo in a template does not give an
/// empty value.
fn render<T: Serialize>(name: &str, source: Option<&str>, data: &T) -> Result<String, Error> {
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
    fn a_value_that_the_data_does_not_have_is_an_error() {
        let data = serde_json::json!({ "text": "a" });
        let error = render("test.html.j2", Some("{{ txet }}"), &data).unwrap_err();
        assert!(matches!(error, Error::Template { .. }), "{error}");
    }
}
