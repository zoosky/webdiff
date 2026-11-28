//! The reports of the `redirects` command (f0005): a text summary, and a
//! JSON report.
//!
//! `cli/README.md` describes the JSON schema. Change [`SCHEMA_VERSION`] when
//! a field changes its meaning, or when you remove a field. A new field does
//! not need a new version. Each URL has its password hidden (`***`).

use std::fmt::Write;

use serde::Serialize;
use webdiff::redirects::{Chain, Outcome};

use crate::crawl::shown;
use crate::site::{TEXT_LIST_LIMIT, entries};

/// The version of the schema of the JSON report of `redirects`.
pub const SCHEMA_VERSION: u32 = 1;

/// The input of the reports, apart from the chains.
pub struct Input<'a> {
    /// The source of the old URLs, as `--from` named it, for a message.
    pub source: String,
    /// The number of old URLs that match `--blacklist-url`, which got no
    /// request.
    pub skipped: usize,
    /// The origin that received the requests (`--host`).
    pub host: &'a webdiff::url::Url,
    /// The origin where the chains must end (`--target`).
    pub target: &'a webdiff::url::Url,
    /// The mapping rules, in their text form.
    pub rules: Vec<String>,
    /// The value of `--max-redirects`.
    pub max_redirects: usize,
    /// True for `--strict-trailing-slash`.
    pub strict_trailing_slash: bool,
    /// The names of the results of `--fail-on`.
    pub fail_on: Vec<&'static str>,
    /// True when a result of `--fail-on` occurs.
    pub failed: bool,
}

/// One checked old URL.
pub struct Checked {
    /// The old URL.
    pub old: webdiff::url::Url,
    /// Its checked chain.
    pub chain: Chain,
}

/// The JSON report. `cli/README.md` describes each field.
#[derive(Debug, Serialize)]
struct Report {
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

/// The number of chains with `outcome`.
pub fn count(checked: &[Checked], outcome: Outcome) -> usize {
    checked
        .iter()
        .filter(|item| item.chain.outcome == outcome)
        .count()
}

/// The JSON report of `checked`.
pub fn json(input: &Input<'_>, checked: &[Checked]) -> String {
    let report = Report {
        schema_version: SCHEMA_VERSION,
        tool: Tool {
            name: "webdiff",
            version: env!("CARGO_PKG_VERSION"),
        },
        command: "redirects",
        source: input.source.clone(),
        options: Options {
            host: shown(input.host),
            target: shown(input.target),
            rules: input.rules.clone(),
            max_redirects: input.max_redirects,
            trailing_slash: if input.strict_trailing_slash {
                "keep"
            } else {
                "ignore"
            },
        },
        summary: Summary {
            urls: checked.len(),
            skipped: input.skipped,
            ok: count(checked, Outcome::Ok),
            wrong_target: count(checked, Outcome::WrongTarget),
            not_permanent: count(checked, Outcome::NotPermanent),
            chain_too_long: count(checked, Outcome::ChainTooLong),
            broken: count(checked, Outcome::Broken),
            loops: count(checked, Outcome::Loop),
        },
        fail_on: input.fail_on.clone(),
        failed: input.failed,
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
    let mut text = serde_json::to_string_pretty(&report).unwrap_or_default();
    text.push('\n');
    text
}

/// The text summary of `checked`: a header line, each chain that is not
/// `ok` with its steps (the first [`TEXT_LIST_LIMIT`]), and the counts.
pub fn text(input: &Input<'_>, checked: &[Checked]) -> String {
    // A write to a String does not fail.
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Checked {} of {} on {}. The chains must end on {}.",
        entries(checked.len(), "old URL"),
        input.source,
        shown(input.host),
        shown(input.target)
    );
    if input.skipped > 0 {
        let _ = writeln!(
            out,
            "The check sent no request for {}, because of --blacklist-url.",
            entries(input.skipped, "old URL")
        );
    }
    let problems: Vec<&Checked> = checked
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
            "And {} more. --format json has all of them.",
            entries(problems.len() - TEXT_LIST_LIMIT, "result")
        );
    }
    let counts: Vec<String> = Outcome::ALL
        .iter()
        .rev()
        .map(|outcome| format!("{} {}", count(checked, *outcome), outcome.name()))
        .collect();
    let _ = writeln!(out, "{}.", counts.join(", "));
    out
}
