//! The SEO results of a site comparison (f0009): the differences of the
//! metadata of each matched page pair, and the problems of the new site.
//!
//! The crawl reads the metadata of each page
//! ([`Crawler::with_metadata`](crate::crawl::Crawler::with_metadata)), so
//! this part sends no request.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use crate::inventory::{Comparison, MapRule, Normalizer, UrlMapper};
use crate::seo::{self, Difference, Metadata, Problem};
use crate::url::Url;

use super::text::{TEXT_LIST_LIMIT, more};
use crate::utils::shown;

/// A difference of the metadata of one page pair.
#[derive(Clone, Debug)]
pub struct PairDifference {
    /// The page of the old site.
    pub old: Url,
    /// The page of the new site.
    pub new: Url,
    /// The difference.
    pub difference: Difference,
}

/// A problem of the metadata of the new site.
#[derive(Clone, Debug)]
pub struct SiteProblem {
    /// The check.
    pub check: seo::Check,
    /// The pages of the problem, each a URL of the new site: one page, each
    /// page with the same title, each page that a rule of `robots.txt`
    /// disallows, or the sitemap of `no_sitemap`.
    pub pages: Vec<Url>,
    /// The detail: the canonical link, the meta robots value, the title, the
    /// rule of `robots.txt`, the old URL of `sitemap_missing`, or the HTTP
    /// status.
    pub detail: String,
}

/// The SEO results of a comparison.
#[derive(Clone, Debug, Default)]
pub struct Results {
    /// The differences of the matched page pairs, in the order of the
    /// matched pages, and in the order of the fields for each pair.
    pub differences: Vec<PairDifference>,
    /// The problems of the new site.
    pub problems: Vec<SiteProblem>,
}

impl Results {
    /// The number of differences and problems, for [`FailClass::Seo`](super::FailClass::Seo).
    pub fn count(&self) -> usize {
        self.differences.len() + self.problems.len()
    }

    /// Sorts the problems by their first page, as the lists of the report.
    pub(super) fn sort(&mut self) {
        self.problems.sort_by(|a, b| {
            (a.pages.first(), a.check.name()).cmp(&(b.pages.first(), b.check.name()))
        });
    }
}

/// The sites of the SEO part: the metadata of each page, and the origin of
/// the crawl of each site.
pub(super) struct Sites<'a> {
    /// The metadata of the pages of the old site.
    pub old: &'a HashMap<Url, Metadata>,
    /// The origin of the old site, where its crawl landed.
    pub old_origin: &'a Url,
    /// The metadata of the pages of the new site.
    pub new: &'a HashMap<Url, Metadata>,
    /// The origin of the new site.
    pub new_origin: &'a Url,
}

/// The SEO results of `comparison`. A URL field of an old page on the old
/// origin goes through the mapping of the inventory comparison, with
/// `rules`, so a link of a page to itself is no difference.
pub(super) fn results(
    comparison: &Comparison,
    sites: &Sites<'_>,
    rules: &[MapRule],
    normalizer: &Normalizer,
) -> Results {
    let mapper = UrlMapper::new(sites.new_origin).with_rules(rules.iter().cloned());
    let expected = |url: &Url| {
        if url.origin() == sites.old_origin.origin() {
            mapper.map(url)
        } else {
            url.clone()
        }
    };
    let mut results = Results::default();
    // Each page of the new site, by the normal form of its URL, for its
    // checks: the URL, its metadata, and an old page.
    let mut checked: BTreeMap<String, (&Url, &Metadata, Option<&Metadata>)> = BTreeMap::new();
    for matched in &comparison.matched {
        let (old_url, new_url) = (matched.old.location(), matched.new.location());
        let (Some(old), Some(new)) = (sites.old.get(old_url), sites.new.get(new_url)) else {
            continue;
        };
        for difference in seo::compare(old, new, expected, normalizer) {
            results.differences.push(PairDifference {
                old: old_url.clone(),
                new: new_url.clone(),
                difference,
            });
        }
        // More than one old page can map to one new page, for example after
        // a merge. The new page gets its checks one time. Its noindex is a
        // problem when one of its old pages has none.
        let entry = checked
            .entry(normalizer.key(new_url))
            .or_insert((new_url, new, Some(old)));
        if entry.2.is_some_and(Metadata::noindex) && !old.noindex() {
            entry.2 = Some(old);
        }
    }
    for page in &comparison.new {
        if let Some(new) = sites.new.get(page.location()) {
            checked
                .entry(normalizer.key(page.location()))
                .or_insert((page.location(), new, None));
        }
    }
    for (url, new, old) in checked.into_values() {
        results.problems.extend(problems(url, new, old));
    }
    // The pages of the new site, not those on other hosts, and each page one
    // time: the comparison takes the URLs with the same normal form, for
    // example `/blog` and `/blog/`, as one page.
    let mut urls: Vec<(&Url, &Metadata)> = sites
        .new
        .iter()
        .filter(|(url, _)| url.origin() == sites.new_origin.origin())
        .collect();
    urls.sort_by(|a, b| a.0.cmp(b.0));
    let mut pages: BTreeMap<String, (&Url, &Metadata)> = BTreeMap::new();
    for (url, metadata) in urls {
        pages.entry(normalizer.key(url)).or_insert((url, metadata));
    }
    for (title, pages) in seo::duplicate_titles(pages.into_values()) {
        results.problems.push(SiteProblem {
            check: seo::Check::DuplicateTitle,
            pages,
            detail: title,
        });
    }
    // The lists of the report are sorted by URL.
    results.sort();
    results
}

