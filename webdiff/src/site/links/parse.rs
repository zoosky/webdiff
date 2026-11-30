//! The links and the assets of an HTML page (f0011).
//!
//! The crawl runs the handlers of `LinkParser` in its one parse of each
//! page (f0024), next to the handlers of the SEO fields and of the main
//! text. [`References::parse`] runs them alone.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use lol_html::element;
use url::Url;

use crate::html::{ElementHandlers, decode_attribute, rewrite};

/// What a page refers to: a link to an other page, or an asset that the
/// page loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A link (`a` and `area` with `href`).
    Link,
    /// An asset: an image, a script, a style sheet, an icon, a media file, a
    /// frame, or an object.
    Asset,
}

impl Kind {
    /// The name of the kind in the report: `link` or `asset`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Asset => "asset",
        }
    }
}

/// One URL that a page refers to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reference {
    /// The absolute URL, with no fragment.
    pub url: Url,
    /// A link or an asset.
    pub kind: Kind,
}

/// The links and the assets of one page, in the order of the page, each one
/// time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct References {
    /// The references.
    pub references: Vec<Reference>,
}

impl References {
    /// The links and the assets of the HTML `html` of the page at `url`.
    ///
    /// A relative URL resolves against the first `<base href>`, or against
    /// `url`. Only `http` and `https` URLs count: a `mailto:` link or a
    /// `data:` image does not. An empty value does not count.
    ///
    /// # Example
    ///
    /// ```
    /// use webdiff::site::links::{Kind, References};
    /// use webdiff::url::Url;
    ///
    /// let page = Url::parse("https://www.example.com/a/").unwrap();
    /// let html = br#"<a href="b.html#top">B</a><img src="/logo.png"><a href="mailto:x@example.com">x</a>"#;
    /// let found = References::parse(html, &page);
    /// let urls: Vec<(&str, Kind)> = found
    ///     .references
    ///     .iter()
    ///     .map(|reference| (reference.url.as_str(), reference.kind))
    ///     .collect();
    /// assert_eq!(
    ///     urls,
    ///     [
    ///         ("https://www.example.com/a/b.html", Kind::Link),
    ///         ("https://www.example.com/logo.png", Kind::Asset),
    ///     ]
    /// );
    /// ```
    pub fn parse(html: &[u8], url: &Url) -> Self {
        let parser = LinkParser::new();
        rewrite(html, parser.handlers(), Vec::new());
        parser.finish(url)
    }
}

/// The elements and the attributes of the references. A `srcset` has a
/// list of URLs.
const ATTRIBUTES: [(&str, &str, Kind); 16] = [
    ("a[href]", "href", Kind::Link),
    ("area[href]", "href", Kind::Link),
    ("img[src]", "src", Kind::Asset),
    ("img[srcset]", "srcset", Kind::Asset),
    ("source[src]", "src", Kind::Asset),
    ("source[srcset]", "srcset", Kind::Asset),
    ("script[src]", "src", Kind::Asset),
    ("iframe[src]", "src", Kind::Asset),
    ("embed[src]", "src", Kind::Asset),
    ("video[src]", "src", Kind::Asset),
    ("video[poster]", "poster", Kind::Asset),
    ("audio[src]", "src", Kind::Asset),
    ("track[src]", "src", Kind::Asset),
    ("object[data]", "data", Kind::Asset),
    ("input[src]", "src", Kind::Asset),
    ("link[href]", "href", Kind::Asset),
];

/// The values of `rel` of a `link` element that load an asset. A
/// `canonical` or an `alternate` link is SEO metadata, not an asset.
const ASSET_RELS: [&str; 7] = [
    "stylesheet",
    "icon",
    "apple-touch-icon",
    "mask-icon",
    "preload",
    "modulepreload",
    "manifest",
];

/// The parser of the links and the assets of a page: the handlers of the
/// HTML parser, and the state that they fill.
pub(crate) struct LinkParser {
    /// The state that the handlers fill.
    state: Rc<RefCell<Raw>>,
}

/// The references of a page as the parse reads them: the raw values, before
/// they resolve against the base.
#[derive(Default)]
struct Raw {
    /// The value of the first `<base href>`.
    base: Option<String>,
    /// The value of each attribute, with its kind, and true for a `srcset`.
    values: Vec<(String, Kind, bool)>,
}

impl LinkParser {
    /// A parser with no reference read.
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::default(),
        }
    }

    /// The handlers of the parse. They fill the state of this parser.
    pub(crate) fn handlers(&self) -> ElementHandlers {
        let mut handlers = vec![element!("base[href]", {
            let state = Rc::clone(&self.state);
            move |el| {
                let mut raw = state.borrow_mut();
                if raw.base.is_none() {
                    raw.base = el.get_attribute("href");
                }
                Ok(())
            }
        })];
        for (selector, attribute, kind) in ATTRIBUTES {
            let state = Rc::clone(&self.state);
            handlers.push(element!(selector, move |el| {
                if el.tag_name() == "link" {
                    let rel = el
                        .get_attribute("rel")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if !rel
                        .split_ascii_whitespace()
                        .any(|token| ASSET_RELS.contains(&token))
                    {
                        return Ok(());
                    }
                }
                if let Some(value) = el.get_attribute(attribute) {
                    state
                        .borrow_mut()
                        .values
                        .push((value, kind, attribute == "srcset"));
                }
                Ok(())
            }));
        }
        handlers
    }

    /// The references of the page at `url`, from the values that the
    /// handlers read. Call it after the parse.
    pub(crate) fn finish(self, url: &Url) -> References {
        let raw = self.state.take();
        let base = raw
            .base
            .and_then(|base| url.join(decode_attribute(&base).trim()).ok())
            .unwrap_or_else(|| url.clone());
        let mut seen = HashSet::new();
        let mut references = Vec::new();
        for (value, kind, srcset) in raw.values {
            let value = decode_attribute(&value);
            let values: Vec<&str> = if srcset {
                srcset_urls(&value)
            } else {
                vec![value.trim()]
            };
            for value in values.into_iter().filter(|value| !value.is_empty()) {
                let Ok(mut target) = base.join(value) else {
                    continue;
                };
                if !matches!(target.scheme(), "http" | "https") {
                    continue;
                }
                target.set_fragment(None);
                let reference = Reference { url: target, kind };
                if seen.insert(reference.clone()) {
                    references.push(reference);
                }
            }
        }
        References { references }
    }
}

