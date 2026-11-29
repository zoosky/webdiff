//! The text helpers of the HTML parsers of the features `seo` and `content`:
//! the decode of the HTML entities, and the collapse of white space.
//!
//! The parser `lol_html` gives the text of a page as it is in the source, with
//! its entities. These functions give the text that a browser shows.
//!
//! [`rewrite`] runs one parse with the handlers of one parser or more. The
//! crawl gives it the handlers of the SEO fields and of the main text, so it
//! parses each page one time (f0024).

use std::borrow::Cow;

use lol_html::{DocumentContentHandlers, ElementContentHandlers, HtmlRewriter, Selector, Settings};

/// The handlers of the elements of a parse: each one with its selector.
pub(crate) type ElementHandlers = Vec<(Cow<'static, Selector>, ElementContentHandlers<'static>)>;

/// Parses `html` with `elements` and `documents`, and writes no output. The
/// parser calls the handlers of the elements of a text chunk before the
/// handlers of the document, in the order of the lists. A parse error stops
/// the parse, and the handlers keep what they read before it.
pub(crate) fn rewrite(
    html: &[u8],
    elements: ElementHandlers,
    documents: Vec<DocumentContentHandlers<'static>>,
) {
    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: elements,
            document_content_handlers: documents,
            // The strict mode stops at markup that a rewrite cannot handle
            // safely. The parse only reads, so it continues.
            strict: false,
            ..Settings::new()
        },
        |_: &[u8]| {},
    );
    if rewriter.write(html).is_ok() {
        let _ = rewriter.end();
    }
}

/// The characters of Windows-1252 at the bytes 0x80 to 0x9F. The five bytes
/// that Windows-1252 does not define have the C1 control character of
/// Latin-1, as in the HTML standard.
pub(crate) const WINDOWS_1252: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// The named entities that a browser also decodes with no semicolon, for
/// example `&copy 2020`. The HTML standard defines this list for old pages.
const LEGACY: [&str; 106] = [
    "AElig", "AMP", "Aacute", "Acirc", "Agrave", "Aring", "Atilde", "Auml", "COPY", "Ccedil",
    "ETH", "Eacute", "Ecirc", "Egrave", "Euml", "GT", "Iacute", "Icirc", "Igrave", "Iuml", "LT",
    "Ntilde", "Oacute", "Ocirc", "Ograve", "Oslash", "Otilde", "Ouml", "QUOT", "REG", "THORN",
    "Uacute", "Ucirc", "Ugrave", "Uuml", "Yacute", "aacute", "acirc", "acute", "aelig", "agrave",
    "amp", "aring", "atilde", "auml", "brvbar", "ccedil", "cedil", "cent", "copy", "curren", "deg",
    "divide", "eacute", "ecirc", "egrave", "eth", "euml", "frac12", "frac14", "frac34", "gt",
    "iacute", "icirc", "iexcl", "igrave", "iquest", "iuml", "laquo", "lt", "macr", "micro",
    "middot", "nbsp", "not", "ntilde", "oacute", "ocirc", "ograve", "ordf", "ordm", "oslash",
    "otilde", "ouml", "para", "plusmn", "pound", "quot", "raquo", "reg", "sect", "shy", "sup1",
    "sup2", "sup3", "szlig", "thorn", "times", "uacute", "ucirc", "ugrave", "uml", "uuml",
    "yacute", "yen", "yuml",
];

/// The length of the longest named entity of HTML5.
const LONGEST_NAME: usize = 32;

/// `text` with its HTML entities decoded, as a browser decodes the text of
/// an element:
///
/// - the named entities of HTML5, and the legacy entities with no semicolon,
///   for example `&copy 2020`,
/// - the decimal and hexadecimal character references, also with no
///   semicolon. A reference from 0x80 to 0x9F gives the character of
///   Windows-1252. The reference 0, a surrogate, or a value above 0x10FFFF
///   gives U+FFFD.
///
/// An entity that is not known stays as it is, as in a browser.
pub(crate) fn decode(text: &str) -> String {
    decode_in(text, Context::Text)
}

/// The value of an attribute with its HTML entities decoded, as [`decode`]
/// does, with the rule of the HTML standard for attributes: a legacy entity
/// with no semicolon stays as it is when a letter, a digit, or `=` follows
/// it. So the URL `?a=1&copy=2` keeps its parameter `copy`.
#[cfg(feature = "seo")]
pub(crate) fn decode_attribute(value: &str) -> String {
    decode_in(value, Context::Attribute)
}

