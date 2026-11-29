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
pub mod robots;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lol_html::{element, text};
use url::Url;

use crate::html::{ElementHandlers, collapse, decode, decode_attribute, rewrite};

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
    /// Reads the fields of the HTML `html` of the page at `url`. The HTML
    /// must be UTF-8: decode a page in an other charset first. The parse
    /// decodes the HTML entities, for example `&amp;` and `&eacute;`. A
    /// relative URL of a field resolves against the first `<base href>`, or
    /// against `url`. The parse gives no error: a field that cannot be read
    /// is `None`.
    pub fn parse(html: &[u8], url: &Url) -> Self {
        let parser = MetadataParser::new();
        rewrite(html, parser.handlers(), Vec::new());
        parser.finish(url)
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

/// The parser of the SEO fields of a page: the handlers of the HTML parser,
/// and the state that they fill. [`Metadata::parse`] runs the handlers
/// alone. The crawl runs them with the handlers of the main text, so it
/// parses each page one time (f0024).
pub(crate) struct MetadataParser {
    /// The state that the handlers fill.
    state: Rc<ParseState>,
}

/// The state of a parse of the SEO fields.
#[derive(Default)]
struct ParseState {
    /// The fields as the parse reads them.
    raw: RefCell<Raw>,
    /// The number of `title` elements so far. Only the first one counts.
    titles: Cell<u32>,
    /// The number of `h1` elements so far. Only the first one counts.
    h1s: Cell<u32>,
    /// True in a JSON-LD script.
    in_json_ld: Cell<bool>,
}

impl MetadataParser {
    /// A parser with no field read.
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::default(),
        }
    }

    /// The handlers of the parse. They fill the state of this parser.
    pub(crate) fn handlers(&self) -> ElementHandlers {
        let state = || Rc::clone(&self.state);
        vec![
            element!("title", {
                let s = state();
                move |_| {
                    s.titles.set(s.titles.get() + 1);
                    Ok(())
                }
            }),
            text!("title", {
                let s = state();
                move |chunk| {
                    if s.titles.get() == 1 {
                        s.raw.borrow_mut().title.push_str(chunk.as_str());
                    }
                    Ok(())
                }
            }),
            element!("h1", {
                let s = state();
                move |_| {
                    s.h1s.set(s.h1s.get() + 1);
                    Ok(())
                }
            }),
            text!("h1", {
                let s = state();
                move |chunk| {
                    if s.h1s.get() == 1 {
                        s.raw.borrow_mut().h1.push_str(chunk.as_str());
                    }
                    Ok(())
                }
            }),
            element!("base[href]", {
                let s = state();
                move |el| {
                    let mut raw = s.raw.borrow_mut();
                    if raw.base.is_none() {
                        raw.base = el.get_attribute("href");
                    }
                    Ok(())
                }
            }),
            element!("meta[name]", {
                let s = state();
                move |el| {
                    let name = el.get_attribute("name").unwrap_or_default();
                    let content = el.get_attribute("content");
                    let mut raw = s.raw.borrow_mut();
                    let slot = match name.trim().to_ascii_lowercase().as_str() {
                        "description" => &mut raw.description,
                        "robots" => &mut raw.robots,
                        _ => return Ok(()),
                    };
                    if slot.is_none() {
                        *slot = content;
                    }
                    Ok(())
                }
            }),
            element!("meta[property]", {
                let s = state();
                move |el| {
                    let property = el.get_attribute("property").unwrap_or_default();
                    let content = el.get_attribute("content");
                    let mut raw = s.raw.borrow_mut();
                    let slot = match property.trim().to_ascii_lowercase().as_str() {
                        "og:title" => &mut raw.og_title,
                        "og:description" => &mut raw.og_description,
                        "og:image" => &mut raw.og_image,
                        _ => return Ok(()),
                    };
                    if slot.is_none() {
                        *slot = content;
                    }
                    Ok(())
                }
            }),
            element!("link[rel]", {
                let s = state();
                move |el| {
                    let rel = el
                        .get_attribute("rel")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let href = el.get_attribute("href");
                    let mut raw = s.raw.borrow_mut();
                    let mut tokens = rel.split_ascii_whitespace();
                    if tokens.clone().any(|token| token == "canonical") {
                        if raw.canonical.is_none() {
                            raw.canonical = href;
                        }
                    } else if tokens.any(|token| token == "alternate")
                        && let (Some(language), Some(href)) = (el.get_attribute("hreflang"), href)
                    {
                        raw.hreflang.push((language, href));
                    }
                    Ok(())
                }
            }),
            element!("script[type]", {
                let s = state();
                move |el| {
                    let kind = el.get_attribute("type").unwrap_or_default();
                    let json_ld = kind.trim().eq_ignore_ascii_case("application/ld+json");
                    s.in_json_ld.set(json_ld);
                    if json_ld {
                        s.raw.borrow_mut().scripts.push(String::new());
                    }
                    Ok(())
                }
            }),
            text!("script[type]", {
                let s = state();
                move |chunk| {
                    if s.in_json_ld.get()
                        && let Some(script) = s.raw.borrow_mut().scripts.last_mut()
                    {
                        script.push_str(chunk.as_str());
                    }
                    Ok(())
                }
            }),
        ]
    }

    /// The metadata of the page at `url`, from the fields that the handlers
    /// read. Call it after the parse.
    pub(crate) fn finish(self, url: &Url) -> Metadata {
        self.state.raw.take().fields(url)
    }
}

