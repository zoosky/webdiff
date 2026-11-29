//! The SEO metadata of a page, and the comparison of an old page with its new
//! page (f0009).
//!
//! A migration can keep each URL and still lose its search rankings: a title
//! changes, a canonical link points to the old host, or a `noindex` of a
//! staging site stays on the new site. [`Metadata::parse`] reads the fields
//! of a page, [`compare`] gives the differences of a page pair, and
//! [`check_page`] and [`duplicate_titles`] find problems of the new site.
//!
//! The module needs the Cargo feature `seo`.
//!
//! # Example
//!
//! ```
//! use webdiff::inventory::Normalizer;
//! use webdiff::seo::{self, Change, Field, Metadata};
//! use webdiff::url::Url;
//!
//! let old_url = Url::parse("https://www.old.example/about.html").unwrap();
//! let new_url = Url::parse("https://www.new.example/about.html").unwrap();
//! let old = Metadata::parse(b"<title>About us</title>", &old_url);
//! let new = Metadata::parse(b"<title>About the shop</title>", &new_url);
//!
//! let differences = seo::compare(&old, &new, |url: &Url| url.clone(), &Normalizer::new());
//! assert_eq!(differences.len(), 1);
//! assert_eq!(differences[0].field, Field::Title);
//! assert_eq!(differences[0].change, Change::Changed);
//! ```

mod checks;
mod compare;

use std::cell::{Cell, RefCell};

use lol_html::{HtmlRewriter, Settings, element, text};
use url::Url;

pub use checks::{Check, Problem, check_page, duplicate_titles};
pub use compare::{Change, Difference, Field, compare};

/// The SEO fields of one page. A field that the page does not have is `None`
/// or empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// The text of the first `<title>`, with its spaces collapsed.
    pub title: Option<String>,
    /// The content of `<meta name="description">`.
    pub description: Option<String>,
    /// The content of `<meta name="robots">`, in lower case.
    pub robots: Option<String>,
    /// The URL of `<link rel="canonical">`.
    pub canonical: Option<Url>,
    /// The links of `<link rel="alternate" hreflang>`: the language, in lower
    /// case, and the URL, sorted.
    pub hreflang: Vec<(String, Url)>,
    /// The text of the first `<h1>`, with its spaces collapsed.
    pub h1: Option<String>,
    /// The content of `<meta property="og:title">`.
    pub og_title: Option<String>,
    /// The content of `<meta property="og:description">`.
    pub og_description: Option<String>,
    /// The URL of `<meta property="og:image">`.
    pub og_image: Option<Url>,
    /// The `@type` values of the JSON-LD blocks
    /// (`<script type="application/ld+json">`), sorted, each one time.
    pub json_ld_types: Vec<String>,
}

