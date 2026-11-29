//! The HTML pages of a site comparison ([`super::Report::content_html`]).
//!
//! The templates are MiniJinja 3, embedded in the binary. They read the data
//! of the JSON report ([`super::json`]) and compute nothing, as f0003 defines.
//! So the JSON report and each page show the same results. MiniJinja escapes
//! each value of a template whose name ends in `.html.j2`, because the text
//! and the URLs come from the crawled sites.

use minijinja::value::{Serde, Value};
use minijinja::{Environment, UndefinedBehavior};
use serde::Serialize;

use super::Report;
use super::json;
use crate::Error;
use crate::content::{MAX_DIFF_LINES, MAX_TEXT_BYTES};

/// The limit of the page pairs of each section of the content diff page:
/// the `changed` pairs, and the `edited` pairs. The JSON report lists all of
/// them. A browser cannot show a page with the diffs of thousands of pairs.
pub const MAX_PAGE_PAIRS: usize = 500;

/// The name of the template of the content diff page. The extension
/// `.html` turns on the HTML escape of MiniJinja.
const CONTENT_NAME: &str = "content.html.j2";

/// The template of the content diff page (f0010).
const CONTENT_TEMPLATE: &str = include_str!("templates/content.html.j2");

/// The data of the content diff page: the JSON report, with at most
/// [`MAX_PAGE_PAIRS`] pairs in each section, and the facts that the template
/// shows about it.
#[derive(Serialize)]
struct ContentPage<'a> {
    /// The JSON report, at the root of the data.
    #[serde(flatten)]
    report: &'a json::Report,
    /// The facts about the page.
    page: PageFacts,
}

/// The facts that the content diff page shows, so that the template computes
/// nothing and has no number of its own.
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
}

/// The content diff page of `report`.
///
/// # Errors
///
/// Returns [`Error::Template`] when the template does not render. That is a
/// defect of the template: a test renders it with the fixture sites.
pub(super) fn content(report: &Report) -> Result<String, Error> {
    let mut data = json::Report::new(report);
    let content = &mut data.results.content;
    let page = PageFacts {
        changed: content.changed.len(),
        edited: content.edited.len(),
        max_pairs: MAX_PAGE_PAIRS,
        max_diff_lines: MAX_DIFF_LINES,
        max_text_kib: MAX_TEXT_BYTES / 1024,
    };
    content.changed.truncate(MAX_PAGE_PAIRS);
    content.edited.truncate(MAX_PAGE_PAIRS);
    render(
        CONTENT_NAME,
        CONTENT_TEMPLATE,
        &ContentPage {
            report: &data,
            page,
        },
    )
}

/// `template` with the name `name`, rendered with `data`. A value that the
/// data does not have is an error, so a typo in a template does not give an
/// empty value.
fn render<T: Serialize>(name: &str, template: &str, data: &T) -> Result<String, Error> {
    let mut environment = Environment::new();
    environment.set_undefined_behavior(UndefinedBehavior::Strict);
    environment
        .add_template(name, template)
        .and_then(|()| environment.get_template(name))
        .and_then(|template| template.render(Value::from(Serde(data))))
        .map_err(|error| Error::Template {
            name: name.to_owned(),
            reason: error.to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_html_template_escapes_the_text_of_a_site() {
        let data = serde_json::json!({ "text": "<b onclick=\"x()\">A</b> & B" });
        let page = render("test.html.j2", "<p>{{ text }}</p>", &data).unwrap();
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
        let error = render("test.html.j2", "{{ txet }}", &data).unwrap_err();
        assert!(matches!(error, Error::Template { .. }), "{error}");
    }
}
