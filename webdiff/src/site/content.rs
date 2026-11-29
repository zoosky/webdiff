//! The content results of a site comparison (f0010): the comparison of the
//! main text of each matched page pair, and the mojibake of the new site.
//!
//! The crawl reads the text of each page
//! ([`Crawler::with_content`](crate::crawl::Crawler::with_content)), so this
//! part sends no request.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    /// True when each finding of this page is also on an old page of it,
    /// with the same broken text. Then the migration did not cause the
    /// mojibake, and the page does not count for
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

    /// The number of pages with mojibake that their old pages do not have
    /// (see [`PageMojibake::on_old_page`]).
    pub fn new_mojibake(&self) -> usize {
        self.mojibake
            .iter()
            .filter(|page| !page.on_old_page)
            .count()
    }
}

/// The texts of the pages of the old site and of the new site, by the URL
/// where each page is.
pub(super) type Texts = (HashMap<Url, Text>, HashMap<Url, Text>);

/// The content results of `comparison`, from the `texts` of both sites. The
/// comparison of the texts can take seconds for a large site, so it runs on
/// a thread for blocking work, not on a thread of the async runtime.
pub(super) async fn run(
    comparison: &Inventories,
    texts: Texts,
    new_origin: Url,
    threshold: f64,
    normalizer: Normalizer,
) -> Results {
    let pairs: Vec<(Url, Url)> = comparison
        .matched
        .iter()
        .map(|matched| {
            (
                matched.old.location().clone(),
                matched.new.location().clone(),
            )
        })
        .collect();
    let task = tokio::task::spawn_blocking(move || {
        let (old, new) = texts;
        results(
            &pairs,
            &Sites {
                old: &old,
                new: &new,
                new_origin: &new_origin,
            },
            threshold,
            &normalizer,
        )
    });
    match task.await {
        Ok(results) => results,
        Err(error) => match error.try_into_panic() {
            // A panic of the comparison is a panic of the check.
            Ok(payload) => std::panic::resume_unwind(payload),
            // The runtime stops, and with it the check: no results.
            Err(_) => Results {
                threshold,
                ..Results::default()
            },
        },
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

/// The content results of the matched page `pairs` (the URL of each old
/// page and of its new page), with the threshold `threshold`. The pairs are
/// compared in parallel, on as many threads as the machine has (f0024).
fn results(
    pairs: &[(Url, Url)],
    sites: &Sites<'_>,
    threshold: f64,
    normalizer: &Normalizer,
) -> Results {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    results_with(pairs, sites, threshold, normalizer, threads)
}

/// The outcome of one matched page pair, before the merge of the results.
struct PairOutcome {
    /// True when the text of a page of the pair comes from the whole page.
    fallback: bool,
    /// The normal form of the URL of the new page, and the broken texts of
    /// the mojibake of the old page, when it has mojibake.
    old_mojibake: Option<(String, Vec<String>)>,
    /// The change of the pair, when its words differ.
    change: Option<PairChange>,
}

/// [`results`] on at most `threads` threads. The results are the same for
/// each number of threads.
fn results_with(
    pairs: &[(Url, Url)],
    sites: &Sites<'_>,
    threshold: f64,
    normalizer: &Normalizer,
    threads: usize,
) -> Results {
    let mut results = Results {
        threshold,
        ..Results::default()
    };
    let outcomes = parallel_map(pairs, threads, |(old_url, new_url)| {
        outcome(old_url, new_url, sites, threshold, normalizer)
    });
    // The broken texts of the mojibake of the old pages, by the normal form
    // of the URL of their new page.
    let mut old_mojibake: HashMap<String, HashSet<String>> = HashMap::new();
    for outcome in outcomes.into_iter().flatten() {
        results.compared += 1;
        if outcome.fallback {
            results.fallback += 1;
        }
        if let Some((key, broken)) = outcome.old_mojibake {
            old_mojibake.entry(key).or_default().extend(broken);
        }
        match outcome.change {
            Some(change) if change.class == Class::Changed => results.changed.push(change),
            Some(change) => results.edited.push(change),
            None => {}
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
    let pages: Vec<(String, (&Url, &Text))> = pages.into_iter().collect();
    let findings = parallel_map(&pages, threads, |(_, (_, text))| text.mojibake());
    for ((key, (url, _)), findings) in pages.into_iter().zip(findings) {
        if !findings.is_empty() {
            // One new broken text makes the page count, also when the old
            // page has other mojibake.
            let on_old_page = old_mojibake
                .get(&key)
                .is_some_and(|old| findings.iter().all(|finding| old.contains(&finding.text)));
            results.mojibake.push(PageMojibake {
                url: url.clone(),
                findings,
                on_old_page,
            });
        }
    }
    results.mojibake.sort_by(|a, b| a.url.cmp(&b.url));
    results
}

/// The outcome of the pair of `old_url` and `new_url`, or `None` when a page
/// of the pair has no text, for example a PDF.
fn outcome(
    old_url: &Url,
    new_url: &Url,
    sites: &Sites<'_>,
    threshold: f64,
    normalizer: &Normalizer,
) -> Option<PairOutcome> {
    let (old, new) = (sites.old.get(old_url)?, sites.new.get(new_url)?);
    let broken = old.mojibake();
    let old_mojibake = (!broken.is_empty()).then(|| {
        (
            normalizer.key(new_url),
            broken.into_iter().map(|finding| finding.text).collect(),
        )
    });
    let comparison = content::compare(old, new);
    let change = (!comparison.is_same()).then(|| PairChange {
        old: old_url.clone(),
        new: new_url.clone(),
        class: if comparison.score < threshold {
            Class::Changed
        } else {
            Class::Edited
        },
        comparison,
        old_source: old.source(),
        new_source: new.source(),
        truncated: old.truncated() || new.truncated(),
    });
    Some(PairOutcome {
        fallback: old.source() == Source::Body || new.source() == Source::Body,
        old_mojibake,
        change,
    })
}

/// `f` of each item of `items`, in the order of the items, on at most
/// `threads` scoped threads. Each thread takes the next item from a shared
/// counter, so a slow item does not hold up a whole share of the items. A
/// panic of `f` is a panic of this function.
fn parallel_map<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let threads = threads.min(items.len());
    if threads <= 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            break;
                        };
                        out.push((index, f(item)));
                    }
                    out
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            })
            .collect()
    });
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, value)| value).collect()
}