impl Metadata {
    /// Reads the fields of the HTML `html` of the page at `url`. A relative
    /// URL of a field resolves against `url`. The parse gives no error: a
    /// field that cannot be read is `None`, and HTML that is not valid gives
    /// the fields before the error.
    pub fn parse(html: &[u8], url: &Url) -> Self {
        let fields = RefCell::new(Metadata::default());
        let title = RefCell::new(String::new());
        let titles = Cell::new(0_u32);
        let h1 = RefCell::new(String::new());
        let h1s = Cell::new(0_u32);
        let scripts: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let in_json_ld = Cell::new(false);
        let join = |href: Option<String>| href.and_then(|href| url.join(href.trim()).ok());
        let handlers = vec![
            element!("title", |_| {
                titles.set(titles.get() + 1);
                Ok(())
            }),
            text!("title", |chunk| {
                if titles.get() == 1 {
                    title.borrow_mut().push_str(chunk.as_str());
                }
                Ok(())
            }),
            element!("h1", |_| {
                h1s.set(h1s.get() + 1);
                Ok(())
            }),
            text!("h1", |chunk| {
                if h1s.get() == 1 {
                    h1.borrow_mut().push_str(chunk.as_str());
                }
                Ok(())
            }),
            element!("meta[name]", |el| {
                let name = el
                    .get_attribute("name")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let content = el.get_attribute("content");
                let mut fields = fields.borrow_mut();
                match name.trim() {
                    "description" if fields.description.is_none() => {
                        fields.description = content.map(|text| collapse(&text));
                    }
                    "robots" if fields.robots.is_none() => {
                        fields.robots = content.map(|text| collapse(&text).to_ascii_lowercase());
                    }
                    _ => {}
                }
                Ok(())
            }),
            element!("meta[property]", |el| {
                let property = el
                    .get_attribute("property")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let content = el.get_attribute("content");
                let mut fields = fields.borrow_mut();
                match property.trim() {
                    "og:title" if fields.og_title.is_none() => {
                        fields.og_title = content.map(|text| collapse(&text));
                    }
                    "og:description" if fields.og_description.is_none() => {
                        fields.og_description = content.map(|text| collapse(&text));
                    }
                    "og:image" if fields.og_image.is_none() => fields.og_image = join(content),
                    _ => {}
                }
                Ok(())
            }),
            element!("link[rel]", |el| {
                let rel = el
                    .get_attribute("rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let href = join(el.get_attribute("href"));
                let mut fields = fields.borrow_mut();
                let mut tokens = rel.split_ascii_whitespace();
                if tokens.clone().any(|token| token == "canonical") && fields.canonical.is_none() {
                    fields.canonical = href;
                } else if tokens.any(|token| token == "alternate")
                    && let (Some(language), Some(href)) = (el.get_attribute("hreflang"), href)
                {
                    fields
                        .hreflang
                        .push((language.trim().to_ascii_lowercase(), href));
                }
                Ok(())
            }),
            element!("script[type]", |el| {
                let kind = el.get_attribute("type").unwrap_or_default();
                let json_ld = kind.trim().eq_ignore_ascii_case("application/ld+json");
                in_json_ld.set(json_ld);
                if json_ld {
                    scripts.borrow_mut().push(String::new());
                }
                Ok(())
            }),
            text!("script[type]", |chunk| {
                if in_json_ld.get()
                    && let Some(script) = scripts.borrow_mut().last_mut()
                {
                    script.push_str(chunk.as_str());
                }
                Ok(())
            }),
        ];
        // The rewriter holds the handlers, and with them the borrows of the
        // fields, until the end of this block.
        {
            let mut rewriter = HtmlRewriter::new(
                Settings {
                    element_content_handlers: handlers,
                    ..Settings::new()
                },
                |_: &[u8]| {},
            );
            // HTML that is not valid stops the parse. The fields that the
            // parse read before stay.
            if rewriter.write(html).is_ok() {
                let _ = rewriter.end();
            }
        }

        let mut fields = fields.into_inner();
        fields.title = Some(collapse(&title.into_inner())).filter(|text| !text.is_empty());
        fields.h1 = Some(collapse(&h1.into_inner())).filter(|text| !text.is_empty());
        fields.hreflang.sort();
        fields.hreflang.dedup();
        let mut types: Vec<String> = scripts
            .into_inner()
            .iter()
            .filter_map(|script| serde_json::from_str::<serde_json::Value>(script).ok())
            .flat_map(|value| json_ld_types(&value))
            .collect();
        types.sort();
        types.dedup();
        fields.json_ld_types = types;
        fields
    }

    /// True when the meta robots value forbids the index: `noindex` or
    /// `none`.
    pub fn noindex(&self) -> bool {
        self.robots.as_deref().is_some_and(|robots| {
            robots
                .split(|c: char| c == ',' || c.is_whitespace())
                .any(|token| token == "noindex" || token == "none")
        })
    }
}

/// The `@type` values of a JSON-LD value: of the value, of each item of an
/// array, and of each item of an `@graph`.
fn json_ld_types(value: &serde_json::Value) -> Vec<String> {
    let mut types = Vec::new();
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                types.extend(json_ld_types(item));
            }
        }
        serde_json::Value::Object(object) => {
            match object.get("@type") {
                Some(serde_json::Value::String(kind)) => types.push(kind.clone()),
                Some(serde_json::Value::Array(kinds)) => types.extend(
                    kinds
                        .iter()
                        .filter_map(|kind| kind.as_str().map(str::to_owned)),
                ),
                _ => {}
            }
            if let Some(graph) = object.get("@graph") {
                types.extend(json_ld_types(graph));
            }
        }
        _ => {}
    }
    types
}

/// `text` with each run of white space as one space, and no space at the
/// start and the end.
fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Normalizer;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    const PAGE: &str = r#"<!doctype html>
<html><head>
  <title>  About
     us </title>
  <meta name="Description" content="The shop">
  <meta name="robots" content="NOINDEX, follow">
  <link rel="canonical" href="/about.html">
  <link rel="alternate" hreflang="DE" href="/de/about.html">
  <link rel="alternate" hreflang="en" href="https://www.old.example/about.html">
  <meta property="og:title" content="About">
  <meta property="og:image" content="/img/about.png">
  <script type="application/ld+json">{"@type": "Organization"}</script>
  <script type="application/ld+json">{"@graph": [{"@type": ["WebPage", "AboutPage"]}]}</script>
  <script>var x = {"@type": "NotJsonLd"};</script>
  <title>Second title</title>
