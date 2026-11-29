//! The check for mojibake ([`super::Text::mojibake`]).
//!
//! Mojibake is text whose bytes a program decoded with the wrong character
//! set. The usual case: a page in UTF-8 that a migration read as Latin-1 or
//! Windows-1252, and wrote again as UTF-8. Then `ö` (bytes `C3 B6`) becomes
//! `Ã¶`. The check does what the tool ftfy does: a run of characters of
//! Latin-1 or Windows-1252 whose bytes are valid UTF-8 is mojibake.
//!
//! Real text can have such a run too. So the check has two rules:
//!
//! - Each repaired character must be of a script or a symbol class that a
//!   European or an East Asian site usually has. German `ß` and the right
//!   quotation mark `“` give the bytes `DF 93`, which are valid UTF-8 for a
//!   character of the NKo script. That is no finding.
//! - A finding whose repaired text is only CJK or Hangul must have two
//!   characters or more. `é…”` gives the bytes `E9 85 94`, which are valid
//!   UTF-8 for one CJK character. That is no finding either. CJK text that
//!   a program broke has many such characters in a row.

use crate::html::WINDOWS_1252;

/// The limit of the findings of one page. A page with more findings has
/// only its first findings.
pub const MAX_FINDINGS: usize = 20;

/// The number of characters of the context before and after a finding.
const CONTEXT_CHARS: usize = 20;

/// The kind of a mojibake finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MojibakeKind {
    /// UTF-8 text that a program decoded as Latin-1 or Windows-1252, for
    /// example `Ã¤` in place of `ä`.
    Encoding,
    /// The replacement character U+FFFD, which a decoder writes in place of
    /// bytes that are not valid in the character set.
    Replacement,
}

impl MojibakeKind {
    /// The name of the kind in a report: `encoding` or `replacement`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Encoding => "encoding",
            Self::Replacement => "replacement",
        }
    }
}

/// One finding of mojibake in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Mojibake {
    /// The kind of the finding.
    pub kind: MojibakeKind,
    /// The number of the line of the text, from 1.
    pub line: usize,
    /// The broken text, for example `Ã¶ÃŸ`.
    pub text: String,
    /// The repaired text, for example `öß`. `None` for a replacement
    /// character, because its bytes are lost.
    pub repaired: Option<String>,
    /// At most 20 characters of the line before the broken text.
    pub before: String,
    /// At most 20 characters of the line after the broken text.
    pub after: String,
}

/// The mojibake of `lines`, at most [`MAX_FINDINGS`].
pub(super) fn find(lines: &[String]) -> Vec<Mojibake> {
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        let mut at = 0;
        while at < chars.len() {
            let c = chars[at].1;
            let run_end = if c == char::REPLACEMENT_CHARACTER {
                let end = run(&chars, at, |c| c == char::REPLACEMENT_CHARACTER);
                found.push(finding(line, index, &chars, (at, end), None));
                end
            } else if latin_byte(c).is_some() {
                let end = run(&chars, at, |c| latin_byte(c).is_some());
                encoded(line, index, &chars, (at, end), &mut found);
                end
            } else {
                at + 1
            };
            if found.len() >= MAX_FINDINGS {
                found.truncate(MAX_FINDINGS);
                return found;
            }
            at = run_end;
        }
    }
    found
}

/// The end of the run of characters from `start` that match `matches`.
fn run(chars: &[(usize, char)], start: usize, matches: impl Fn(char) -> bool) -> usize {
    chars[start..]
        .iter()
        .position(|(_, c)| !matches(*c))
        .map_or(chars.len(), |length| start + length)
}

/// Adds the findings of the run `range` of Latin-1 or Windows-1252
/// characters to `found`: each part of the run whose bytes are valid UTF-8,
/// with plausible characters.
fn encoded(
    line: &str,
    index: usize,
    chars: &[(usize, char)],
    range: (usize, usize),
    found: &mut Vec<Mojibake>,
) {
    let (start, end) = range;
    let bytes: Vec<u8> = chars[start..end]
        .iter()
        .filter_map(|(_, c)| latin_byte(*c))
        .collect();
    // The current finding: its first character, and its repaired text.
    let mut current: Option<(usize, String)> = None;
    let mut at = 0;
    while at < bytes.len() {
        let repaired = sequence_length(bytes[at])
            .and_then(|length| bytes.get(at..at + length))
            .and_then(|sequence| std::str::from_utf8(sequence).ok())
            .filter(|text| text.chars().all(plausible));
        match repaired {
            Some(text) => {
                current
                    .get_or_insert_with(|| (start + at, String::new()))
                    .1
                    .push_str(text);
                at += text.len();
            }
            None => {
                if let Some((first, repaired)) = current.take()
                    && !lone_cjk(&repaired)
                {
                    found.push(finding(
                        line,
                        index,
                        chars,
                        (first, start + at),
                        Some(repaired),
                    ));
                }
                at += 1;
            }
        }
    }
    if let Some((first, repaired)) = current
        && !lone_cjk(&repaired)
    {
        found.push(finding(line, index, chars, (first, end), Some(repaired)));
    }
}

