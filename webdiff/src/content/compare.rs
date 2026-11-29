//! The comparison of the text of an old page with its new page
//! ([`compare`]): the similarity score of the words, and the diff of the
//! lines.

use std::time::{Duration, Instant};

use similar::{
    Algorithm, ChangeTag, InlineChangeMode, InlineChangeOptions, TextDiff,
    capture_diff_slices_deadline, diff_ratio,
};

use super::Text;

/// The number of unchanged lines before and after each change of a diff.
pub const CONTEXT_LINES: usize = 2;

/// The limit of the lines of the diff of one page pair. A longer diff keeps
/// its first lines, and [`Diff::truncated`] is true.
pub const MAX_DIFF_LINES: usize = 200;

/// The time limit of each diff. After it, the diff algorithm gives a result
/// that is correct but not minimal, so the score can be a little low.
const TIME_LIMIT: Duration = Duration::from_secs(1);

/// The highest score of two texts with different words. A rounded score of
/// 1 would hide the difference.
const MAX_DIFFERENT_SCORE: f64 = 0.9999;

/// The comparison of the text of an old page with the text of its new page.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Comparison {
    /// The similarity of the words of the two texts, from 0 (no word in
    /// common) to 1 (the same words in the same order). It has four
    /// decimals, and two texts with different words have at most 0.9999.
    /// Two texts with the same words have the score 1, also when their
    /// lines differ.
    pub score: f64,
    /// The changed lines, with their context. Empty when the score is 1.
    pub diff: Diff,
}

impl Comparison {
    /// True when the two texts have the same words in the same order.
    pub fn is_same(&self) -> bool {
        self.score >= 1.0
    }
}

/// The diff of the lines of two texts: the groups of changed lines, each
/// with [`CONTEXT_LINES`] unchanged lines before and after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diff {
    /// The groups of changed lines, in the order of the texts.
    pub hunks: Vec<Hunk>,
    /// True when the diff had more than [`MAX_DIFF_LINES`] lines. Then it
    /// has only its first lines.
    pub truncated: bool,
}

/// One group of changed lines, with its context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Hunk {
    /// The lines, in order: unchanged, removed, and added lines.
    pub lines: Vec<DiffLine>,
}

/// One line of a diff.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DiffLine {
    /// The kind of the line.
    pub kind: LineKind,
    /// The number of the line in the old text, from 1. `None` for an added
    /// line.
    pub old_line: Option<usize>,
    /// The number of the line in the new text, from 1. `None` for a removed
    /// line.
    pub new_line: Option<usize>,
    /// The text of the line, in parts. In a removed or an added line, the
    /// changed parts are the removed or added words. When the two versions
    /// of a line have too little in common, the whole line is one changed
    /// part.
    pub spans: Vec<Span>,
}

/// The kind of a line of a diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LineKind {
    /// The line is the same in both texts.
    Same,
    /// The line is only in the old text.
    Removed,
    /// The line is only in the new text.
    Added,
}

impl LineKind {
    /// The name of the kind in a report: `same`, `removed`, or `added`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Removed => "removed",
            Self::Added => "added",
        }
    }
}

/// A part of the text of a diff line.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Span {
    /// The text of the part.
    pub text: String,
    /// True when the part is a removed or an added part of its line.
    pub changed: bool,
}

/// Compares the text of an old page with the text of its new page: the
/// score of their words, and the diff of their lines. See [`Comparison`].
///
/// A time limit applies to the diff of a very long or very different text.
///
/// # Example
///
/// ```
/// use webdiff::content::{self, Text};
///
/// let old = Text::from_lines(["Shipping", "We ship in two days."]);
/// let new = Text::from_lines(["Shipping", "We ship in five days."]);
/// let comparison = content::compare(&old, &new);
/// assert!(comparison.score > 0.8 && comparison.score < 1.0);
///
/// let removed = &comparison.diff.hunks[0].lines[1];
/// let changed: Vec<&str> = removed
///     .spans
///     .iter()
///     .filter(|span| span.changed)
///     .map(|span| span.text.as_str())
///     .collect();
/// assert_eq!(changed, ["two"]);
/// ```
pub fn compare(old: &Text, new: &Text) -> Comparison {
    let old_words = words(old);
    let new_words = words(new);
    if old_words == new_words {
        return Comparison {
            score: 1.0,
            diff: Diff::default(),
        };
    }
    let deadline = Instant::now() + TIME_LIMIT;
    let ops =
        capture_diff_slices_deadline(Algorithm::Myers, &old_words, &new_words, Some(deadline));
    let ratio = f64::from(diff_ratio(&ops, old_words.len(), new_words.len()));
    let score = ((ratio * 10_000.0).round() / 10_000.0).min(MAX_DIFFERENT_SCORE);
    Comparison {
        score,
        diff: diff(old, new),
    }
}

