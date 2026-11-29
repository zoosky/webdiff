//! The content results of a site comparison (f0010): the comparison of the
//! main text of each matched page pair, and the mojibake of the new site.
//!
//! The crawl reads the text of each page
//! ([`Crawler::with_content`](crate::crawl::Crawler::with_content)), so this
//! part sends no request.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use crate::content::{self, Comparison, Mojibake, Source, Text};
use crate::inventory::{Comparison as Inventories, Normalizer};
use crate::url::Url;
use crate::utils::shown;

use super::seo::quoted;
use super::text::{TEXT_LIST_LIMIT, more};

/// The default threshold of a `changed` pair: a pair with a lower score is
/// `changed`, and a pair with this score or a higher one, below 1, is
/// `edited`.
pub const DEFAULT_THRESHOLD: f64 = 0.95;

/// The class of a page pair whose words differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Class {
    /// The score is below the threshold. The pair counts for
    /// [`FailClass::Content`](super::FailClass::Content).
    Changed,
    /// The score is at the threshold or above it. The report lists the
    /// pair, but it does not count for `fail_on`.
    Edited,
}

impl Class {
    /// The name of the class in a report: `changed` or `edited`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Edited => "edited",
        }
    }
}

/// A page pair whose words differ.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PairChange {
    /// The page of the old site.
    pub old: Url,
    /// The page of the new site.
    pub new: Url,
    /// The class of the pair.
    pub class: Class,
    /// The score and the diff of the texts.
    pub comparison: Comparison,
    /// Where the text of the old page comes from.
    pub old_source: Source,
    /// Where the text of the new page comes from.
    pub new_source: Source,
    /// True when the text of a page of the pair was longer than
    /// [`content::MAX_TEXT_BYTES`]. Then the comparison is of the first part
    /// of the texts.
    pub truncated: bool,
}

/// The mojibake of one page of the new site.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PageMojibake {
    /// The page of the new site.
    pub url: Url,
    /// The findings, at most [`content::MAX_FINDINGS`].
    pub findings: Vec<Mojibake>,
    /// True when an old page of this page has mojibake too. Then the
    /// migration did not cause it, and the page does not count for
    /// [`FailClass::Content`](super::FailClass::Content).
    pub on_old_page: bool,
}

/// The content results of a comparison.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Results {
    /// The threshold of the class `changed`.
    pub threshold: f64,
    /// The number of matched page pairs with a text on both sides.
    pub compared: usize,
    /// The number of compared pairs whose text comes from the whole page on
    /// one side or on both, because no element matched the main selector.
    pub fallback: usize,
    /// The pairs below the threshold, by score and then by the old URL.
    pub changed: Vec<PairChange>,
    /// The pairs at the threshold or above it, by score and then by the old
    /// URL.
    pub edited: Vec<PairChange>,
    /// The pages of the new site with mojibake, by URL.
    pub mojibake: Vec<PageMojibake>,
}

impl Results {
    /// The number of results for [`FailClass::Content`](super::FailClass::Content):
    /// the `changed` pairs, and the pages with mojibake that their old page
    /// does not have.
    pub fn count(&self) -> usize {
        self.changed.len() + self.new_mojibake()
    }

    /// The number of pages with mojibake that their old page does not have.
    pub fn new_mojibake(&self) -> usize {
        self.mojibake
            .iter()
            .filter(|page| !page.on_old_page)
            .count()
    }
}

/// The sites of the content part: the text of each page, and the origin of
/// the crawl of the new site.
pub(super) struct Sites<'a> {
    /// The text of the pages of the old site.
    pub old: &'a HashMap<Url, Text>,
    /// The text of the pages of the new site.
    pub new: &'a HashMap<Url, Text>,
    /// The origin of the new site, where its crawl landed.
    pub new_origin: &'a Url,
}

