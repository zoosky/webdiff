//! The HTML pages of a site comparison ([`super::Report::content_html`]).
//!
//! The templates are MiniJinja 3, embedded in the binary. They read the data
//! of the JSON report ([`super::json`]) and compute nothing, as f0003 defines.
//! So the JSON report and each page show the same results. MiniJinja escapes
//! each value of a template whose name ends in `.html.j2`, because the text
//! and the URLs come from the crawled sites.

use minijinja::value::{Serde, Value};
use minijinja::{Environment, UndefinedBehavior};

use super::Report;
use super::json;
use crate::Error;

/// The name of the template of the content diff page. The extension
/// `.html` turns on the HTML escape of MiniJinja.
const CONTENT_NAME: &str = "content.html.j2";

/// The template of the content diff page (f0010).
const CONTENT_TEMPLATE: &str = include_str!("templates/content.html.j2");

/// The content diff page of `report`.
///
/// # Errors
///
/// Returns [`Error::Template`] when the template does not render. That is a
/// defect of the template: a test renders it with the fixture sites.
pub(super) fn content(report: &Report) -> Result<String, Error> {
    render(CONTENT_NAME, CONTENT_TEMPLATE, &json::Report::new(report))
}

/// `template` with the name `name`, rendered with `data`. A value that the
/// data does not have is an error, so a typo in a template does not give an
/// empty value.
fn render<T: serde::Serialize>(name: &str, template: &str, data: &T) -> Result<String, Error> {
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