/// Where the decoded text is: in the content of an element, or in the value
/// of an attribute.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Text,
    Attribute,
}

/// `text` with its entities decoded, with the rules of `context`.
fn decode_in(text: &str, context: Context) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match reference(after, context) {
            Some((value, length)) => {
                out.push_str(&value);
                rest = &after[length..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The decoded value of the reference at the start of `after` (the text
/// after a `&`), and the length of the reference in `after`.
fn reference(after: &str, context: Context) -> Option<(String, usize)> {
    if let Some(number) = after.strip_prefix('#') {
        let (radix, digits_start) = match number.as_bytes().first() {
            Some(b'x' | b'X') => (16, 1),
            _ => (10, 0),
        };
        let digits = &number[digits_start..];
        let length = digits
            .bytes()
            .take_while(|byte| char::from(*byte).is_digit(radix))
            .count();
        if length == 0 {
            return None;
        }
        // A number that does not fit is above 0x10FFFF.
        let code = u32::from_str_radix(&digits[..length], radix).unwrap_or(u32::MAX);
        let semicolon = usize::from(digits[length..].starts_with(';'));
        return Some((
            numeric(code).to_string(),
            1 + digits_start + length + semicolon,
        ));
    }
    let name_length = after
        .bytes()
        .take(LONGEST_NAME + 1)
        .take_while(u8::is_ascii_alphanumeric)
        .count();
    if after[name_length..].starts_with(';')
        && let Some(value) = quick_xml::escape::resolve_html5_entity(&after[..name_length])
    {
        return Some((value.to_owned(), name_length + 1));
    }
    // The longest legacy entity at the start of the name, with no
    // semicolon. `&notit;` gives `¬it;`, as in a browser.
    let length = (1..=name_length)
        .rev()
        .find(|length| LEGACY.contains(&&after[..*length]))?;
    let next = after.as_bytes().get(length).copied();
    if context == Context::Attribute && next.is_some_and(|c| c == b'=' || c.is_ascii_alphanumeric())
    {
        return None;
    }
    quick_xml::escape::resolve_html5_entity(&after[..length])
        .map(|value| (value.to_owned(), length))
}

/// The character of the numeric reference `code`, as the HTML standard
/// gives it.
fn numeric(code: u32) -> char {
    match code {
        0x80..=0x9F => WINDOWS_1252[(code - 0x80) as usize],
        0 => char::REPLACEMENT_CHARACTER,
        _ => char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER),
    }
}

/// `text` with each run of white space as one space, and no space at the
/// start and the end. The feature `content` keeps the no-break space, so it
/// has its own function.
#[cfg(feature = "seo")]
pub(crate) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_and_numeric_entities_are_decoded() {
        assert_eq!(
            decode("Gr&ouml;&szlig;e &amp; Preis&#160;&#x20AC;"),
            "Größe & Preis\u{a0}€"
        );
    }

    #[test]
    fn an_unknown_entity_stays() {
        assert_eq!(decode("A &unknown; B & C &"), "A &unknown; B & C &");
        assert_eq!(decode("&#; &#x;"), "&#; &#x;");
    }

    #[test]
    fn a_legacy_entity_needs_no_semicolon() {
        assert_eq!(decode("&copy 2020 &amp&nbspx"), "© 2020 &\u{a0}x");
        assert_eq!(decode("&notit;"), "¬it;");
        assert_eq!(decode("&#169 and &#xA9!"), "© and ©!");
    }

    #[cfg(feature = "seo")]
    #[test]
    fn an_attribute_keeps_a_legacy_entity_before_a_letter_a_digit_or_an_equal_sign() {
        assert_eq!(
            decode_attribute("/a?x=1&copy=2&amp;y=3&reg2&nbsp"),
            "/a?x=1&copy=2&y=3&reg2\u{a0}"
        );
        assert_eq!(decode("&copy=2&reg2"), "©=2®2");
    }

    #[test]
    fn a_reference_from_0x80_to_0x9f_is_windows_1252() {
        assert_eq!(decode("It&#146;s &#150; &#x80;"), "It\u{2019}s \u{2013} €");
    }

    #[test]
    fn a_reference_that_is_not_a_character_is_the_replacement_character() {
        assert_eq!(
            decode("&#0; &#xD800; &#x110000; &#99999999999;"),
            "\u{FFFD} \u{FFFD} \u{FFFD} \u{FFFD}"
        );
    }
}
