//! The library benchmarks with criterion.
//!
//! `cargo bench` writes the results of criterion 0.8 into the directory of
//! `CRITERION_HOME`. Each benchmark has a directory with
//! `new/benchmark.json` (the ID) and `new/estimates.json` (the statistics,
//! in nanoseconds).

use std::fs;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::results::LibraryResult;

/// The `new/benchmark.json` file of one benchmark.
#[derive(Debug, Deserialize)]
struct Benchmark {
    full_id: String,
}

/// The `new/estimates.json` file of one benchmark.
#[derive(Debug, Deserialize)]
struct Estimates {
    mean: Estimate,
    std_dev: Estimate,
}

/// One estimate of `estimates.json`.
#[derive(Debug, Deserialize)]
struct Estimate {
    point_estimate: f64,
}

/// Runs the criterion benchmarks of this package and reads the results.
///
/// The results go into `home`, so the results of earlier runs in
/// `target/criterion` cannot change the result.
///
/// # Errors
///
/// Returns a message for the user when `cargo bench` fails, or when its
/// results cannot be read.
pub fn run(cargo: &str, workspace: &Path, home: &Path) -> Result<Vec<LibraryResult>, String> {
    let status = Command::new(cargo)
        .current_dir(workspace)
        .env("CRITERION_HOME", home)
        .args([
            "bench",
            "--locked",
            "-p",
            "webdiff-bench",
            "--bench",
            "inventory",
            "--",
            "--noplot",
        ])
        .status()
        .map_err(|error| format!("cargo bench cannot start: {error}"))?;
    if !status.success() {
        return Err(format!("cargo bench failed: {status}"));
    }
    read(home)
}

/// Reads the results of all benchmarks under `home`, sorted by ID.
///
/// # Errors
///
/// Returns a message for the user when a result file cannot be read.
pub fn read(home: &Path) -> Result<Vec<LibraryResult>, String> {
    let mut results = Vec::new();
    collect(home, &mut results)?;
    results.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(results)
}

/// Looks for `new/benchmark.json` below `dir`.
fn collect(dir: &Path, results: &mut Vec<LibraryResult>) -> Result<(), String> {
    let new = dir.join("new");
    if new.join("benchmark.json").is_file() {
        let benchmark: Benchmark = read_json(&new.join("benchmark.json"))?;
        let estimates: Estimates = read_json(&new.join("estimates.json"))?;
        results.push(LibraryResult {
            name: benchmark.full_id,
            mean_ns: estimates.mean.point_estimate,
            stddev_ns: estimates.std_dev.point_estimate,
        });
        return Ok(());
    }
    let entries =
        fs::read_dir(dir).map_err(|error| format!("{} cannot be read: {error}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        // The `report` directory holds HTML, not results.
        if path.is_dir() && path.file_name().is_some_and(|name| name != "report") {
            collect(&path, results)?;
        }
    }
    Ok(())
}

/// Reads and parses one JSON file.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("{} cannot be read: {error}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("{} is not a criterion result: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_of_criterion_0_8_are_read() {
        let home = tempfile::tempdir().unwrap();
        for id in ["inventory/compare/1000", "inventory/key/1000"] {
            let new = home.path().join(id).join("new");
            fs::create_dir_all(&new).unwrap();
            let benchmark = include_str!("../tests/data/criterion-benchmark.json")
                .replace("inventory/compare/1000", id);
            fs::write(new.join("benchmark.json"), benchmark).unwrap();
            fs::write(
                new.join("estimates.json"),
                include_str!("../tests/data/criterion-estimates.json"),
            )
            .unwrap();
        }
        fs::create_dir_all(home.path().join("report")).unwrap();

        let results = read(home.path()).unwrap();

        let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["inventory/compare/1000", "inventory/key/1000"]);
        assert!((results[0].mean_ns - 1_304_219.367_231_465_9).abs() < 1e-6);
        assert!((results[0].stddev_ns - 16_382.115_867_689_363).abs() < 1e-6);
    }

    #[test]
    fn an_empty_home_has_no_results() {
        let home = tempfile::tempdir().unwrap();
        assert!(read(home.path()).unwrap().is_empty());
    }
}