/// The words of `text`, in order.
fn words(text: &Text) -> Vec<&str> {
    text.lines()
        .iter()
        .flat_map(|line| line.split_whitespace())
        .collect()
}

/// The diff of the lines of `old` and `new`.
fn diff(old: &Text, new: &Text) -> Diff {
    let old_lines: Vec<&str> = old.lines().iter().map(String::as_str).collect();
    let new_lines: Vec<&str> = new.lines().iter().map(String::as_str).collect();
    let deadline = Instant::now() + TIME_LIMIT;
    let text_diff = TextDiff::configure()
        .algorithm(Algorithm::Patience)
        .deadline(deadline)
        .diff_slices(&old_lines, &new_lines);
    let mut options = InlineChangeOptions::new();
    options.mode(InlineChangeMode::Words).semantic_cleanup(true);

    let mut out = Diff::default();
    let mut count = 0;
    for group in text_diff.grouped_ops(CONTEXT_LINES) {
        let mut hunk = Hunk::default();
        for op in &group {
            for change in
                text_diff.iter_inline_changes_with_options_deadline(op, options, Some(deadline))
            {
                if count == MAX_DIFF_LINES {
                    out.truncated = true;
                    if !hunk.lines.is_empty() {
                        out.hunks.push(hunk);
                    }
                    return out;
                }
                count += 1;
                let kind = match change.tag() {
                    ChangeTag::Equal => LineKind::Same,
                    ChangeTag::Delete => LineKind::Removed,
                    ChangeTag::Insert => LineKind::Added,
                };
                hunk.lines.push(DiffLine {
                    kind,
                    old_line: change.old_index().map(|index| index + 1),
                    new_line: change.new_index().map(|index| index + 1),
                    spans: spans(
                        kind,
                        change
                            .iter_strings_lossy()
                            .map(|(changed, text)| (changed, text.into_owned())),
                    ),
                });
            }
        }
        out.hunks.push(hunk);
    }
    out
}

