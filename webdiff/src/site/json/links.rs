//! The link section of the JSON report (f0011).

use serde::Serialize;

use crate::site::links;
use crate::utils::shown;

/// The results of the check of the links and the assets of the new site.
#[derive(Debug, Serialize)]
pub struct Links {
    /// The number of distinct URLs on the new site that its pages refer to.
    pub internal: usize,
    /// The number of requests of the check: the assets, and the links that
    /// the crawl did not request.
    pub requested: usize,
    /// The number of URLs on the new site with no status: `robots.txt`, the
    /// scope of the crawl (`--exclude`, `--include`, and `--depth`), its page
    /// limit, or a client that cannot be built stopped each request.
    pub unchecked: usize,
    /// The number of requests to other hosts: 0 without `--check-external`.
    pub external: usize,
    /// The number of URLs on other hosts with no status, with
    /// `--check-external`. The guard, the credentials of the site, or the
    /// host stopped the check, for example with 403 or 429.
    pub external_unchecked: usize,
    /// The URLs with a problem, by result, then by URL.
    pub problems: Vec<LinkProblem>,
}

/// One URL with a problem.
#[derive(Debug, Serialize)]
pub struct LinkProblem {
    /// `broken`, `to_old_host`, `to_staging`, `mixed_content`, or
    /// `redirected`.
    pub result: &'static str,
    /// `link` or `asset`.
    pub kind: &'static str,
    /// The URL.
    pub url: String,
    /// The HTTP status of a `broken` URL, or `null`.
    pub status: Option<u16>,
    /// The URL after the redirects, for a `redirected` URL and for a
    /// `broken` URL that redirects. Or the reason of a request with no
    /// response, or `null`.
    pub detail: Option<String>,
    /// The pages of the new site where the URL occurs.
    pub pages: Vec<String>,
}

/// The link section of the report.
pub(super) fn links_section(results: &links::Results) -> Links {
    Links {
        internal: results.internal,
        requested: results.requested,
        unchecked: results.unchecked,
        external: results.external,
        external_unchecked: results.external_unchecked,
        problems: results
            .problems
            .iter()
            .map(|problem| LinkProblem {
                result: problem.result.name(),
                kind: problem.kind.name(),
                url: shown(&problem.url),
                status: problem.status,
                detail: problem.detail.clone(),
                pages: problem.pages.iter().map(shown).collect(),
            })
            .collect(),
    }
}