/// The content results of `comparison`, with the threshold `threshold`.
pub(super) fn results(
    comparison: &Inventories,
    sites: &Sites<'_>,
    threshold: f64,
    normalizer: &Normalizer,
) -> Results {
    let mut results = Results {
        threshold,
        ..Results::default()
    };
    // The new pages, by the normal form of their URL, that have an old page
    // with mojibake.
    let mut old_mojibake: HashSet<String> = HashSet::new();
    for matched in &comparison.matched {
        let (old_url, new_url) = (matched.old.location(), matched.new.location());
        let (Some(old), Some(new)) = (sites.old.get(old_url), sites.new.get(new_url)) else {
            continue;
        };
        results.compared += 1;
        if old.source() == Source::Body || new.source() == Source::Body {
            results.fallback += 1;
        }
        if !old.mojibake().is_empty() {
            old_mojibake.insert(normalizer.key(new_url));
        }
        let comparison = content::compare(old, new);
        if comparison.is_same() {
            continue;
        }
        let class = if comparison.score < threshold {
            Class::Changed
        } else {
            Class::Edited
        };
        let change = PairChange {
            old: old_url.clone(),
            new: new_url.clone(),
            class,
            comparison,
            old_source: old.source(),
            new_source: new.source(),
            truncated: old.truncated() || new.truncated(),
        };
        match class {
            Class::Changed => results.changed.push(change),
            Class::Edited => results.edited.push(change),
        }
    }
    let by_score = |a: &PairChange, b: &PairChange| {
        a.comparison
            .score
            .total_cmp(&b.comparison.score)
            .then_with(|| a.old.cmp(&b.old))
    };
    results.changed.sort_by(by_score);
    results.edited.sort_by(by_score);

    // Each page of the new site one time, also a new page: the comparison
    // takes the URLs with the same normal form, for example `/blog` and
    // `/blog/`, as one page.
    let mut pages: BTreeMap<String, (&Url, &Text)> = BTreeMap::new();
    let mut urls: Vec<(&Url, &Text)> = sites
        .new
        .iter()
        .filter(|(url, _)| url.origin() == sites.new_origin.origin())
        .collect();
    urls.sort_by(|a, b| a.0.cmp(b.0));
    for (url, text) in urls {
        pages.entry(normalizer.key(url)).or_insert((url, text));
    }
    for (key, (url, text)) in pages {
        let findings = text.mojibake();
        if !findings.is_empty() {
            results.mojibake.push(PageMojibake {
                url: url.clone(),
                findings,
                on_old_page: old_mojibake.contains(&key),
            });
        }
    }
    results.mojibake.sort_by(|a, b| a.url.cmp(&b.url));
    results
}

/// Adds the text lines of `results` to `out`: the `changed` pairs and the
/// pages with mojibake, each list with at most [`TEXT_LIST_LIMIT`] lines,
/// and one line for the `edited` pairs.
pub(super) fn text(out: &mut String, results: &Results) {
    for change in results.changed.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(
            out,
            "content  {} -> {}: the text changed, score {:.2} ({})",
            shown(&change.old),
            shown(&change.new),
            change.comparison.score,
            line_counts(&change.comparison)
        );
    }
    more(out, results.changed.len(), "changed page pair");
    for page in results.mojibake.iter().take(TEXT_LIST_LIMIT) {
        let first = &page.findings[0];
        let repaired = first
            .repaired
            .as_deref()
            .map_or_else(String::new, |repaired| {
                format!(" in place of {}", quoted(repaired))
            });
        let others = match page.findings.len() {
            1 => String::new(),
            2 => ", and 1 other".to_owned(),
            count => format!(", and {} others", count - 1),
        };
        let old = if page.on_old_page {
            ". The old page has mojibake too"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "content  {}: mojibake {}{repaired}{others}{old}",
            shown(&page.url),
            quoted(&first.text)
        );
    }
    more(out, results.mojibake.len(), "page with mojibake");
    if !results.edited.is_empty() {
        let _ = writeln!(
            out,
            "content  {} with a score of {:.2} or more have small text changes. The JSON report lists them.",
            super::text::pairs(results.edited.len()),
            results.threshold
        );
    }
    if results.fallback > 0 {
        let _ = writeln!(
            out,
            "content  {} of {} have no element of the main selector on a site. Their text comes from the whole page, with no header, nav, footer, and aside.",
            results.fallback,
            super::text::pairs(results.compared)
        );
    }
}

