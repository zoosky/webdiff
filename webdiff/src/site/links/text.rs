//! The lines of the link check in the text output (f0011).

use std::fmt::Write as _;

use super::{LinkResult, Problem, Results};
use crate::site::text::{TEXT_LIST_LIMIT, more, pages};
use crate::utils::shown;

/// One line for each of the first [`TEXT_LIST_LIMIT`] problems of
/// `results`, and a note on the URLs that the check did not check.
pub(crate) fn text(out: &mut String, results: &Results) {
    for problem in results.problems.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(out, "{}", line(problem));
    }
    more(out, results.problems.len(), "link result");
    if results.unchecked > 0 {
        let _ = writeln!(
            out,
            "The link check has no status for {} of the new site. robots.txt, the scope of the crawl, or its page limit stopped each request.",
            urls(results.unchecked)
        );
    }
    if results.external > 0 || results.external_unchecked > 0 {
        let requests = if results.external == 1 {
            "1 request".to_owned()
        } else {
            format!("{} requests", results.external)
        };
        let _ = writeln!(out, "The link check sent {requests} to other hosts.");
    }
    if results.external_unchecked > 0 {
        let _ = writeln!(
            out,
            "It has no status for {} on other hosts. The guard, the credentials of the site, or the host stopped each check.",
            urls(results.external_unchecked)
        );
    }
}

/// The line of `problem`, for example `links    broken asset
/// https://www.example.com/a.js (HTTP 404) on https://www.example.com/`.
fn line(problem: &Problem) -> String {
    let what = match (problem.result, problem.status, problem.detail.as_deref()) {
        (LinkResult::Broken, Some(status), Some(detail)) => {
            format!(" (HTTP {status} after a redirect to {detail})")
        }
        (LinkResult::Broken, Some(status), None) => format!(" (HTTP {status})"),
        (LinkResult::Broken, None, Some(detail)) => format!(" (no response: {detail})"),
        (LinkResult::Broken, None, None) => " (no response)".to_owned(),
        (LinkResult::Redirected, _, Some(detail)) => format!(" (redirects to {detail})"),
        _ => String::new(),
    };
    let mut on = problem.pages.first().map(shown).unwrap_or_default();
    if problem.pages.len() > 1 {
        let _ = write!(on, " and {}", others(problem.pages.len() - 1));
    }
    format!(
        "links    {} {} {}{what} on {on}",
        problem.result.name(),
        problem.kind.name(),
        shown(&problem.url)
    )
}

/// "1 other page" or "N other pages".
fn others(count: usize) -> String {
    let text = pages(count);
    text.replacen(' ', " other ", 1)
}

/// "1 URL" or "N URLs".
fn urls(count: usize) -> String {
    if count == 1 {
        "1 URL".to_owned()
    } else {
        format!("{count} URLs")
    }
}
