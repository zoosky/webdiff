//! The extraction of the main text of a page ([`super::Text::extract`]).
//!
//! The parser `lol_html` streams the HTML, and it builds no tree. So the
//! extraction records events with their byte position in the HTML:
//!
//! - each text chunk, with its raw text,
//! - the chunks in the main element, in a removed element, in a landmark
//!   element (`header`, `nav`, `footer`, `aside`), and in a `pre` element,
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
use lol_html::{DocumentContentHandlers, ElementContentHandlers, Selector};

use super::{MAX_TEXT_BYTES, Selectors, Source, Text};
use crate::html::{ElementHandlers, decode, rewrite};

/// The elements that start and end a line. The list has the block elements
/// of HTML, and the cells and items of tables and lists.
const BLOCKS: &str = "address, article, aside, blockquote, br, caption, dd, details, dialog, \
    div, dl, dt, fieldset, figcaption, figure, footer, form, h1, h2, h3, h4, h5, h6, header, \
    hgroup, hr, legend, li, main, nav, ol, p, pre, section, summary, table, tbody, td, tfoot, \
    th, thead, tr, ul";

/// The elements whose text a reader does not see as text of the page: code,
/// the title of the document, the fallback text of embedded content, the
/// options of a menu, and hidden elements.
const ALWAYS_REMOVED: &str = "script, style, noscript, template, title, video, audio, iframe, \
    canvas, object, select, datalist, [hidden]";

/// The elements that the `body` fallback removes. A redesign changes these
/// parts of a page first.
const LANDMARKS: &str = "header, nav, footer, aside";

/// The elements whose line breaks are lines of the text.
const PREFORMATTED: &str = "pre, textarea, listing";

/// The limit of the raw text that the parse keeps for one page, in bytes.
/// The raw text has the text of both sources, and its white space. So it is
/// larger than [`MAX_TEXT_BYTES`]. After the limit, the text is truncated.
const MAX_RAW_BYTES: usize = 4 * MAX_TEXT_BYTES;

/// The no-break space. The text keeps it, because it is the last byte of
/// the mojibake of some letters, for example of `à` (`Ã` and U+00A0).
const NO_BREAK_SPACE: char = '\u{a0}';

/// The kinds of elements whose text chunks the parse marks.
#[derive(Clone, Copy)]
enum Mark {
    /// An element of the main selector.
    Main,
    /// An element that is always removed, or an excluded element.
    Removed,
    /// A landmark element, which the `body` fallback removes.
    Landmark,
    /// A preformatted element, whose line breaks end a line.
    Preformatted,
}

/// The events of one parse.
#[derive(Default)]
struct Events {
    /// Each text chunk that is not empty and not removed: its byte position
    /// and its raw text.
    chunks: Vec<(usize, String)>,
    /// The bytes of `chunks`.
    raw_bytes: usize,
    /// True when the raw text passed [`MAX_RAW_BYTES`], so `chunks` does not
    /// have the rest of the page.
    overflow: bool,
    /// The positions of the chunks in an element of the main selector.
    main: HashSet<usize>,
    /// The positions of the chunks in an element that is always removed, or
    /// in an excluded element.
    removed: HashSet<usize>,
    /// The positions of the chunks in a landmark element.
    landmark: HashSet<usize>,
    /// The positions of the chunks in a preformatted element.
    preformatted: HashSet<usize>,
    /// The positions of the starts and the ends of the block elements, in
    /// the order of the document.
    breaks: Vec<usize>,
    /// True when an element matched the main selector.
    main_found: bool,
}

/// The main text of `html`, with `selectors` (see [`Text::extract`]).
pub(super) fn extract(html: &[u8], selectors: &Selectors) -> Text {
    let parser = TextParser::new();
    let (elements, document) = parser.handlers(selectors);
    rewrite(html, elements, vec![document]);
    parser.finish()
}

/// The parser of the main text of a page: the handlers of the HTML parser,
/// and the events that they record. [`Text::extract`] runs the handlers
/// alone. The crawl runs them with the handlers of the SEO fields, so it
/// parses each page one time (f0024).
pub(crate) struct TextParser {
    /// The events that the handlers record.
    events: Rc<RefCell<Events>>,
}

impl TextParser {
    /// A parser with no event.
    pub(crate) fn new() -> Self {
        Self {
            events: Rc::default(),
        }
    }

    /// The handlers of the parse with `selectors`: the handlers of the
    /// elements, and the handler of the text of the document. The parse
    /// must call the handlers of the elements of a chunk before the handler
    /// of the document, as [`rewrite`] does. Then the document handler keeps
    /// no chunk of a removed element.
    pub(crate) fn handlers(
        &self,
        selectors: &Selectors,
    ) -> (ElementHandlers, DocumentContentHandlers<'static>) {
        handlers(selectors, &self.events)
    }

    /// The main text, from the events that the handlers recorded. Call it
    /// after the parse.
    pub(crate) fn finish(self) -> Text {
        let events = self.events.take();
        let source = if events.main_found {
            Source::Main
        } else {
            Source::Body
        };
        let (lines, truncated) = lines(&events, source);
        Text {
            lines,
            source,
            truncated: truncated || events.overflow,
        }
    }
}

