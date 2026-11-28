//! The result file of one benchmark run.
//!
//! A release commits its result file to `benchmarks/results/vX.Y.Z.json`.
//! [`Results::previous_in`] finds the result file of the release before, so
//! `webdiff-bench compare` can show the change.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The version of the format of the result file. Change it when a field
/// changes its meaning, so `compare` can refuse an incompatible file.
pub const SCHEMA_VERSION: u32 = 1;

/// The results of one benchmark run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Results {
    /// The format version of this file ([`SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// The release tag (`v0.2.0`), or `unreleased`.
    pub version: String,
    /// The commit that the run measured.
    pub commit: String,
    /// The UTC date of the run, as `YYYY-MM-DD`.
    pub date: String,
    /// The machine and the toolchain of the run.
    pub environment: Environment,
    /// The end-to-end runs of `webdiff site`.
    pub cli: Vec<CliResult>,
    /// The criterion benchmarks of the library.
    pub library: Vec<LibraryResult>,
}

/// The machine and the toolchain of a run. Results compare only between
/// runs on the same kind of machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    /// The operating system, for example `linux`.
    pub os: String,
    /// The CPU architecture, for example `x86_64`.
    pub arch: String,
    /// The number of CPUs that the process can use.
    pub cpus: usize,
    /// The output of `rustc --version`.
    pub rustc: String,
    /// The CI runner image (for example `GitHub Actions ubuntu24`), or
    /// `local`.
    pub runner: String,
}

/// Summary statistics of a set of measurements.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// The mean.
    pub mean: f64,
    /// The standard deviation.
    pub stddev: f64,
    /// The median.
    pub median: f64,
    /// The smallest value.
    pub min: f64,
    /// The largest value.
    pub max: f64,
}

/// The end-to-end result of `webdiff site` on one pair of generated sites.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliResult {
    /// The benchmark name, for example `site/1000`.
    pub name: String,
    /// The number of articles of each generated site.
    pub articles: usize,
    /// The number of timed runs.
    pub runs: usize,
    /// The wall-clock time of a run, in seconds.
    pub wall_s: Stats,
    /// The mean peak resident memory of a run, in bytes.
    pub memory_peak_bytes: Option<f64>,
    /// The mean count of CPU instructions of a run. It is `None` when the
    /// machine does not give access to the CPU counters.
    pub instructions: Option<f64>,
}

/// The result of one criterion benchmark of the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryResult {
    /// The benchmark ID, for example `inventory/compare/1000`.
    pub name: String,
    /// The mean time of one iteration, in nanoseconds.
    pub mean_ns: f64,
    /// The standard deviation of the time of one iteration, in nanoseconds.
    pub stddev_ns: f64,
}

impl Results {
    /// Reads a result file.
    ///
    /// # Errors
    ///
    /// Returns a message for the user when the file cannot be read, is not
    /// a result file, or has an other [`SCHEMA_VERSION`].
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("{} cannot be read: {error}", path.display()))?;
        let results: Self = serde_json::from_str(&text)
            .map_err(|error| format!("{} is not a result file: {error}", path.display()))?;
        if results.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "{} has the schema version {}. This webdiff-bench reads version {SCHEMA_VERSION}.",
                path.display(),
                results.schema_version
            ));
        }
        Ok(results)
    }

    /// Writes the result file, with a final newline.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of a failed write.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        fs::write(path, text)
    }

    /// The release version of these results, or `None` for `unreleased`.
    pub fn release(&self) -> Option<semver::Version> {
        release_version(&self.version)
    }

    /// The result file in `dir` of the release before these results.
    ///
    /// For a release, that is the highest release that is lower. For
    /// `unreleased`, it is the highest release. The function ignores files
    /// that are not result files, and the file of these results.
    ///
    /// # Errors
    ///
    /// Returns a message for the user when `dir` cannot be read.
    pub fn previous_in(&self, dir: &Path) -> Result<Option<(PathBuf, Results)>, String> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{} cannot be read: {error}", dir.display())),
        };
        let current = self.release();
        let mut best: Option<(semver::Version, PathBuf, Results)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Ok(results) = Results::read(&path) else {
                continue;
            };
            let Some(version) = results.release() else {
                continue;
            };
            let earlier = current.as_ref().is_none_or(|current| version < *current);
            let higher = best.as_ref().is_none_or(|(found, _, _)| version > *found);
            if earlier && higher {
                best = Some((version, path, results));
            }
        }
        Ok(best.map(|(_, path, results)| (path, results)))
    }
}

