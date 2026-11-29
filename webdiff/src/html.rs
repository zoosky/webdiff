//! The text helpers of the HTML parsers of the features `seo` and `content`:
//! the decode of the HTML entities, and the collapse of white space.
//!
//! The parser `lol_html` gives the text of a page as it is in the source, with
//! its entities. These functions give the text that a browser shows.

/// `text` with its HTML entities decoded: the named entities of HTML5, and
/// the decimal and hexadecimal character references. An entity that is not
/// known stays as it is, as in a browser.
pub(crate) fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        // The longest named entity has 32 characters.
        let end = after
            .char_indices()
            .take(33)
            .find(|(_, c)| *c == ';')
            .map(|(i, _)| i);
        let decoded = end.and_then(|end| {
            let name = &after[..end];
            let value = match name.strip_prefix('#') {
                Some(number) => {
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => number.parse().ok(),
                    };
                    code.and_then(char::from_u32).map(String::from)
                }
                None => quick_xml::escape::resolve_html5_entity(name).map(str::to_owned),
            };
            value.map(|value| (value, end))
        });
        match decoded {
            Some((value, end)) => {
                out.push_str(&value);
                rest = &after[end + 1..];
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

/// `text` with each run of white space as one space, and no space at the
/// start and the end.
pub(crate) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