/// The handlers that record the events of a parse in `events`.
fn handlers(
    selectors: &Selectors,
    events: &Rc<RefCell<Events>>,
) -> (ElementHandlers, DocumentContentHandlers<'static>) {
    // `Selectors::new` checked each selector. A selector that does not parse
    // here has no handler.
    let parse = |selector: &str| selector.parse::<Selector>().ok();
    let mut handlers: ElementHandlers = Vec::new();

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
                            Mark::Preformatted => &mut events.preformatted,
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
    handlers.extend(mark(PREFORMATTED, Mark::Preformatted));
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

    // The parser calls the handlers of the elements before the handlers of
    // the document. So a chunk of a removed element, for example a large
    // script, is marked before this handler, and the parse does not keep
    // it. `lines` filters the removed chunks again, so the text does not
    // depend on this order. Only the memory does.
    let text = Rc::clone(events);
    let document = DocumentContentHandlers::default().text(move |chunk: &mut TextChunk<'_>| {
        let raw = chunk.as_str();
        let at = position(chunk);
        let mut events = text.borrow_mut();
        if raw.is_empty() || events.removed.contains(&at) || events.overflow {
            return Ok(());
        }
        if events.raw_bytes + raw.len() > MAX_RAW_BYTES {
            events.overflow = true;
            return Ok(());
        }
        events.raw_bytes += raw.len();
        events.chunks.push((at, raw.to_owned()));
        Ok(())
    });
    (handlers, document)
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
    let mut out = Lines::default();
    let mut breaks = events.breaks.iter().copied().peekable();
    for (at, chunk) in &events.chunks {
        while breaks.next_if(|position| position <= at).is_some() {
            out.flush();
        }
        if !keep(at) {
            continue;
        }
        if events.preformatted.contains(at) {
            for (index, part) in chunk.split('\n').enumerate() {
                if index > 0 {
                    out.flush();
                }
                out.raw.push_str(part);
            }
        } else {
            out.raw.push_str(chunk);
        }
        if out.full {
            break;
        }
    }
    out.flush();
    (out.lines, out.full)
}

/// The lines of a text, while the extraction adds them.
#[derive(Default)]
struct Lines {
    /// The finished lines.
    lines: Vec<String>,
    /// The raw text of the current line.
    raw: String,
    /// The bytes of `lines`.
    bytes: usize,
    /// True when the text reached [`MAX_TEXT_BYTES`]. Then the text takes
    /// no more lines.
    full: bool,
}

impl Lines {
    /// Ends the current line: its entities decoded, its white space
    /// normalized, and cut at the limit of the text.
    fn flush(&mut self) {
        let mut line = normalize(&decode(&self.raw));
        self.raw.clear();
        if line.is_empty() || self.full {
            return;
        }
        let room = MAX_TEXT_BYTES - self.bytes;
        if line.len() > room {
            let mut end = room;
            while !line.is_char_boundary(end) {
                end -= 1;
            }
            line.truncate(end);
            self.full = true;
            if line.is_empty() {
                return;
            }
        }
        self.bytes += line.len();
        self.lines.push(line);
    }
}

/// `text` with each run of white space as one space, and no white space at
/// the start and the end. A no-break space stays as it is, because the
/// mojibake check needs it. A text of only white space is empty.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() && c != NO_BREAK_SPACE {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    if out.chars().all(char::is_whitespace) {
        out.clear();
    }
    out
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
    fn embedded_content_menus_and_hidden_elements_are_not_text() {
        let html = "<main><p>A</p><video src=\"v.mp4\">Your browser has no video.</video>\
            <iframe src=\"m.html\">No frames</iframe><canvas>No canvas</canvas>\
            <select><option>Small</option><option>Large</option></select>\
            <div hidden>Hidden menu</div><p>B</p></main>";
        assert_eq!(lines(html), ["A", "B"]);
    }

    #[test]
    fn the_excluded_elements_are_removed() {
        let selectors = Selectors::new("#content")
            .and_then(|selectors| selectors.with_exclude([".banner", "aside"]))
            .unwrap();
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
        assert_eq!(lines(html), ["Größe & Preis\u{a0}€"]);
    }

    #[test]
    fn a_line_of_only_white_space_is_no_line() {
        assert_eq!(
            lines("<main><p>&nbsp;</p><p> \t </p><p>Text</p></main>"),
            ["Text"]
        );
    }

    #[test]
    fn the_mojibake_of_a_letter_with_a_no_break_space_stays() {
        let page = text("<main><p>Menu \u{c3}\u{a0} la carte</p></main>");
        assert_eq!(page.lines(), ["Menu \u{c3}\u{a0} la carte"]);
        assert_eq!(page.mojibake()[0].repaired.as_deref(), Some("\u{e0}"));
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
    fn each_line_of_a_preformatted_block_is_a_line() {
        assert_eq!(
            lines("<main><pre>line one\n  line two\n\nline three</pre></main>"),
            ["line one", "line two", "line three"]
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
        let bytes: usize = page.lines().iter().map(String::len).sum();
        assert_eq!(bytes, MAX_TEXT_BYTES);
    }

    #[test]
    fn a_long_line_is_cut_at_the_limit() {
        let old = text(&format!("<main><p>{}</p></main>", "alpha ".repeat(100_000)));
        let new = text(&format!("<main><p>{}</p></main>", "beta ".repeat(120_000)));
        assert!(old.truncated() && new.truncated());
        assert_eq!(old.lines()[0].len(), MAX_TEXT_BYTES);
        assert!(super::super::compare(&old, &new).score < 0.1);
    }

    #[test]
    fn a_large_script_is_not_kept() {
        let html = format!(
            "<main><p>Text</p><script>{}</script></main>",
            "x".repeat(MAX_RAW_BYTES + 1)
        );
        let page = text(&html);
        assert_eq!(page.lines(), ["Text"]);
        assert!(!page.truncated());
    }
}