/// True when `repaired` is one CJK or Hangul character. Correct European
/// text gives such a character often, for example `é…”`.
fn lone_cjk(repaired: &str) -> bool {
    let mut chars = repaired.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if cjk(c))
}

/// True when `c` is a CJK or Hangul character.
fn cjk(c: char) -> bool {
    matches!(u32::from(c), 0x3000..=0x9FFF | 0xAC00..=0xD7AF)
}

/// The finding of the characters `range` of `line`, with its context.
fn finding(
    line: &str,
    index: usize,
    chars: &[(usize, char)],
    range: (usize, usize),
    repaired: Option<String>,
) -> Mojibake {
    let (start, end) = range;
    let byte = |at: usize| chars.get(at).map_or(line.len(), |(offset, _)| *offset);
    let before_start = start.saturating_sub(CONTEXT_CHARS);
    let after_end = (end + CONTEXT_CHARS).min(chars.len());
    Mojibake {
        kind: if repaired.is_some() {
            MojibakeKind::Encoding
        } else {
            MojibakeKind::Replacement
        },
        line: index + 1,
        text: line[byte(start)..byte(end)].to_owned(),
        repaired,
        before: line[byte(before_start)..byte(start)].to_owned(),
        after: line[byte(end)..byte(after_end)].to_owned(),
    }
}

/// The byte of `c` in Latin-1 or in Windows-1252, when it is 0x80 or more.
fn latin_byte(c: char) -> Option<u8> {
    match u8::try_from(u32::from(c)) {
        Ok(byte) if byte >= 0x80 => Some(byte),
        _ => WINDOWS_1252
            .iter()
            .position(|known| *known == c)
            .and_then(|offset| u8::try_from(0x80 + offset).ok()),
    }
}

/// The length of the UTF-8 sequence that starts with `byte`, when it can
/// start a sequence of two bytes or more.
fn sequence_length(byte: u8) -> Option<usize> {
    match byte {
        0xC2..=0xDF => Some(2),
        0xE0..=0xEF => Some(3),
        0xF0..=0xF4 => Some(4),
        _ => None,
    }
}