/// The fields of a page as the parse reads them: the raw text, with the HTML
/// entities, and the URLs before they resolve against the base.
#[derive(Default)]
struct Raw {
    title: String,
    h1: String,
    base: Option<String>,
    description: Option<String>,
    robots: Option<String>,
    og_title: Option<String>,
    og_description: Option<String>,
    og_image: Option<String>,
    canonical: Option<String>,
    hreflang: Vec<(String, String)>,
    scripts: Vec<String>,
}

impl Raw {
    /// The metadata of the page at `url`: the text decoded, and the URLs
    /// resolved against the base of the page.
    fn fields(self, url: &Url) -> Metadata {
        // The title and the `h1` are the text of an element. The other
        // fields are the values of attributes, with other rules for an
        // entity with no semicolon.
        let text = |raw: &str| Some(collapse(&decode(raw))).filter(|text| !text.is_empty());
        let attribute =
            |raw: &str| Some(collapse(&decode_attribute(raw))).filter(|text| !text.is_empty());
        let base = self
            .base
            .and_then(|base| url.join(decode_attribute(&base).trim()).ok())
            .unwrap_or_else(|| url.clone());
        let join = |raw: &str| base.join(decode_attribute(raw).trim()).ok();
        let mut hreflang: Vec<(String, Url)> = self
            .hreflang
            .iter()
            .filter_map(|(language, href)| {
                Some((
                    decode_attribute(language).trim().to_ascii_lowercase(),
                    join(href)?,
                ))
            })
            .collect();
        hreflang.sort();
        hreflang.dedup();
        let mut types: Vec<String> = self
            .scripts
            .iter()
            .filter_map(|script| serde_json::from_str::<serde_json::Value>(script).ok())
            .flat_map(|value| json_ld_types(&value))
            .collect();
        types.sort();
        types.dedup();
        Metadata {
            title: text(&self.title),
            description: self.description.as_deref().and_then(attribute),
            robots: self
                .robots
                .as_deref()
                .and_then(|raw| robots(&decode_attribute(raw))),
            canonical: self.canonical.as_deref().and_then(join),
            hreflang,
            h1: text(&self.h1),
            og_title: self.og_title.as_deref().and_then(attribute),
            og_description: self.og_description.as_deref().and_then(attribute),
            og_image: self.og_image.as_deref().and_then(join),
            json_ld_types: types,
        }
    }
}

/// The tokens of a meta robots value, in lower case, sorted, each one time,
/// and separated by `, `. So `Index,Follow` and `follow, index` are the same
/// value.
fn robots(value: &str) -> Option<String> {
    let mut tokens: Vec<String> = value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    tokens.sort();
    tokens.dedup();
    (!tokens.is_empty()).then(|| tokens.join(", "))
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
        assert_eq!(metadata.robots.as_deref(), Some("follow, noindex"));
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
    fn the_entities_are_decoded() {
        let page = url("https://www.old.example/");
        let metadata = Metadata::parse(
            br#"<title>Caf&eacute; &amp; Bar &#x41;&#66; &unknown; a&b</title><meta property="og:image" content="/img.png?w=1&amp;h=2">"#,
            &page,
        );

        assert_eq!(
            metadata.title.as_deref(),
            Some("Caf\u{e9} & Bar AB &unknown; a&b")
        );
        assert_eq!(
            metadata.og_image.as_ref().map(Url::as_str),
            Some("https://www.old.example/img.png?w=1&h=2")
        );
    }

    #[test]
    fn a_relative_url_resolves_against_the_base() {
        let page = url("https://www.old.example/de/produkte/x.html");
        let metadata = Metadata::parse(
            br#"<base href="https://www.old.example/"><link rel="alternate" hreflang="de" href="de/produkte/x.html">"#,
            &page,
        );

        assert_eq!(
            metadata.hreflang,
            [(
                "de".to_owned(),
                url("https://www.old.example/de/produkte/x.html")
            )]
        );
    }

    #[test]
    fn unusual_markup_does_not_stop_the_parse() {
        let metadata = Metadata::parse(
            b"<select><noscript>x</noscript></select><h1>Shop</h1>",
            &url("https://www.old.example/"),
        );

        assert_eq!(metadata.h1.as_deref(), Some("Shop"));
    }

    #[test]
    fn the_robots_tokens_compare_in_any_order() {
        let page = url("https://www.old.example/");
        let old = Metadata::parse(br#"<meta name="robots" content="index, follow">"#, &page);
        let new = Metadata::parse(br#"<meta name="robots" content="Follow,index">"#, &page);

        assert!(compare(&old, &new, |url: &Url| url.clone(), &Normalizer::new()).is_empty());
    }

    #[test]
    fn a_canonical_link_to_an_other_port_is_an_other_host() {
        let page = url("http://127.0.0.1:9712/legal.html");
        let new = Metadata::parse(
            br#"<link rel="canonical" href="http://127.0.0.1:9711/legal.html">"#,
            &page,
        );
        assert_eq!(check_page(&page, &new, None).len(), 1);

        // An other scheme of the same host is no problem.
        let page = url("https://www.new.example/legal.html");
        let new = Metadata::parse(
            br#"<link rel="canonical" href="http://www.new.example/legal.html">"#,
            &page,
        );
        assert!(check_page(&page, &new, None).is_empty());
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