/// The URLs of the `srcset` value `value`, as the HTML standard reads them.
/// A candidate is a URL up to white space, with its trailing commas removed,
/// and then optional descriptors such as `2x` or `640w`, up to a comma. A URL
/// can contain a comma, for example `data:image/gif;base64,R0lG` or
/// `/upload/w_300,h_200/a.jpg`. A comma in parentheses of a descriptor does
/// not end it.
fn srcset_urls(value: &str) -> Vec<&str> {
    let is_space = |c: char| c.is_ascii_whitespace();
    let mut urls = Vec::new();
    let mut rest = value;
    loop {
        rest = rest.trim_start_matches(|c: char| is_space(c) || c == ',');
        if rest.is_empty() {
            break;
        }
        let end = rest.find(is_space).unwrap_or(rest.len());
        let (url, after) = rest.split_at(end);
        let trimmed = url.trim_end_matches(',');
        if !trimmed.is_empty() {
            urls.push(trimmed);
        }
        rest = after;
        if trimmed.len() < url.len() {
            // A URL that ends with a comma has no descriptors.
            continue;
        }
        // Skip the descriptors, up to a comma outside parentheses.
        let mut depth = 0_u32;
        let mut stop = rest.len();
        for (index, c) in rest.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    stop = index + 1;
                    break;
                }
                _ => {}
            }
        }
        rest = &rest[stop..];
    }
    urls
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(html: &str) -> Vec<(String, Kind)> {
        let page = Url::parse("https://www.example.com/dir/page.html").unwrap();
        References::parse(html.as_bytes(), &page)
            .references
            .into_iter()
            .map(|reference| (reference.url.to_string(), reference.kind))
            .collect()
    }

    #[test]
    fn the_parse_finds_each_kind_of_reference() {
        let found = parse(
            r#"<html><head>
            <link rel="stylesheet" href="/style.css">
            <link rel="canonical" href="/canonical.html">
            <link rel="shortcut icon" href="/favicon.ico">
            <script src="app.js"></script>
            </head><body>
            <a href="other.html">o</a>
            <a href="/dir/page.html#top">self</a>
            <img src="/a.png" srcset="/a-1.png 1x, /a-2.png 2x">
            <picture><source srcset="/b.webp"></picture>
            <video src="/v.mp4" poster="/v.jpg"><track src="/v.vtt"></video>
            <iframe src="https://video.example/embed"></iframe>
            <map><area href="/area.html"></map>
            </body></html>"#,
        );
        let link = |url: &str| (url.to_owned(), Kind::Link);
        let asset = |url: &str| (url.to_owned(), Kind::Asset);
        assert_eq!(
            found,
            [
                asset("https://www.example.com/style.css"),
                asset("https://www.example.com/favicon.ico"),
                asset("https://www.example.com/dir/app.js"),
                link("https://www.example.com/dir/other.html"),
                link("https://www.example.com/dir/page.html"),
                asset("https://www.example.com/a.png"),
                asset("https://www.example.com/a-1.png"),
                asset("https://www.example.com/a-2.png"),
                asset("https://www.example.com/b.webp"),
                asset("https://www.example.com/v.mp4"),
                asset("https://www.example.com/v.jpg"),
                asset("https://www.example.com/v.vtt"),
                asset("https://video.example/embed"),
                link("https://www.example.com/area.html"),
            ]
        );
    }

    #[test]
    fn a_srcset_url_can_contain_a_comma() {
        assert_eq!(
            srcset_urls(
                "data:image/gif;base64,R0lGOD,lh 1x, /upload/w_300,h_200/a.jpg 300w,/b.jpg,/c.jpg 2x (a, b),  /d.jpg"
            ),
            // With no white space after its comma, `/b.jpg,/c.jpg` is one
            // URL, as in a browser.
            [
                "data:image/gif;base64,R0lGOD,lh",
                "/upload/w_300,h_200/a.jpg",
                "/b.jpg,/c.jpg",
                "/d.jpg"
            ]
        );
        // A data URL does not count, and gives no other piece.
        let found = parse(r#"<img srcset="data:image/gif;base64,R0lGODlhAQABAIAAAP,AAAA 1x">"#);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_reference_resolves_against_the_base_and_comes_one_time() {
        let found = parse(
            r#"<base href="https://cdn.example/x/"><img src="a.png"><img src="a.png#1">
            <a href="a.png">a</a><a href="mailto:x@example.com">m</a><img src="data:image/png;base64,AA">
            <a href="">empty</a><a href="javascript:void(0)">js</a><a href="/q?a=1&amp;b=2">q</a>"#,
        );
        assert_eq!(
            found,
            [
                ("https://cdn.example/x/a.png".to_owned(), Kind::Asset),
                ("https://cdn.example/x/a.png".to_owned(), Kind::Link),
                ("https://cdn.example/q?a=1&b=2".to_owned(), Kind::Link),
            ]
        );
    }
}
