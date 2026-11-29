//! The extraction of the main text of a page ([`super::Text::extract`]).
//!
//! The parser `lol_html` streams the HTML, and it builds no tree. So the
//! extraction records events with their byte position in the HTML:
//!
//! - each text chunk, with its raw text,
//! - the chunks in the main element, in a removed element, and in a landmark
//!   element (`header`, `nav`, `footer`, `aside`),
//! - each start and end of a block element, which ends a line.
//!
//! After the parse, the chunks and the breaks in the order of their
//! positions give the lines. The parser calls no end tag handler for an
//! element that closes implicitly, for example a `p` with no `</p>`. A depth
//! counter would then stay wrong for the rest of the page. The positions
//! need no counter: the parser itself tells which element a chunk is in.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use lol_html::html_content::{Element, EndTag, TextChunk};
use lol_html::{DocumentContentHandlers, ElementContentHandlers, HtmlRewriter, Selector, Settings};

use super::{MAX_TEXT_BYTES, Selectors, Source, Text};
use crate::html::{collapse, decode};

/// The elements that start and end a line. The list has the block elements
/// of HTML, and the cells and items of tables and lists.
const BLOCKS: &str = "address, article, aside, blockquote, br, caption, dd, details, dialog, \
    div, dl, dt, fieldset, figcaption, figure, footer, form, h1, h2, h3, h4, h5, h6, header, \
    hgroup, hr, legend, li, main, nav, ol, option, p, pre, section, summary, table, tbody, td, \
    tfoot, th, thead, tr, ul";

/// The elements whose text is never part of the main text.
const ALWAYS_REMOVED: &str = "script, style, noscript, template, title";

/// The elements that the `body` fallback removes. A redesign changes these
/// parts of a page first.
const LANDMARKS: &str = "header, nav, footer, aside";

/// The kinds of elements whose text chunks the parse marks.
#[derive(Clone, Copy)]
enum Mark {
    /// An element of the main selector.
    Main,
    /// An element that is always removed, or an excluded element.
    Removed,
    /// A landmark element, which the `body` fallback removes.
    Landmark,
}

/// The events of one parse.
#[derive(Default)]
struct Events {
    /// Each text chunk that is not empty: its byte position and its raw text.
    chunks: Vec<(usize, String)>,
    /// The positions of the chunks in an element of the main selector.
    main: HashSet<usize>,
    /// The positions of the chunks in an element that is always removed, or
    /// in an excluded element.
    removed: HashSet<usize>,
    /// The positions of the chunks in a landmark element.
    landmark: HashSet<usize>,
    /// The positions of the starts and the ends of the block elements, in
    /// the order of the document.
    breaks: Vec<usize>,
    /// True when an element matched the main selector.
    main_found: bool,
}

/// The main text of `html`, with `selectors` (see [`Text::extract`]).
pub(super) fn extract(html: &[u8], selectors: &Selectors) -> Text {
    let events = Rc::new(RefCell::new(Events::default()));
    parse(html, selectors, &events);
    let events = events.take();
    let source = if events.main_found {
        Source::Main
    } else {
        Source::Body
    };
    let (lines, truncated) = lines(&events, source);
    Text {
        lines,
        source,
        truncated,
    }
}

/// Parses `html`, and records its events in `events`.
fn parse(html: &[u8], selectors: &Selectors, events: &Rc<RefCell<Events>>) {
    // `Selectors::new` checked each selector. A selector that does not parse
    // here has no handler.
    let parse = |selector: &str| selector.parse::<Selector>().ok();
    let mut handlers = Vec::new();

    // A set of chunk positions for each kind of element.
    let mark = |selector: &str, kind: Mark| {
        let events = Rc::clone(events);
        parse(selector).map(|selector| {
            (
                Cow::Owned(selector),
                ElementContentHandlers::default().text(move |chunk: &mut TextChunk<'_>| {
                    if !chunk.as_str().is_empty() {
                        let mut events = events.borrow_mut();
                        let set = match kind {
                            Mark::Main => &mut events.main,
                            Mark::Removed => &mut events.removed,
                            Mark::Landmark => &mut events.landmark,
                        };
                        set.insert(position(chunk));
                    }
                    Ok(())
                }),
            )
        })
    };
    handlers.extend(mark(ALWAYS_REMOVED, Mark::Removed));
    for selector in selectors.exclude() {
        handlers.extend(mark(selector, Mark::Removed));
    }
    handlers.extend(mark(LANDMARKS, Mark::Landmark));
    if let Some((selector, content)) = mark(selectors.main(), Mark::Main) {
        let found = Rc::clone(events);
        handlers.push((
            selector,
            content.element(move |_: &mut Element<'_, '_>| {
                found.borrow_mut().main_found = true;
                Ok(())
            }),
        ));
    }

    // A break at the start and at the end of each block element.
    if let Some(blocks) = parse(BLOCKS) {
        let starts = Rc::clone(events);
        handlers.push((
            Cow::Owned(blocks),
            ElementContentHandlers::default().element(move |element: &mut Element<'_, '_>| {
                starts
                    .borrow_mut()
                    .breaks
                    .push(element.source_location().bytes().start);
                if let Some(handlers) = element.end_tag_handlers() {
                    let ends = Rc::clone(&starts);
                    handlers.push(Box::new(move |end: &mut EndTag<'_>| {
                        ends.borrow_mut()
                            .breaks
                            .push(end.source_location().bytes().start);
                        Ok(())
                    }));
                }
                Ok(())
            }),
        ));
    }

    let text = Rc::clone(events);
    let document = DocumentContentHandlers::default().text(move |chunk: &mut TextChunk<'_>| {
        let raw = chunk.as_str();
        if !raw.is_empty() {
            let at = position(chunk);
            text.borrow_mut().chunks.push((at, raw.to_owned()));
        }
        Ok(())
    });

    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: handlers,
            document_content_handlers: vec![document],
            // The strict mode stops at markup that a rewrite cannot handle
            // safely. The extraction only reads, so it goes on.
            strict: false,
            ..Settings::new()
        },
        |_: &[u8]| {},
    );
    // A parse error stops the parse. The events before the error stay.
    if rewriter.write(html).is_ok() {
        let _ = rewriter.end();
    }
}