/// "1 removed and 2 added lines", "1 removed line", or "2 added lines": the
/// counts of the removed and the added lines of the diff of `comparison`.
fn line_counts(comparison: &Comparison) -> String {
    let (mut removed, mut added) = (0, 0);
    for line in comparison.diff.hunks.iter().flat_map(|hunk| &hunk.lines) {
        match line.kind {
            content::LineKind::Removed => removed += 1,
            content::LineKind::Added => added += 1,
            _ => {}
        }
    }
    let counts: Vec<String> = [(removed, "removed"), (added, "added")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, kind)| format!("{count} {kind}"))
        .collect();
    let noun = if removed.max(added) == 1 {
        "line"
    } else {
        "lines"
    };
    let mut text = format!("{} {noun}", counts.join(" and "));
    if comparison.diff.truncated {
        text.push_str(", diff truncated");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{CrawledPage, Inventory, compare};

    /// A page of a site: its path and the lines of its text.
    type Page<'a> = (&'a str, &'a [&'a str]);

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// The content results of an old site and a new site.
    fn results_of(old: &[Page<'_>], new: &[Page<'_>], threshold: f64) -> Results {
        let site = |origin: &str, pages: &[Page<'_>]| {
            let start = url(origin);
            let texts: HashMap<Url, Text> = pages
                .iter()
                .map(|(path, lines)| {
                    (
                        start.join(path).unwrap(),
                        Text::from_lines(lines.iter().copied()),
                    )
                })
                .collect();
            let crawled = texts
                .keys()
                .map(|page| CrawledPage::new(page.clone(), 200))
                .collect();
            (Inventory::new(&start, crawled), texts)
        };
        let (old_inventory, old_texts) = site("https://old.example/", old);
        let (new_inventory, new_texts) = site("https://new.example/", new);
        let normalizer = Normalizer::new();
        let comparison = compare(&old_inventory, &new_inventory, &[], &normalizer);
        results(
            &comparison,
            &Sites {
                old: &old_texts,
                new: &new_texts,
                new_origin: new_inventory.origin(),
            },
            threshold,
            &normalizer,
        )
    }

    #[test]
    fn mojibake_that_the_old_page_has_too_does_not_count() {
        let results = results_of(
            &[("/a.html", &["GrÃ¶ÃŸe"]), ("/b.html", &["Größe"])],
            &[
                ("/a.html", &["GrÃ¶ÃŸe"]),
                ("/b.html", &["GrÃ¶ÃŸe"]),
                ("/c.html", &["GrÃ¶ÃŸe"]),
            ],
            DEFAULT_THRESHOLD,
        );
        let pages: Vec<(&str, bool)> = results
            .mojibake
            .iter()
            .map(|page| (page.url.path(), page.on_old_page))
            .collect();
        assert_eq!(
            pages,
            [("/a.html", true), ("/b.html", false), ("/c.html", false)]
        );
        // The pair /b.html changed, and two pages have new mojibake.
        assert_eq!(results.changed.len(), 1);
        assert_eq!(results.new_mojibake(), 2);
        assert_eq!(results.count(), 3);
    }

    #[test]
    fn the_threshold_divides_changed_and_edited_pairs() {
        let words = "one two three four five six seven eight nine ten";
        let results = results_of(
            &[("/small.html", &[words]), ("/large.html", &[words])],
            &[
                (
                    "/small.html",
                    &["one two three four five six seven eight nine 10"],
                ),
                ("/large.html", &["one two three four five"]),
            ],
            0.9,
        );
        assert_eq!(results.compared, 2);
        let paths = |pairs: &[PairChange]| -> Vec<String> {
            pairs
                .iter()
                .map(|pair| pair.old.path().to_owned())
                .collect()
        };
        assert_eq!(paths(&results.changed), ["/large.html"]);
        assert_eq!(paths(&results.edited), ["/small.html"]);
        assert_eq!(results.edited[0].class, Class::Edited);
        assert_eq!(results.count(), 1);
    }

    #[test]
    fn the_changed_pairs_are_sorted_by_score() {
        let results = results_of(
            &[("/a.html", &["a b c d"]), ("/b.html", &["a b c d"])],
            &[("/a.html", &["a b c x"]), ("/b.html", &["x y z"])],
            DEFAULT_THRESHOLD,
        );
        let scores: Vec<f64> = results
            .changed
            .iter()
            .map(|pair| pair.comparison.score)
            .collect();
        assert_eq!(scores, [0.0, 0.75]);
    }
}