/// The spans of a line of `kind`, from its parts. Two neighbor parts of the
/// same kind become one span. In a removed or an added line with no changed
/// part, the whole line is changed.
fn spans(kind: LineKind, parts: impl Iterator<Item = (bool, String)>) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for (changed, text) in parts {
        let changed = changed && kind != LineKind::Same;
        match spans.last_mut() {
            Some(last) if last.changed == changed => last.text.push_str(&text),
            _ => spans.push(Span { text, changed }),
        }
    }
    if kind != LineKind::Same && spans.iter().all(|span| !span.changed) {
        let text = spans.into_iter().map(|span| span.text).collect();
        spans = vec![Span {
            text,
            changed: true,
        }];
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn text(lines: &[&str]) -> Text {
        Text::from_lines(lines.iter().copied())
    }

    fn kinds(diff: &Diff) -> Vec<LineKind> {
        diff.hunks
            .iter()
            .flat_map(|hunk| hunk.lines.iter().map(|line| line.kind))
            .collect()
    }

    #[test]
    fn the_same_words_in_other_lines_have_the_score_1() {
        let old = text(&["We ship in two days.", "Free returns."]);
        let new = text(&["We ship in two", "days. Free returns."]);
        let comparison = compare(&old, &new);
        assert_eq!(comparison.score, 1.0);
        assert!(comparison.is_same());
        assert!(comparison.diff.hunks.is_empty());
    }

    #[test]
    fn a_removed_paragraph_is_a_removed_line() {
        let old = text(&["Contact", "Call us.", "We answer in a day.", "Imprint"]);
        let new = text(&["Contact", "Call us.", "Imprint"]);
        let comparison = compare(&old, &new);
        assert!(comparison.score < 1.0);
        assert_eq!(
            kinds(&comparison.diff),
            [
                LineKind::Same,
                LineKind::Same,
                LineKind::Removed,
                LineKind::Same
            ]
        );
        let removed = &comparison.diff.hunks[0].lines[2];
        assert_eq!(removed.old_line, Some(3));
        assert_eq!(removed.new_line, None);
        assert_eq!(
            removed.spans,
            [Span {
                text: "We answer in a day.".to_owned(),
                changed: true
            }]
        );
    }

    #[test]
    fn a_changed_word_is_marked_in_both_lines() {
        let old = text(&["Call us from Monday to Friday."]);
        let new = text(&["Call us from Monday to Saturday."]);
        let comparison = compare(&old, &new);
        let lines = &comparison.diff.hunks[0].lines;
        let changed = |line: &DiffLine| -> Vec<String> {
            line.spans
                .iter()
                .filter(|span| span.changed)
                .map(|span| span.text.clone())
                .collect()
        };
        assert_eq!(lines[0].kind, LineKind::Removed);
        assert_eq!(changed(&lines[0]), ["Friday."]);
        assert_eq!(lines[1].kind, LineKind::Added);
        assert_eq!(changed(&lines[1]), ["Saturday."]);
    }

    #[test]
    fn an_empty_new_page_has_the_score_0() {
        let comparison = compare(&text(&["Price list"]), &text(&[]));
        assert_eq!(comparison.score, 0.0);
        assert_eq!(kinds(&comparison.diff), [LineKind::Removed]);
    }

    #[test]
    fn the_context_is_two_lines() {
        let old: Vec<String> = (1..=10).map(|n| format!("Line {n}")).collect();
        let mut new = old.clone();
        new[5] = "Line six".to_owned();
        let comparison = compare(&Text::from_lines(old), &Text::from_lines(new));
        let numbers: Vec<Option<usize>> = comparison.diff.hunks[0]
            .lines
            .iter()
            .map(|line| line.old_line)
            .collect();
        assert_eq!(numbers, [Some(4), Some(5), Some(6), None, Some(7), Some(8)]);
    }

    #[test]
    fn a_long_diff_is_truncated() {
        let old: Vec<String> = (0..300).map(|n| format!("Old line {n}")).collect();
        let new: Vec<String> = (0..300).map(|n| format!("New text {n}")).collect();
        let comparison = compare(&Text::from_lines(old), &Text::from_lines(new));
        assert!(comparison.diff.truncated);
        assert_eq!(kinds(&comparison.diff).len(), MAX_DIFF_LINES);
    }

    fn lines() -> impl Strategy<Value = Vec<String>> {
        prop::collection::vec("[a-c]{1,3}( [a-c]{1,3}){0,4}", 0..8)
    }

    proptest! {
        #[test]
        fn a_text_is_the_same_as_itself(a in lines()) {
            let comparison = compare(&Text::from_lines(a.clone()), &Text::from_lines(a));
            prop_assert_eq!(comparison.score, 1.0);
        }

        #[test]
        fn the_score_is_from_0_to_1_and_symmetric(a in lines(), b in lines()) {
            let (a, b) = (Text::from_lines(a), Text::from_lines(b));
            let forward = compare(&a, &b);
            let backward = compare(&b, &a);
            prop_assert!((0.0..=1.0).contains(&forward.score));
            prop_assert_eq!(forward.score, backward.score);
            prop_assert_eq!(forward.is_same(), words(&a) == words(&b));
        }

        #[test]
        fn each_changed_line_is_in_the_diff(a in lines(), b in lines()) {
            let (old, new) = (Text::from_lines(a.clone()), Text::from_lines(b.clone()));
            let comparison = compare(&old, &new);
            prop_assume!(!comparison.is_same());
            // The removed and the same lines of the diff, with the lines out
            // of the hunks, give the old text again.
            let shown: usize = comparison
                .diff
                .hunks
                .iter()
                .flat_map(|hunk| &hunk.lines)
                .filter(|line| line.kind != LineKind::Added)
                .count();
            prop_assert!(shown <= a.len());
            for line in comparison.diff.hunks.iter().flat_map(|hunk| &hunk.lines) {
                let joined: String = line.spans.iter().map(|span| span.text.as_str()).collect();
                match line.kind {
                    LineKind::Added => prop_assert_eq!(&joined, &b[line.new_line.unwrap() - 1]),
                    _ => prop_assert_eq!(&joined, &a[line.old_line.unwrap() - 1]),
                }
            }
        }
    }
}