/// The byte position of `chunk` in the HTML.
fn position(chunk: &TextChunk<'_>) -> usize {
    chunk.source_location().bytes().start
}

/// The lines of the text of `source`, and true when the text was longer
/// than [`MAX_TEXT_BYTES`].
fn lines(events: &Events, source: Source) -> (Vec<String>, bool) {
    let keep = |at: &usize| {
        !events.removed.contains(at)
            && match source {
                Source::Main => events.main.contains(at),
                Source::Body => !events.landmark.contains(at),
            }
    };
    let mut lines = Vec::new();
    let mut bytes = 0;
    let mut raw = String::new();
    // Ends the line in `raw`. False when the text reached the limit.
    let mut flush = |raw: &mut String, lines: &mut Vec<String>| -> bool {
        let line = collapse(&decode(raw));
        raw.clear();
        if line.is_empty() {
            return true;
        }
        bytes += line.len();
        if bytes > MAX_TEXT_BYTES {
            return false;
        }
        lines.push(line);
        true
    };
    let mut breaks = events.breaks.iter().copied().peekable();
    for (at, chunk) in &events.chunks {
        while breaks.next_if(|position| position <= at).is_some() {
            if !flush(&mut raw, &mut lines) {
                return (lines, true);
            }
        }
        if keep(at) {
            raw.push_str(chunk);
        }
    }
    let complete = flush(&mut raw, &mut lines);
    (lines, !complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(html: &str) -> Text {
        Text::extract(html.as_bytes(), &Selectors::default())
    }

    fn lines(html: &str) -> Vec<String> {
        text(html).lines().to_vec()
    }

    #[test]
    fn each_block_element_is_one_line() {
        let html = "<main><h1>Contact</h1><p>Call us from <b>Monday</b> to Friday.</p>\
            <ul><li>Phone</li><li>Mail</li></ul></main>";
        assert_eq!(
            lines(html),
            ["Contact", "Call us from Monday to Friday.", "Phone", "Mail"]
        );
    }

    #[test]
    fn the_text_comes_from_the_main_element() {
        let page = text("<nav>Home</nav><main><p>Body text</p></main><footer>Imprint</footer>");
        assert_eq!(page.source(), Source::Main);
        assert_eq!(page.lines(), ["Body text"]);
    }

    #[test]
    fn without_a_main_element_the_body_has_no_landmarks() {
        let page = text(
            "<header>Logo</header><nav>Home</nav><div><p>Body text</p></div>\
             <aside>Ads</aside><footer>Imprint</footer>",
        );
        assert_eq!(page.source(), Source::Body);
        assert_eq!(page.lines(), ["Body text"]);
    }

    #[test]
    fn scripts_styles_and_the_title_are_not_text() {
        let html = "<html><head><title>Shop</title><style>p { color: red }</style></head>\
            <body><main><p>Text</p><script>let a = 1;</script><noscript>Enable it</noscript>\
            </main></body></html>";
        assert_eq!(lines(html), ["Text"]);
    }

    #[test]
    fn the_excluded_elements_are_removed() {
        let selectors = Selectors::new(Some("#content"), &[".banner", "aside"]).unwrap();
        let page = Text::extract(
            b"<div id=\"content\"><p>Text</p><div class=\"banner\">Cookies</div>\
              <aside>Related</aside></div><p>Outside</p>",
            &selectors,
        );
        assert_eq!(page.lines(), ["Text"]);
    }

    #[test]
    fn entities_and_white_space_are_normalized() {
        let html = "<main><p>  Gr&ouml;&szlig;e &amp;\n   Preis&nbsp;&#8364; </p></main>";
        assert_eq!(lines(html), ["Größe & Preis €"]);
    }

    #[test]
    fn an_element_that_closes_implicitly_keeps_the_rest_of_the_text() {
        let html = "<main><p>One<p>Two<ul><li>Three<li>Four</ul><p>Five</main>";
        assert_eq!(lines(html), ["One", "Two", "Three", "Four", "Five"]);
    }

    #[test]
    fn a_line_break_element_ends_a_line() {
        assert_eq!(
            lines("<main>Street 1<br>8000 Zurich</main>"),
            ["Street 1", "8000 Zurich"]
        );
    }

    #[test]
    fn the_same_text_with_other_markup_gives_the_same_lines() {
        let old = "<body><div class=\"content\"><main><h2>Shipping</h2><p>We ship in two \
            days.</p></main></div></body>";
        let new = "<body><main class=\"grid\"><section><h2 class=\"title\">Shipping</h2>\
            <div class=\"text\"><p>We ship in <span>two</span> days.</p></div></section></main>\
            </body>";
        assert_eq!(lines(old), lines(new));
    }

    #[test]
    fn an_empty_main_element_gives_no_text() {
        let page = text("<main></main><p>Outside</p>");
        assert_eq!(page.source(), Source::Main);
        assert!(page.is_empty());
    }

    #[test]
    fn a_long_text_is_truncated_at_the_limit() {
        let paragraph = format!("<p>{}</p>", "a".repeat(1000));
        let html = format!("<main>{}</main>", paragraph.repeat(600));
        let page = text(&html);
        assert!(page.truncated());
        assert_eq!(page.lines().len(), MAX_TEXT_BYTES / 1000);
    }
}
