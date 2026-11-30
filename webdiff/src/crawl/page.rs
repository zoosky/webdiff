//! The parse of the HTML of one crawled page: its SEO metadata, its main
//! text, and its links and assets (f0011), in one pass of the parser
//! (f0024).
//!
//! [`Metadata::parse`] and [`Text::extract`] each parse the page alone. The
//! crawl needs both for each page of a site comparison, so it gives the
//! handlers of both parsers to one parse. The tokenizer of the HTML runs one
//! time, not two.

use url::Url;

#[cfg(feature = "content")]
use crate::content::{Selectors, Text, TextParser};
use crate::html::rewrite;
#[cfg(feature = "seo")]
use crate::seo::{Metadata, MetadataParser};
#[cfg(feature = "seo")]
use crate::site::links::{LinkParser, References};

/// What the crawl reads from each page.
pub(super) struct Readers<'a> {
    /// True when the crawl reads the SEO metadata.
    #[cfg(feature = "seo")]
    pub metadata: bool,
    /// The selectors of the main text, when the crawl reads the text.
    #[cfg(feature = "content")]
    pub selectors: Option<&'a Selectors>,
    /// True when the crawl reads the links and the assets (f0011).
    #[cfg(feature = "seo")]
    pub links: bool,
    /// The lifetime of the selectors, also with no feature `content`.
    pub _selectors: std::marker::PhantomData<&'a ()>,
}

impl Readers<'_> {
    /// True when the crawl reads something from each page, so it needs the
    /// HTML of the page.
    pub(super) fn any(&self) -> bool {
        #[cfg_attr(not(all(feature = "seo", feature = "content")), allow(unused_mut))]
        let mut any = false;
        #[cfg(feature = "seo")]
        {
            any |= self.metadata || self.links;
        }
        #[cfg(feature = "content")]
        {
            any |= self.selectors.is_some();
        }
        any
    }
}

/// What the crawl read from one page.
pub(super) struct Read {
    /// The SEO metadata, when the crawl reads it.
    #[cfg(feature = "seo")]
    pub metadata: Option<Metadata>,
    /// The main text, when the crawl reads it.
    #[cfg(feature = "content")]
    pub text: Option<Text>,
    /// The links and the assets, when the crawl reads them.
    #[cfg(feature = "seo")]
    pub references: Option<References>,
}

/// Reads the HTML `html` of the page at `location` in one parse, with
/// `readers`: its metadata, its main text, or both.
pub(super) fn read(html: &[u8], location: &Url, readers: &Readers<'_>) -> Read {
    let mut elements = Vec::new();
    #[cfg_attr(not(feature = "content"), allow(unused_mut))]
    let mut documents = Vec::new();
    #[cfg(feature = "seo")]
    let seo = readers.metadata.then(MetadataParser::new);
    #[cfg(feature = "seo")]
    if let Some(parser) = &seo {
        elements.extend(parser.handlers());
    }
    #[cfg(feature = "seo")]
    let links = readers.links.then(LinkParser::new);
    #[cfg(feature = "seo")]
    if let Some(parser) = &links {
        elements.extend(parser.handlers());
    }
    #[cfg(feature = "content")]
    let text = readers.selectors.map(|selectors| {
        let parser = TextParser::new();
        let (handlers, document) = parser.handlers(selectors);
        elements.extend(handlers);
        documents.push(document);
        parser
    });
    // A page with nothing to read needs no parse.
    if !elements.is_empty() {
        rewrite(html, elements, documents);
    }
    #[cfg(not(feature = "seo"))]
    let _ = location;
    Read {
        #[cfg(feature = "seo")]
        metadata: seo.map(|parser| parser.finish(location)),
        #[cfg(feature = "content")]
        text: text.map(TextParser::finish),
        #[cfg(feature = "seo")]
        references: links.map(|parser| parser.finish(location)),
    }
}

#[cfg(all(test, feature = "seo", feature = "content"))]
mod tests {
    use super::*;

    const PAGES: [&str; 4] = [
        "<html><head><title>Shop</title><meta name=\"description\" content=\"A shop\">\
         <link rel=\"canonical\" href=\"/a.html\"><script type=\"application/ld+json\">\
         {\"@type\": \"Organization\"}</script></head><body><nav>Home</nav><main><h1>Größe</h1>\
         <p>Call us from <b>Monday</b> to Friday.</p><script>let x = 1;</script></main>\
         </body></html>",
        "<title>No main</title><h1>Head</h1><div><p>Text</p></div><footer>Imprint</footer>",
        "<main><p>One<p>Two<ul><li>Three</ul></main><title>Late title</title>",
        "",
    ];

    #[test]
    fn one_parse_reads_what_the_two_parses_read() {
        let url = Url::parse("https://www.example.com/a.html").unwrap();
        let selectors = Selectors::default();
        let readers = Readers {
            metadata: true,
            selectors: Some(&selectors),
            links: true,
            _selectors: std::marker::PhantomData,
        };
        for html in PAGES {
            let read = read(html.as_bytes(), &url, &readers);
            assert_eq!(
                read.metadata,
                Some(Metadata::parse(html.as_bytes(), &url)),
                "{html}"
            );
            assert_eq!(
                read.text,
                Some(Text::extract(html.as_bytes(), &selectors)),
                "{html}"
            );
            assert_eq!(
                read.references,
                Some(References::parse(html.as_bytes(), &url)),
                "{html}"
            );
        }
    }

    #[test]
    fn a_crawl_with_no_reader_reads_nothing() {
        let url = Url::parse("https://www.example.com/").unwrap();
        let readers = Readers {
            metadata: false,
            selectors: None,
            links: false,
            _selectors: std::marker::PhantomData,
        };
        assert!(!readers.any());
        let read = read(PAGES[0].as_bytes(), &url, &readers);
        assert!(read.metadata.is_none() && read.text.is_none() && read.references.is_none());
    }
}
