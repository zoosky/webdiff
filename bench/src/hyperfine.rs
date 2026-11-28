//! The end-to-end benchmark with hyperfine.
//!
//! hyperfine 2.0 writes the JSON format with `schema_version` 2: each result
//! has a `summary` with the statistics of each metric, for example
//! `time_wall_clock` and `memory_peak_resident`.

use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::results::{CliResult, Stats};

/// The hyperfine version that the benchmark requires. Other versions can
/// measure in a different way, so their results do not compare.
pub const VERSION: &str = "2.0.0";

/// The JSON export of hyperfine 2.0.
#[derive(Debug, Deserialize)]
struct Export {
    schema_version: u32,
    results: Vec<ExportResult>,
}

/// One command of the JSON export.
#[derive(Debug, Deserialize)]
struct ExportResult {
    summary: Summary,
}

/// The statistics of the metrics of one command.
#[derive(Debug, Deserialize)]
struct Summary {
    time_wall_clock: Metric,
    memory_peak_resident: Option<Metric>,
    instructions: Option<Metric>,
}

/// The statistics of one metric. hyperfine writes `null` for the standard
/// deviation of fewer than two values.
#[derive(Debug, Deserialize)]
struct Metric {
    count: usize,
    mean: f64,
    stddev: Option<f64>,
    median: f64,
    min: f64,
    max: f64,
}

/// Fails when the installed hyperfine is not [`VERSION`].
///
/// # Errors
///
/// Returns a message with the install command.
pub fn check_version() -> Result<(), String> {
    let install = format!("Install it: cargo install hyperfine --locked --version {VERSION}");
    let output = Command::new("hyperfine")
        .arg("--version")
        .output()
        .map_err(|_| format!("hyperfine is not installed. {install}"))?;
    let found = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if found == format!("hyperfine {VERSION}") {
        Ok(())
    } else {
        Err(format!(
            "The benchmark needs hyperfine {VERSION}, but found \"{found}\". {install}"
        ))
    }
}

/// Runs `program` with `args` in hyperfine, and reads the result.
///
/// hyperfine runs the command with no shell (`-N`). It splits the command
/// with the rules of a POSIX shell, so [`quote`] protects each part. It does
/// one warm-up run and `runs` timed runs.
///
/// # Errors
///
/// Returns a message for the user when hyperfine fails, or when its export
/// cannot be read.
pub fn run(
    name: &str,
    articles: usize,
    program: &str,
    args: &[String],
    runs: u64,
    work_dir: &Path,
) -> Result<CliResult, String> {
    let command = std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ");
    let export = work_dir.join(format!("hyperfine-{articles}.json"));
    let status = Command::new("hyperfine")
        .args(["-N", "--warmup", "1", "--runs", &runs.to_string()])
        .arg("--export-json")
        .arg(&export)
        .args(["--command-name", name, &command])
        .status()
        .map_err(|error| format!("hyperfine cannot start: {error}"))?;
    if !status.success() {
        return Err(format!("hyperfine failed for {name}: {status}"));
    }
    let text = std::fs::read_to_string(&export)
        .map_err(|error| format!("{} cannot be read: {error}", export.display()))?;
    parse(name, articles, &text)
}

/// `text` in single quotes for the POSIX shell rules of hyperfine, so a
/// space, a backslash, or a quote in it stays as it is. A single quote in
/// `text` becomes `'\''`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Reads the first command of a hyperfine 2.0 export.
fn parse(name: &str, articles: usize, json: &str) -> Result<CliResult, String> {
    let export: Export = serde_json::from_str(json)
        .map_err(|error| format!("the hyperfine export is not valid: {error}"))?;
    if export.schema_version != 2 {
        return Err(format!(
            "the hyperfine export has the schema version {}, not 2",
            export.schema_version
        ));
    }
    let summary = export
        .results
        .into_iter()
        .next()
        .ok_or("the hyperfine export has no result")?
        .summary;
    let wall = summary.time_wall_clock;
    let stddev = wall
        .stddev
        .ok_or("the hyperfine export has no standard deviation. Use 2 or more runs")?;
    Ok(CliResult {
        name: name.to_owned(),
        articles,
        runs: wall.count,
        wall_s: Stats {
            mean: wall.mean,
            stddev,
            median: wall.median,
            min: wall.min,
            max: wall.max,
        },
        memory_peak_bytes: summary.memory_peak_resident.map(|metric| metric.mean),
        instructions: summary.instructions.map(|metric| metric.mean),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real export of hyperfine 2.0.0, of three runs of `sleep 0.01`.
    const EXPORT: &str = include_str!("../tests/data/hyperfine-2.0.0.json");

    #[test]
    fn the_export_of_hyperfine_2_0_0_is_read() {
        let result = parse("sleep-test", 0, EXPORT).unwrap();
        assert_eq!(result.runs, 3);
        assert!((result.wall_s.mean - 0.013_460_708).abs() < 1e-12);
        assert!(result.wall_s.min <= result.wall_s.median);
        assert!(result.wall_s.median <= result.wall_s.max);
        assert_eq!(result.memory_peak_bytes, Some(1_409_024.0));
        assert!(result.instructions.is_some());
    }

    #[test]
    fn the_export_of_hyperfine_1_is_refused() {
        let old = r#"{"results": [{"command": "x", "mean": 1.0, "stddev": 0.1}]}"#;
        assert!(parse("x", 0, old).is_err());
    }

    #[test]
    fn a_single_run_has_no_standard_deviation() {
        let json = r#"{"schema_version": 2, "results": [{"summary": {
            "time_wall_clock": {"unit": "second", "count": 1, "mean": 1.0, "stddev": null,
                                "median": 1.0, "min": 1.0, "max": 1.0}}}]}"#;
        assert!(parse("x", 10, json).unwrap_err().contains("2 or more runs"));
    }

    #[test]
    fn quotes_protect_spaces_backslashes_and_quotes() {
        assert_eq!(quote("site"), "'site'");
        assert_eq!(
            quote(r"C:\Users\x\webdiff.exe"),
            r"'C:\Users\x\webdiff.exe'"
        );
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(
            quote("/path with space/webdiff"),
            "'/path with space/webdiff'"
        );
    }

    #[test]
    fn missing_counters_are_none() {
        let json = r#"{"schema_version": 2, "results": [{"summary": {
            "time_wall_clock": {"unit": "second", "count": 2, "mean": 1.0, "stddev": 0.0,
                                "median": 1.0, "min": 1.0, "max": 1.0}}}]}"#;
        let result = parse("x", 10, json).unwrap();
        assert_eq!(result.instructions, None);
        assert_eq!(result.memory_peak_bytes, None);
    }
}
