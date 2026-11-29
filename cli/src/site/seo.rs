//! The SEO part of `webdiff site` (f0009): the differences of the metadata of
//! each matched page pair, and the problems of the new site.
//!
//! The crawl reads the metadata of each page (`Crawler::with_metadata`), so
//! this part sends no request.

use std::collections::HashMap;
use std::fmt::Write as _;

use webdiff::inventory::{Comparison, MapRule, Normalizer, UrlMapper};
use webdiff::seo::{self, Difference, Metadata, Problem};
use webdiff::url::Url;

use super::{TEXT_LIST_LIMIT, more};
use crate::crawl::shown;

/// A difference of the metadata of one page pair.
pub struct PairDifference {
    /// The page of the old site.
    pub old: Url,
    /// The page of the new site.
    pub new: Url,
    /// The difference.
    pub difference: Difference,
}

/// A problem of the metadata of the new site.
pub struct SiteProblem {
    /// The check.
    pub check: seo::Check,
    /// The pages of the problem: one page, or each page with the same title.
    pub pages: Vec<Url>,
    /// The detail: the canonical link, the meta robots value, or the title.
    pub detail: String,
}

/// The SEO results of a comparison.
#[derive(Default)]
pub struct Results {
    /// The differences of the matched page pairs, in the order of the
    /// matched pages, and in the order of the fields for each pair.
    pub differences: Vec<PairDifference>,
    /// The problems of the new site.
    pub problems: Vec<SiteProblem>,
}

impl Results {
    /// The number of differences and problems, for `--fail-on seo`.
    pub fn count(&self) -> usize {
        self.differences.len() + self.problems.len()
    }
}

/// The sites of the SEO part: the metadata of each page, and the origin of
/// the crawl of each site.
pub struct Sites<'a> {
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
pub fn results(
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
        results.problems.extend(problems(new_url, new, Some(old)));
    }
    for page in &comparison.new {
        if let Some(new) = sites.new.get(page.location()) {
            results
                .problems
                .extend(problems(page.location(), new, None));
        }
    }
    // The pages of the new site, not those on other hosts.
    let pages = sites
        .new
        .iter()
        .filter(|(url, _)| url.origin() == sites.new_origin.origin());
    for (title, pages) in seo::duplicate_titles(pages) {
        results.problems.push(SiteProblem {
            check: seo::Check::DuplicateTitle,
            pages,
            detail: title,
        });
    }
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

/// Writes one line for each of the first [`TEXT_LIST_LIMIT`] results into
/// `out`.
pub fn text(out: &mut String, results: &Results) {
    let mut lines = Vec::new();
    for entry in &results.differences {
        let difference = &entry.difference;
        let value = |value: &Option<String>| value.as_deref().map_or_else(String::new, quoted);
        let what = match difference.change {
            seo::Change::Changed => format!(
                "{} changed from {} to {}",
                difference.field.name(),
                value(&difference.old),
                value(&difference.new)
            ),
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
        };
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
fn quoted(text: &str) -> String {
    let mut short = String::new();
    for (count, c) in text.chars().enumerate() {
        if count == 80 {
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