</head><body><h1>About <em>the</em> shop</h1><h1>Two</h1></body></html>"#;

    #[test]
    fn the_fields_of_a_page() {
        let metadata = Metadata::parse(PAGE.as_bytes(), &url("https://www.old.example/about.html"));

        assert_eq!(metadata.title.as_deref(), Some("About us"));
        assert_eq!(metadata.description.as_deref(), Some("The shop"));
        assert_eq!(metadata.robots.as_deref(), Some("noindex, follow"));
        assert!(metadata.noindex());
        assert_eq!(
            metadata.canonical.as_ref().map(Url::as_str),
            Some("https://www.old.example/about.html")
        );
        assert_eq!(
            metadata.hreflang,
            [
                (
                    "de".to_owned(),
                    url("https://www.old.example/de/about.html")
                ),
                ("en".to_owned(), url("https://www.old.example/about.html")),
            ]
        );
        assert_eq!(metadata.h1.as_deref(), Some("About the shop"));
        assert_eq!(metadata.og_title.as_deref(), Some("About"));
        assert_eq!(metadata.og_description, None);
        assert_eq!(
            metadata.og_image.as_ref().map(Url::as_str),
            Some("https://www.old.example/img/about.png")
        );
        assert_eq!(
            metadata.json_ld_types,
            ["AboutPage", "Organization", "WebPage"]
        );
    }

    #[test]
    fn a_page_with_no_fields_gives_none() {
        let metadata = Metadata::parse(b"<p>no head</p>", &url("https://www.old.example/"));

        assert_eq!(metadata, Metadata::default());
        assert!(!metadata.noindex());
    }

    #[test]
    fn the_url_fields_compare_after_the_mapping() {
        let old_url = url("https://www.old.example/de/produkte/");
        let new_url = url("https://www.new.example/de/products/");
        let old = Metadata::parse(
            br#"<link rel="canonical" href="/de/produkte/"><title>Produkte</title>"#,
            &old_url,
        );
        let new = Metadata::parse(
            br#"<link rel="canonical" href="/de/products/"><title>Produkte</title>"#,
            &new_url,
        );
        let expected = |url: &Url| {
            let mut mapped = url.clone();
            let _ = mapped.set_host(Some("www.new.example"));
            if mapped.path() == "/de/produkte/" {
                mapped.set_path("/de/products/");
            }
            mapped
        };

        assert!(compare(&old, &new, expected, &Normalizer::new()).is_empty());
        // With no mapping, the canonical links differ.
        let differences = compare(&old, &new, |url: &Url| url.clone(), &Normalizer::new());
        assert_eq!(differences.len(), 1);
        assert_eq!(differences[0].field, Field::Canonical);
    }

    #[test]
    fn a_field_can_be_changed_missing_or_new() {
        let page = url("https://www.new.example/");
        let old = Metadata::parse(
            br#"<title>A</title><meta name="description" content="D">"#,
            &page,
        );
        let new = Metadata::parse(br#"<title>B</title><h1>H</h1>"#, &page);

        let differences = compare(&old, &new, |url: &Url| url.clone(), &Normalizer::new());

        let summary: Vec<(&str, &str)> = differences
            .iter()
            .map(|difference| (difference.field.name(), difference.change.name()))
            .collect();
        assert_eq!(
            summary,
            [
                ("title", "changed"),
                ("description", "missing_on_new"),
                ("h1", "new_on_new")
            ]
        );
    }

    #[test]
    fn the_checks_of_a_page_of_the_new_site() {
        let page = url("https://staging.new.example/legal.html");
        let new = Metadata::parse(
            br#"<link rel="canonical" href="https://www.old.example/legal.html"><meta name="robots" content="noindex">"#,
            &page,
        );
        let indexed = Metadata::default();

        let checks: Vec<Check> = check_page(&page, &new, Some(&indexed))
            .iter()
            .map(|problem| problem.check)
            .collect();
        assert_eq!(checks, [Check::CanonicalOtherHost, Check::Noindex]);

        // A new page with noindex, and an old page with noindex too.
        assert!(
            check_page(
                &page,
                &Metadata {
                    canonical: None,
                    ..new.clone()
                },
                None
            )
            .is_empty()
        );
        assert!(
            check_page(
                &page,
                &Metadata {
                    canonical: None,
                    ..new.clone()
                },
                Some(&new)
            )
            .is_empty()
        );
    }

    #[test]
    fn two_pages_with_one_title_are_a_duplicate() {
        let (a, b, c) = (
            url("https://n.example/a"),
            url("https://n.example/b"),
            url("https://n.example/c"),
        );
        let shop = Metadata {
            title: Some("Shop".to_owned()),
            ..Metadata::default()
        };
        let other = Metadata {
            title: Some("Other".to_owned()),
            ..Metadata::default()
        };

        let duplicates = duplicate_titles([(&b, &shop), (&c, &other), (&a, &shop)]);

        assert_eq!(duplicates, [("Shop".to_owned(), vec![a, b])]);
    }
}