/// The problems of one page of the new site, as [`SiteProblem`] values.
fn problems(url: &Url, new: &Metadata, old: Option<&Metadata>) -> Vec<SiteProblem> {
    seo::check_page(url, new, old)
        .into_iter()
        .map(|Problem { check, url, detail }| SiteProblem {
            check,
            pages: vec![url],
            detail,
        })
        .collect()
}

/// The text of the SEO difference `difference`, for example `title changed
/// from "About us" to "About Example Shop"`. The page comparison
/// (`webdiff::page`, f0020) gives it too.
pub(crate) fn describe(difference: &seo::Difference) -> String {
    let value = |value: &Option<String>| value.as_deref().map_or_else(String::new, quoted);
    match difference.change {
        seo::Change::Changed => {
            let (mut old, mut new) = (value(&difference.old), value(&difference.new));
            // Two long values can be the same in their first 80 characters.
            // Then the line shows them in full.
            if old == new {
                let full = |value: &Option<String>| {
                    value
                        .as_deref()
                        .map_or_else(String::new, |text| quoted_with(text, None))
                };
                (old, new) = (full(&difference.old), full(&difference.new));
            }
            format!("{} changed from {old} to {new}", difference.field.name())
        }
        seo::Change::MissingOnNew => format!(
            "{} is missing on the new page (old: {})",
            difference.field.name(),
            value(&difference.old)
        ),
        seo::Change::NewOnNew => format!(
            "{} is new on the new page: {}",
            difference.field.name(),
            value(&difference.new)
        ),
    }
}

/// Writes one line for each of the first [`TEXT_LIST_LIMIT`] results into
/// `out`.
pub(super) fn text(out: &mut String, results: &Results) {
    let mut lines = Vec::new();
    for entry in &results.differences {
        let what = describe(&entry.difference);
        lines.push(format!(
            "seo      {} -> {}: {what}",
            shown(&entry.old),
            shown(&entry.new)
        ));
    }
    for problem in &results.problems {
        let pages: Vec<String> = problem.pages.iter().map(shown).collect();
        let line = match problem.check {
            seo::Check::CanonicalOtherHost => format!(
                "seo      {}: the canonical link points to an other host: {}",
                pages.join(", "),
                problem.detail
            ),
            seo::Check::Noindex => format!(
                "seo      {}: the new page has {}, and the old page has no noindex",
                pages.join(", "),
                quoted(&problem.detail)
            ),
            seo::Check::DuplicateTitle => format!(
                "seo      the title {} is on {} pages: {}",
                quoted(&problem.detail),
                pages.len(),
                pages.join(", ")
            ),
            seo::Check::RobotsDisallow => {
                let mut list = pages.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                if pages.len() > 3 {
                    list.push_str(", ...");
                }
                format!(
                    "seo      the robots.txt of the new site disallows {} that the old robots.txt allows ({}): {list}",
                    super::text::pages(pages.len()),
                    quoted(&problem.detail)
                )
            }
            seo::Check::SitemapMissing => format!(
                "seo      {}: the new sitemap does not list this page of {} of the old sitemap",
                pages.join(", "),
                problem.detail
            ),
            seo::Check::NoSitemap => format!(
                "seo      {}: the new site has no sitemap ({}), and the old site has one",
                pages.join(", "),
                problem.detail
            ),
            seo::Check::SitemapBroken => format!(
                "seo      {}: the new sitemap lists it, and the crawl gives {}",
                pages.join(", "),
                problem.detail
            ),
        };
        lines.push(line);
    }
    for line in lines.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(out, "{line}");
    }
    more(out, lines.len(), "SEO result");
}

/// `text` in quotes, shortened to 80 characters. The text comes from a
/// page, so a control character or a character that changes the direction
/// of the text has its escape form, for example `\u{1b}`. So a page cannot
/// send an escape sequence to the terminal, or show text in an other order.
pub(super) fn quoted(text: &str) -> String {
    quoted_with(text, Some(80))
}

/// [`quoted`] with the length `limit`, or the full text for `None`.
fn quoted_with(text: &str, limit: Option<usize>) -> String {
    let mut short = String::new();
    for (count, c) in text.chars().enumerate() {
        if Some(count) == limit {
            short.push_str("...");
            break;
        }
        if c.is_control() || is_bidi(c) {
            short.extend(c.escape_default());
        } else {
            short.push(c);
        }
    }
    format!("\"{short}\"")
}

/// True for a character that changes the direction of the text: the marks,
/// the embeddings, the overrides, and the isolates of Unicode.
fn is_bidi(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_character_of_a_page_is_escaped() {
        assert_eq!(quoted("About us"), "\"About us\"");
        assert_eq!(quoted("a\u{1b}[31mred"), "\"a\\u{1b}[31mred\"");
        assert_eq!(quoted("a\u{202e}b"), "\"a\\u{202e}b\"");
        assert_eq!(
            quoted(&"x".repeat(81)),
            format!("\"{}...\"", "x".repeat(80))
        );
    }
}