/// Adds the text lines of `results` to `out`: the `changed` pairs and the
/// pages with mojibake, each list with at most [`TEXT_LIST_LIMIT`] lines,
/// and one line for the `edited` pairs. A score has its four decimals, so a
/// `changed` score never shows as the threshold.
pub(super) fn text(out: &mut String, results: &Results) {
    for change in results.changed.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(
            out,
            "content  {} -> {}: the text changed, score {} ({})",
            shown(&change.old),
            shown(&change.new),
            change.comparison.score,
            line_counts(&change.comparison)
        );
    }
    more(out, results.changed.len(), "changed page pair");
    // The check gives at most MAX_FINDINGS findings for a page, so that
    // number is a lower limit.
    let limited = |count: usize| {
        if count == content::MAX_FINDINGS {
            " or more"
        } else {
            ""
        }
    };
    for page in results.mojibake.iter().take(TEXT_LIST_LIMIT) {
        let first = &page.findings[0];
        let repaired = first
            .repaired
            .as_deref()
            .map_or_else(String::new, |repaired| {
                format!(" in place of {}", quoted(repaired))
            });
        let count = page.findings.len();
        let others = match count {
            1 => String::new(),
            2 => ", and 1 other".to_owned(),
            _ => format!(", and {}{} others", count - 1, limited(count)),
        };
        let old = if page.on_old_page {
            ". The old page has the same mojibake"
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
    more(out, results.mojibake.len(), "mojibake page");
    if !results.edited.is_empty() {
        let count = results.edited.len();
        let _ = writeln!(
            out,
            "content  {} with a score of {} or more {} small text changes. The JSON report lists {}.",
            super::text::pairs(count),
            results.threshold,
            if count == 1 { "has" } else { "have" },
            if count == 1 { "it" } else { "them" }
        );
    }
    if results.fallback > 0 {
        let _ = writeln!(
            out,
            "content  In {} of {} compared page pairs, no element matched the main selector on a site. Their text comes from the whole page, with no header, nav, footer, and aside.",
            results.fallback, results.compared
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
        results_on(old, new, threshold, None)
    }

    /// [`results_of`] on `threads` threads, or on the threads of the
    /// machine.
    fn results_on(
        old: &[Page<'_>],
        new: &[Page<'_>],
        threshold: f64,
        threads: Option<usize>,
    ) -> Results {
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
        let pairs: Vec<(Url, Url)> = comparison
            .matched
            .iter()
            .map(|matched| {
                (
                    matched.old.location().clone(),
                    matched.new.location().clone(),
                )
            })
            .collect();
        let sites = Sites {
            old: &old_texts,
            new: &new_texts,
            new_origin: new_inventory.origin(),
        };
        match threads {
            Some(threads) => results_with(&pairs, &sites, threshold, &normalizer, threads),
            None => results(&pairs, &sites, threshold, &normalizer),
        }
    }

    /// The facts of `results` that a report shows, for a comparison.
    fn summary(results: &Results) -> String {
        let pairs = |pairs: &[PairChange]| -> Vec<(String, f64, usize)> {
            pairs
                .iter()
                .map(|pair| {
                    (
                        pair.old.path().to_owned(),
                        pair.comparison.score,
                        pair.comparison.diff.hunks.len(),
                    )
                })
                .collect()
        };
        let mojibake: Vec<(String, bool, usize)> = results
            .mojibake
            .iter()
            .map(|page| {
                (
                    page.url.path().to_owned(),
                    page.on_old_page,
                    page.findings.len(),
                )
            })
            .collect();
        format!(
            "{} {} {:?} {:?} {:?}",
            results.compared,
            results.fallback,
            pairs(&results.changed),
            pairs(&results.edited),
            mojibake
        )
    }

    #[test]
    fn the_results_are_the_same_on_one_thread_and_on_many() {
        let paths: Vec<String> = (0..60).map(|n| format!("/page-{n}.html")).collect();
        let old_lines: Vec<Vec<String>> = (0..60)
            .map(|n| {
                (0..20)
                    .map(|line| format!("Line {line} of page {n}."))
                    .collect()
            })
            .collect();
        // Each third page changed one line, each fifth page lost its text,
        // and each seventh page has mojibake.
        let new_lines: Vec<Vec<String>> = old_lines
            .iter()
            .enumerate()
            .map(|(n, lines)| {
                let mut lines = lines.clone();
                if n % 3 == 0 {
                    lines[n % 20] = format!("Changed line of page {n}.");
                }
                if n % 5 == 0 {
                    lines.truncate(2);
                }
                if n % 7 == 0 {
                    lines.push("GrÃ¶ÃŸe".to_owned());
                }
                lines
            })
            .collect();
        let old_refs: Vec<Vec<&str>> = old_lines
            .iter()
            .map(|lines| lines.iter().map(String::as_str).collect())
            .collect();
        let new_refs: Vec<Vec<&str>> = new_lines
            .iter()
            .map(|lines| lines.iter().map(String::as_str).collect())
            .collect();
        let old: Vec<Page<'_>> = paths
            .iter()
            .zip(&old_refs)
            .map(|(path, lines)| (path.as_str(), lines.as_slice()))
            .collect();
        let new: Vec<Page<'_>> = paths
            .iter()
            .zip(&new_refs)
            .map(|(path, lines)| (path.as_str(), lines.as_slice()))
            .collect();

        let one = summary(&results_on(&old, &new, DEFAULT_THRESHOLD, Some(1)));
        for threads in [2, 4, 7, 64] {
            let many = summary(&results_on(&old, &new, DEFAULT_THRESHOLD, Some(threads)));
            assert_eq!(one, many, "{threads} threads");
        }
        // The test compares real results: 20 changed pairs, 9 pages with
        // mojibake.
        assert!(one.contains("page-3.html"), "{one}");
    }

    #[test]
    fn parallel_map_keeps_the_order() {
        let items: Vec<usize> = (0..1000).collect();
        let doubled = parallel_map(&items, 8, |item| item * 2);
        assert_eq!(
            doubled,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
        assert_eq!(
            parallel_map(&[] as &[usize], 8, |item| *item),
            Vec::<usize>::new()
        );
    }

    #[test]
    #[should_panic(expected = "item 500")]
    fn a_panic_of_a_parallel_item_is_a_panic_of_the_map() {
        let items: Vec<usize> = (0..1000).collect();
        parallel_map(&items, 4, |item| {
            assert!(*item != 500, "item 500");
            *item
        });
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
    fn new_mojibake_counts_also_when_the_old_page_has_other_mojibake() {
        let results = results_of(
            &[("/a.html", &["Itâ€™s old"])],
            &[("/a.html", &["Itâ€™s old", "GrÃ¶ÃŸe"])],
            DEFAULT_THRESHOLD,
        );
        assert_eq!(results.mojibake.len(), 1);
        assert!(!results.mojibake[0].on_old_page);
        assert_eq!(results.new_mojibake(), 1);
    }

    #[test]
    fn the_text_output_names_the_counts_with_the_right_words() {
        let mut results = results_of(
            &[(
                "/a.html",
                &["one two three four five six seven eight nine ten"],
            )],
            &[(
                "/a.html",
                &["one two three four five six seven eight nine 10"],
            )],
            0.9,
        );
        results.fallback = 1;
        results.compared = 1;
        let mut out = String::new();
        text(&mut out, &results);
        assert!(
            out.contains(
                "content  1 page pair with a score of 0.9 or more has small text changes. The JSON report lists it.\n"
            ),
            "{out}"
        );
        assert!(
            out.contains("content  In 1 of 1 compared page pairs, no element matched"),
            "{out}"
        );
    }

    #[test]
    fn a_changed_score_shows_its_four_decimals() {
        // One changed word of 19: the score 0.9474, which two decimals would
        // show as 0.95, the threshold.
        let results = results_of(
            &[("/a.html", &["a b c d e f g h i j k l m n o p q r s"])],
            &[("/a.html", &["a b c d e f g h i j k l m n o p q r x"])],
            DEFAULT_THRESHOLD,
        );
        assert_eq!(results.changed[0].comparison.score, 0.9474);
        let mut out = String::new();
        text(&mut out, &results);
        assert!(out.contains("the text changed, score 0.9474 ("), "{out}");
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