/// The semver version of a release tag such as `v0.2.0`, or `None`.
fn release_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

/// The UTC date of `seconds` after the Unix epoch, as `YYYY-MM-DD`.
///
/// This is the `civil_from_days` algorithm of Howard Hinnant, for dates
/// from 1970.
pub fn utc_date(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64 + 719_468;
    let era = days / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A result file of the version `version`.
    pub(crate) fn sample(version: &str) -> Results {
        Results {
            schema_version: SCHEMA_VERSION,
            version: version.to_owned(),
            commit: "0123456".to_owned(),
            date: "2026-11-28".to_owned(),
            environment: Environment {
                os: "linux".to_owned(),
                arch: "x86_64".to_owned(),
                cpus: 4,
                rustc: "rustc 1.100.1".to_owned(),
                runner: "GitHub Actions ubuntu24".to_owned(),
            },
            cli: vec![CliResult {
                name: "site/1000".to_owned(),
                articles: 1000,
                runs: 10,
                wall_s: Stats {
                    mean: 1.0,
                    stddev: 0.1,
                    median: 1.0,
                    min: 0.9,
                    max: 1.2,
                },
                memory_peak_bytes: Some(50_000_000.0),
                instructions: None,
            }],
            library: vec![LibraryResult {
                name: "inventory/compare/1000".to_owned(),
                mean_ns: 1_000_000.0,
                stddev_ns: 10_000.0,
            }],
        }
    }

    #[test]
    fn a_result_file_survives_a_write_and_a_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results/v0.2.0.json");
        let results = sample("v0.2.0");
        results.write(&path).unwrap();
        assert_eq!(Results::read(&path).unwrap(), results);
    }

    #[test]
    fn an_other_schema_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v0.2.0.json");
        let mut results = sample("v0.2.0");
        results.schema_version = SCHEMA_VERSION + 1;
        results.write(&path).unwrap();
        assert!(Results::read(&path).unwrap_err().contains("schema version"));
    }

    #[test]
    fn the_previous_release_is_the_highest_lower_version() {
        let dir = tempfile::tempdir().unwrap();
        for version in ["v0.2.0", "v0.10.0", "v0.3.1", "unreleased"] {
            sample(version)
                .write(&dir.path().join(format!("{version}.json")))
                .unwrap();
        }
        fs::write(dir.path().join("notes.json"), "{}").unwrap();
        fs::write(dir.path().join("README.md"), "text").unwrap();

        let previous = |version: &str| {
            sample(version)
                .previous_in(dir.path())
                .unwrap()
                .map(|(_, results)| results.version)
        };
        assert_eq!(previous("v0.10.0").as_deref(), Some("v0.3.1"));
        assert_eq!(previous("v0.3.0").as_deref(), Some("v0.2.0"));
        assert_eq!(previous("v0.2.0"), None);
        assert_eq!(previous("unreleased").as_deref(), Some("v0.10.0"));
    }

    #[test]
    fn a_missing_results_directory_has_no_previous_release() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("none");
        assert_eq!(sample("v0.2.0").previous_in(&missing).unwrap(), None);
    }

    #[test]
    fn utc_dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(1_798_416_000), "2026-12-28");
        assert_eq!(utc_date(1_795_824_000 - 1), "2026-11-27");
    }
}