/// True when `c` is a usual character of a European or an East Asian site:
///
/// - a Latin, Greek, or Cyrillic letter, or a symbol of Latin-1,
/// - typographic punctuation, a currency sign, or a letterlike symbol,
/// - a number form, an arrow, a mathematical operator, or a technical sign,
/// - an enclosed number, a box or a geometric shape, or a dingbat,
/// - a CJK or Hangul character, a variation selector, or an emoji.
fn plausible(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00A0..=0x024F
            | 0x0370..=0x052F
            | 0x1E00..=0x1EFF
            | 0x2010..=0x205E
            | 0x20A0..=0x20CF
            | 0x2100..=0x23FF
            | 0x2460..=0x24FF
            | 0x2500..=0x27BF
            | 0x2B00..=0x2BFF
            | 0x3000..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xFE00..=0xFE0F
            | 0x1F300..=0x1FAFF
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn findings(line: &str) -> Vec<Mojibake> {
        find(&[line.to_owned()])
    }

    #[test]
    fn utf8_read_as_windows_1252_is_found_and_repaired() {
        let found = findings("Die GrÃ¶ÃŸe passt.");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, MojibakeKind::Encoding);
        assert_eq!(found[0].line, 1);
        assert_eq!(found[0].text, "Ã¶ÃŸ");
        assert_eq!(found[0].repaired.as_deref(), Some("öß"));
        assert_eq!(found[0].before, "Die Gr");
        assert_eq!(found[0].after, "e passt.");
    }

    #[test]
    fn a_broken_quote_of_three_bytes_is_found() {
        let found = findings("Itâ€™s here.");
        assert_eq!(found[0].text, "â€™");
        assert_eq!(found[0].repaired.as_deref(), Some("\u{2019}"));
    }

    #[test]
    fn two_broken_words_are_two_findings() {
        let found = findings("FranÃ§ais et EspaÃ±ol");
        let texts: Vec<&str> = found.iter().map(|found| found.text.as_str()).collect();
        assert_eq!(texts, ["Ã§", "Ã±"]);
    }

    #[test]
    fn the_replacement_character_is_found() {
        let found = findings("Gr\u{FFFD}\u{FFFD}e");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, MojibakeKind::Replacement);
        assert_eq!(found[0].text, "\u{FFFD}\u{FFFD}");
        assert_eq!(found[0].repaired, None);
    }

    #[test]
    fn correct_european_text_has_no_mojibake() {
        for line in [
            "Größe, Straße, Äpfel, Öl, Übung",
            "„Die Straß“ und „Groß”",
            "Café, crème brûlée, à la carte, Noël",
            "Señor, año, ¿qué?, ¡olé!",
            "Preis: 49 € – inklusive 7,7 % MwSt. © 2026",
            "Ελληνικά, Русский, 日本語, 한국어",
        ] {
            assert_eq!(findings(line), [], "{line}");
        }
    }

    #[test]
    fn broken_symbols_of_the_web_are_found() {
        for (broken, symbol) in [
            ("\u{e2}\u{153}\u{201c} Free shipping", "\u{2713}"),
            ("Read more \u{e2}\u{2020}\u{2019}", "\u{2192}"),
            ("\u{e2}\u{2030}\u{a5} 18", "\u{2265}"),
            ("\u{e2}\u{2014}\u{8f} Item", "\u{25cf}"),
            (
                "\u{e2}\u{02dc}\u{2026}\u{e2}\u{02dc}\u{2026}",
                "\u{2605}\u{2605}",
            ),
            ("Menu \u{c3}\u{a0} la carte", "\u{e0}"),
        ] {
            let found = findings(broken);
            assert_eq!(found.len(), 1, "{broken}");
            assert_eq!(found[0].repaired.as_deref(), Some(symbol), "{broken}");
        }
    }

    #[test]
    fn european_text_next_to_punctuation_has_no_mojibake() {
        for line in [
            "\u{201c}We met at the caf\u{e9}\u{2026}\u{201d}",
            "\u{201e}Na j\u{e4}\u{2026}\u{201c}",
            "\u{201c}I want a caf\u{e9}\u{2014}\u{201d}",
        ] {
            assert_eq!(findings(line), [], "{line}");
        }
    }

    #[test]
    fn broken_cjk_text_is_found() {
        // "日本語" (E6 97 A5, E6 9C AC, E8 AA 9E) read as Windows-1252.
        let found = findings("\u{e6}\u{2014}\u{a5}\u{e6}\u{153}\u{ac}\u{e8}\u{aa}\u{17e}");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].repaired.as_deref(),
            Some("\u{65e5}\u{672c}\u{8a9e}")
        );
    }

    #[test]
    fn the_findings_of_a_page_are_limited() {
        let line = "Ã¤ ".repeat(MAX_FINDINGS + 5);
        assert_eq!(findings(&line).len(), MAX_FINDINGS);
    }

    proptest! {
        #[test]
        fn utf8_text_read_as_windows_1252_is_found(word in "[a-z]{0,5}[äöüßéèñçÄÖÜ][a-z]{0,5}") {
            // The mojibake of the word: each byte of its UTF-8 as a character
            // of Windows-1252.
            let broken: String = word
                .bytes()
                .map(|byte| match byte {
                    0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
                    _ => char::from(byte),
                })
                .collect();
            let found = findings(&broken);
            prop_assert_eq!(found.len(), 1);
            let repaired = format!(
                "{}{}{}",
                found[0].before,
                found[0].repaired.as_deref().unwrap_or_default(),
                found[0].after
            );
            prop_assert_eq!(repaired, word);
        }

        #[test]
        fn words_with_single_special_characters_have_no_mojibake(
            words in prop::collection::vec("[a-z]{1,4}[äöüßÄÖÜéèñç]?[a-z]{1,4}|€|–|©", 0..8)
        ) {
            // Real words, as in German, French, or Spanish: no two special
            // characters are next to each other.
            prop_assert_eq!(findings(&words.join(" ")), []);
        }
    }
}
