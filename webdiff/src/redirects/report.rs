//! The reports of a redirect check (f0005): a text summary
//! ([`Report::text`]), and a JSON report ([`Report::to_json`]).
//!
//! `cli/README.md` describes the JSON schema. Change [`SCHEMA_VERSION`] when
//! a field changes its meaning, or when you remove a field. A new field does
//! not need a new version. Each URL has its password hidden (`***`).

use std::fmt::Write;

use serde::Serialize;

use super::{Outcome, Report};
use crate::inventory::TrailingSlash;
use crate::utils::shown;

/// The version of the schema of the JSON report of a redirect check.
pub const SCHEMA_VERSION: u32 = 1;

/// The number of results that the text output lists. The JSON report lists
/// all results.
pub const TEXT_LIST_LIMIT: usize = 20;

/// The JSON report. `cli/README.md` describes each field.
#[derive(Debug, Serialize)]
struct Json {
    schema_version: u32,
    tool: Tool,
    command: &'static str,
    source: String,
    options: Options,
    summary: Summary,
    fail_on: Vec<&'static str>,
    failed: bool,
    results: Vec<Result>,
}

/// The program that wrote the report.
#[derive(Debug, Serialize)]
struct Tool {
    name: &'static str,
    version: &'static str,
}

/// The options of the check.
#[derive(Debug, Serialize)]
struct Options {
    host: String,
    target: String,
    rules: Vec<String>,
    max_redirects: usize,
    trailing_slash: &'static str,
}

/// The counts of the report: the checked URLs, the URLs with no request,
/// and each result.
#[derive(Debug, Serialize)]
struct Summary {
    urls: usize,
    skipped: usize,
    ok: usize,
    wrong_target: usize,
    not_permanent: usize,
    chain_too_long: usize,
    broken: usize,
    #[serde(rename = "loop")]
    loops: usize,
}

/// The check of one old URL.
#[derive(Debug, Serialize)]
struct Result {
    old: String,
    request: String,
    expected: String,
    result: &'static str,
    #[serde(rename = "final")]
    last: String,
    error: Option<String>,
    steps: Vec<Step>,
}

/// One request of a chain.
#[derive(Debug, Serialize)]
struct Step {
    url: String,
    status: Option<u16>,
    location: Option<String>,
}

/// The JSON report of `report`.
pub(super) fn json(report: &Report) -> String {
    let checked = &report.checked;
    let count = |outcome| report.count(outcome);
    let json = Json {
        schema_version: SCHEMA_VERSION,
        tool: Tool {
            name: "webdiff",
            version: env!("CARGO_PKG_VERSION"),
        },
        command: "redirects",
        source: report.source.clone(),
        options: Options {
            host: shown(&report.host),
            target: shown(&report.target),
            rules: report.rules.iter().map(ToString::to_string).collect(),
            max_redirects: report.max_redirects,
            trailing_slash: match report.trailing_slash {
                TrailingSlash::Keep => "keep",
                TrailingSlash::Ignore => "ignore",
            },
        },
        summary: Summary {
            urls: checked.len(),
            skipped: report.skipped,
            ok: count(Outcome::Ok),
            wrong_target: count(Outcome::WrongTarget),
            not_permanent: count(Outcome::NotPermanent),
            chain_too_long: count(Outcome::ChainTooLong),
            broken: count(Outcome::Broken),
            loops: count(Outcome::Loop),
        },
        fail_on: report
            .fail_on
            .iter()
            .map(|outcome| outcome.name())
            .collect(),
        failed: report.failed(),
        results: checked
            .iter()
            .map(|item| Result {
                old: shown(&item.old),
                request: shown(&item.chain.request),
                expected: shown(&item.chain.expected),
                result: item.chain.outcome.name(),
                last: shown(item.chain.last_url()),
                error: item.chain.error.clone(),
                steps: item
                    .chain
                    .steps
                    .iter()
                    .map(|step| Step {
                        url: shown(&step.url),
                        status: step.status,
                        location: step.location.as_ref().map(shown),
                    })
                    .collect(),
            })
            .collect(),
    };
    // The report has only strings, numbers, and lists, so it serializes.
    let mut text = serde_json::to_string_pretty(&json).unwrap_or_default();
    text.push('\n');
    text
}

/// The text summary of `report`: a header line, each chain that is not
/// `ok` with its steps (the first [`TEXT_LIST_LIMIT`]), and the counts.
pub(super) fn text(report: &Report) -> String {
    let checked = &report.checked;
    // A write to a String does not fail.
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Checked {} of {} on {}. The chains must end on {}.",
        entries(checked.len(), "old URL"),
        report.source,
        shown(&report.host),
        shown(&report.target)
    );
    if report.skipped > 0 {
        let verb = if report.skipped == 1 {
            "it matches"
        } else {
            "they match"
        };
        let _ = writeln!(
            out,
            "The check sent no request for {}, because {verb} a pattern of `exclude`.",
            entries(report.skipped, "old URL")
        );
    }
    let problems: Vec<&super::Checked> = checked
        .iter()
        .filter(|item| item.chain.outcome != Outcome::Ok)
        .collect();
    for item in problems.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(
            out,
            "{:<14} {} -> {}",
            item.chain.outcome.name(),
            shown(&item.old),
            shown(&item.chain.expected)
        );
        for step in &item.chain.steps {
            let status = step
                .status
                .map_or_else(|| "---".to_owned(), |status| status.to_string());
            match &step.location {
                Some(next) => {
                    let _ = writeln!(out, "    {status} {} -> {}", shown(&step.url), shown(next));
                }
                None => {
                    let _ = writeln!(out, "    {status} {}", shown(&step.url));
                }
            }
        }
        if let Some(error) = &item.chain.error {
            let _ = writeln!(out, "    {error}");
        }
    }
    if problems.len() > TEXT_LIST_LIMIT {
        let _ = writeln!(
            out,
            "And {} more. The JSON report has all of them.",
            entries(problems.len() - TEXT_LIST_LIMIT, "result")
        );
    }
    let counts: Vec<String> = Outcome::ALL
        .iter()
        .rev()
        .map(|outcome| format!("{} {}", report.count(*outcome), outcome.name()))
        .collect();
    let _ = writeln!(out, "{}.", counts.join(", "));
    out
}

/// "1 old URL" or "N old URLs".
fn entries(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}
