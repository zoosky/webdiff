//! The text output of a site comparison ([`super::Report::text`]).

use std::fmt::Write as _;

use super::{Crawled, Report};
use crate::utils::shown;

/// The number of entries of each class that the text output lists. The JSON
/// report lists all entries.
pub const TEXT_LIST_LIMIT: usize = 20;

/// The text summary of `report`: a header line, the notes about the crawls,
/// one line for each of the first [`TEXT_LIST_LIMIT`] missing pages, new
/// pages, SEO results, and content results, and the counts.
pub(super) fn text(report: &Report) -> String {
    let comparison = &report.comparison;
    // A write to a String does not fail.
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Compared {} of {} with {} of {}.",
        pages(comparison.old_pages),
        shown(&report.old.start),
        pages(comparison.new_pages),
        shown(&report.new.start)
    );
    for site in [&report.old, &report.new] {
        notes(&mut out, site);
    }
    let disallowed = &report.disallowed;
    for missing in comparison.missing.iter().take(TEXT_LIST_LIMIT) {
        let reason = match missing.status {
            Some(status) => format!("HTTP {status}"),
            None if disallowed.missing(missing) => {
                "robots.txt of the new site disallows it".to_owned()
            }
            None => "not found in the crawl".to_owned(),
        };
        let _ = writeln!(
            out,
            "missing  {} -> {} ({reason})",
            shown(missing.old.location()),
            shown(&missing.expected)
        );
    }
    more(&mut out, comparison.missing.len(), "missing page");
    for page in comparison.new.iter().take(TEXT_LIST_LIMIT) {
        let _ = match disallowed.new_page(page) {
            Some(old) => writeln!(
                out,
                "new      {} (robots.txt of the old site disallows {})",
                shown(page.location()),
                shown(old)
            ),
            None => writeln!(out, "new      {}", shown(page.location())),
        };
    }
    more(&mut out, comparison.new.len(), "new page");
    super::seo::text(&mut out, &report.seo);
    super::links::text(&mut out, &report.links);
    #[cfg(feature = "content")]
    super::content::text(&mut out, &report.content);
    #[cfg(feature = "visual")]
    if let Some(visual) = &report.visual {
        super::visual::text(&mut out, visual);
    }
    let _ = write!(
        out,
        "Matched: {}. Missing: {}. New: {}. SEO: {}.",
        comparison.matched.len(),
        comparison.missing.len(),
        comparison.new.len(),
        report.seo.count()
    );
    #[cfg(feature = "content")]
    let _ = write!(out, " Content: {}.", report.content.count());
    let _ = write!(out, " Links: {}.", report.links.count());
    #[cfg(feature = "visual")]
    if let Some(visual) = &report.visual {
        let _ = write!(out, " Visual: {}.", visual.count());
    }
    out.push('\n');
    out
}

/// The notes about the crawl of `site`: a start URL that redirects, the
/// pages on other hosts, and a crawl that stopped at its limit.
fn notes(out: &mut String, site: &Crawled) {
    let origin = site.inventory.origin();
    if origin.origin() != site.start.origin() {
        let _ = writeln!(
            out,
            "The start URL {} redirects to {origin}. The comparison uses {origin}.",
            shown(&site.start)
        );
    }
    let others = site.inventory.other_hosts().len();
    if others > 0 {
        let _ = writeln!(
            out,
            "The comparison ignores {} of the crawl of {} on other hosts.",
            pages(others),
            shown(&site.start)
        );
    }
    if let Some(limit) = site.limit_reached {
        let _ = writeln!(
            out,
            "The crawl of {} stopped at its limit of {}. The comparison is partial: a page that the crawl did not reach shows as missing or new.",
            shown(&site.start),
            pages(limit as usize)
        );
    }
}

/// A line for the entries over [`TEXT_LIST_LIMIT`], when there are any.
pub(super) fn more(out: &mut String, count: usize, noun: &str) {
    if count > TEXT_LIST_LIMIT {
        let _ = writeln!(
            out,
            "         ... and {}. The JSON report lists all of them.",
            entries(count - TEXT_LIST_LIMIT, &format!("other {noun}"))
        );
    }
}

/// "1 missing page" or "N missing pages".
fn entries(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// "1 page pair" or "N page pairs".
#[cfg(feature = "content")]
pub(super) fn pairs(count: usize) -> String {
    if count == 1 {
        "1 page pair".to_owned()
    } else {
        format!("{count} page pairs")
    }
}

/// The sentence of the content pairs whose text comes from the whole page,
/// with no "in" at the start: "2 of 7 compared page pairs, no element
/// matched ... Their text comes from ...". It gives the singular for 1
/// (b0025).
#[cfg(feature = "content")]
pub(super) fn fallback(pairs: usize, compared: usize) -> String {
    let compared = if compared == 1 {
        "1 compared page pair".to_owned()
    } else {
        format!("{compared} compared page pairs")
    };
    let their = if pairs == 1 { "Its" } else { "Their" };
    format!(
        "{pairs} of {compared}, no element matched the main selector on a site. {their} text comes from the whole page, with no header, nav, footer, and aside"
    )
}

/// "1 page" or "N pages".
pub(super) fn pages(count: usize) -> String {
    if count == 1 {
        "1 page".to_owned()
    } else {
        format!("{count} pages")
    }
}
