//! The content section of the JSON report (f0010), with the feature
//! `content`.

use serde::Serialize;

use crate::utils::shown;

/// The content results (f0010).
#[derive(Debug, Serialize)]
pub struct Content {
    /// The threshold of a `changed` pair.
    pub threshold: f64,
    /// The number of matched page pairs with a text on both sides.
    pub compared: usize,
    /// The number of compared pairs whose text comes from the whole page on
    /// one side or on both, because no element matched the main selector.
    pub fallback: usize,
    /// The pairs with a score below the threshold, by score.
    pub changed: Vec<ContentPair>,
    /// The pairs with a score at the threshold or above it, and below 1, by
    /// score.
    pub edited: Vec<ContentPair>,
    /// The pages of the new site with mojibake, by URL.
    pub mojibake: Vec<ContentMojibake>,
}

/// A page pair whose text differs.
#[derive(Debug, Serialize)]
pub struct ContentPair {
    /// The page of the old site.
    pub old: String,
    /// The page of the new site.
    pub new: String,
    /// The similarity of the words, from 0 to 1.
    pub score: f64,
    /// `main` or `body`: where the text of the old page comes from.
    pub old_source: &'static str,
    /// `main` or `body`: where the text of the new page comes from.
    pub new_source: &'static str,
    /// True when the text of a page was longer than the limit of 512 KiB.
    pub truncated: bool,
    /// The diff of the lines of the texts.
    pub diff: ContentDiff,
}

/// The diff of the lines of the texts of a page pair.
#[derive(Debug, Serialize)]
pub struct ContentDiff {
    /// True when the diff had more than 200 lines. Then it has only its
    /// first lines.
    pub truncated: bool,
    /// The groups of changed lines, each with two lines of context.
    pub hunks: Vec<Vec<ContentLine>>,
}

/// One line of the diff of a page pair.
#[derive(Debug, Serialize)]
pub struct ContentLine {
    /// `same`, `removed`, or `added`.
    pub kind: &'static str,
    /// The number of the line in the old text, from 1, or `null`.
    pub old_line: Option<usize>,
    /// The number of the line in the new text, from 1, or `null`.
    pub new_line: Option<usize>,
    /// The parts of the line. In a removed or an added line, a part with
    /// `changed` true is removed or added text.
    pub spans: Vec<ContentSpan>,
}

/// A part of a line of a diff.
#[derive(Debug, Serialize)]
pub struct ContentSpan {
    /// The text of the part.
    pub text: String,
    /// True when the part is removed or added text.
    pub changed: bool,
}

/// The mojibake of one page of the new site.
#[derive(Debug, Serialize)]
pub struct ContentMojibake {
    /// The page of the new site.
    pub url: String,
    /// True when an old page of this page has mojibake too. Then the page
    /// does not count for `fail_on`.
    pub on_old_page: bool,
    /// The findings, at most 20.
    pub findings: Vec<ContentFinding>,
}

/// One finding of mojibake.
#[derive(Debug, Serialize)]
pub struct ContentFinding {
    /// `encoding` or `replacement`.
    pub kind: &'static str,
    /// The number of the line of the text, from 1.
    pub line: usize,
    /// The broken text.
    pub text: String,
    /// The repaired text, or `null` for a replacement character.
    pub repaired: Option<String>,
    /// At most 20 characters before the broken text.
    pub before: String,
    /// At most 20 characters after the broken text.
    pub after: String,
}

/// The content section of the report.
/// The JSON form of the diff `diff` of two texts. The page comparison
/// (`webdiff::page`, f0020) gives it too.
pub(crate) fn content_diff(diff: &crate::content::Diff) -> ContentDiff {
    ContentDiff {
        truncated: diff.truncated,
        hunks: diff
            .hunks
            .iter()
            .map(|hunk| {
                hunk.lines
                    .iter()
                    .map(|line| ContentLine {
                        kind: line.kind.name(),
                        old_line: line.old_line,
                        new_line: line.new_line,
                        spans: line
                            .spans
                            .iter()
                            .map(|span| ContentSpan {
                                text: span.text.clone(),
                                changed: span.changed,
                            })
                            .collect(),
                    })
                    .collect()
            })
            .collect(),
    }
}

pub(super) fn content_section(content: &crate::site::content::Results) -> Content {
    let pair = |change: &crate::site::content::PairChange| ContentPair {
        old: shown(&change.old),
        new: shown(&change.new),
        score: change.comparison.score,
        old_source: change.old_source.name(),
        new_source: change.new_source.name(),
        truncated: change.truncated,
        diff: content_diff(&change.comparison.diff),
    };
    Content {
        threshold: content.threshold,
        compared: content.compared,
        fallback: content.fallback,
        changed: content.changed.iter().map(pair).collect(),
        edited: content.edited.iter().map(pair).collect(),
        mojibake: content
            .mojibake
            .iter()
            .map(|page| ContentMojibake {
                url: shown(&page.url),
                on_old_page: page.on_old_page,
                findings: page
                    .findings
                    .iter()
                    .map(|finding| ContentFinding {
                        kind: finding.kind.name(),
                        line: finding.line,
                        text: finding.text.clone(),
                        repaired: finding.repaired.clone(),
                        before: finding.before.clone(),
                        after: finding.after.clone(),
                    })
                    .collect(),
            })
            .collect(),
    }
}
