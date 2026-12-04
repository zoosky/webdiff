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
    /// The target triple of the CLI, for example `x86_64-unknown-linux-musl`,
    /// or no field for the default target (f0028). A file of an earlier
    /// version has no field, and reads as the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The cargo profile of the CLI, for example `dist`, or no field for
    /// `release`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The CPU model, for example `AMD EPYC 7763 64-Core Processor`, or no
    /// field when it is not known (f0030). The runners of one image can have
    /// different CPUs, and their timings then differ much.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<String>,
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

/// The reason why [`Results::read`] refused a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The file cannot be read.
    Io(String),
    /// The file is not a result file.
    Format(String),
    /// The file is a result file of an other [`SCHEMA_VERSION`].
    Schema(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message) | Self::Format(message) | Self::Schema(message) => {
                f.write_str(message)
            }
        }
    }
}

/// The schema version of a JSON file, to tell an old result file from a
/// file that is not a result file.
#[derive(Deserialize)]
struct SchemaOnly {
    schema_version: u32,
}

/// The result file of the previous release, and the result files that
/// [`Results::previous_in`] cannot compare.
#[derive(Debug, Default)]
pub struct Previous {
    /// The path and the results of the previous release, if any.
    pub found: Option<(PathBuf, Results)>,
    /// The result files with an other [`SCHEMA_VERSION`].
    pub incompatible: Vec<PathBuf>,
}

impl Results {
    /// Reads a result file.
    ///
    /// # Errors
    ///
    /// Returns a [`ReadError`] when the file cannot be read, is not a result
    /// file, or has an other [`SCHEMA_VERSION`].
    pub fn read(path: &Path) -> Result<Self, ReadError> {
        let text = fs::read_to_string(path).map_err(|error| {
            ReadError::Io(format!("{} cannot be read: {error}", path.display()))
        })?;
        if let Ok(SchemaOnly { schema_version }) = serde_json::from_str(&text)
            && schema_version != SCHEMA_VERSION
        {
            return Err(ReadError::Schema(format!(
                "{} has the schema version {schema_version}. This webdiff-bench reads version {SCHEMA_VERSION}.",
                path.display()
            )));
        }
        serde_json::from_str(&text).map_err(|error| {
            ReadError::Format(format!("{} is not a result file: {error}", path.display()))
        })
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
    /// that are not result files, and the file of these results. It lists
    /// the result files of an other [`SCHEMA_VERSION`] in
    /// [`Previous::incompatible`], so the caller can warn about them.
    ///
    /// # Errors
    ///
    /// Returns a message for the user when `dir` does not exist or cannot be
    /// read.
    pub fn previous_in(&self, dir: &Path) -> Result<Previous, String> {
        let entries = fs::read_dir(dir)
            .map_err(|error| format!("{} cannot be read: {error}", dir.display()))?;
        let current = self.release();
        let mut previous = Previous::default();
        let mut best: Option<(semver::Version, PathBuf, Results)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let results = match Results::read(&path) {
                Ok(results) => results,
                Err(ReadError::Schema(_)) => {
                    previous.incompatible.push(path);
                    continue;
                }
                Err(_) => continue,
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
        previous.found = best.map(|(_, path, results)| (path, results));
        previous.incompatible.sort();
        Ok(previous)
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

    #[test]
    fn a_file_with_no_build_reads_as_the_default_build() {
        let mut json = serde_json::to_value(sample("v0.3.0")).unwrap();
        let environment = json["environment"].as_object_mut().unwrap();
        assert!(!environment.contains_key("target"), "{json}");
        environment.remove("profile");

        let results: Results = serde_json::from_value(json).unwrap();

        assert_eq!(results.environment.target, None);
        assert_eq!(results.environment.profile, None);
    }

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
                target: None,
                profile: None,
                cpu: None,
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
        assert!(matches!(Results::read(&path), Err(ReadError::Schema(_))));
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
                .found
                .map(|(_, results)| results.version)
        };
        assert_eq!(previous("v0.10.0").as_deref(), Some("v0.3.1"));
        assert_eq!(previous("v0.3.0").as_deref(), Some("v0.2.0"));
        assert_eq!(previous("v0.2.0"), None);
        assert_eq!(previous("unreleased").as_deref(), Some("v0.10.0"));
    }

    #[test]
    fn a_missing_results_directory_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("none");
        assert!(sample("v0.2.0").previous_in(&missing).is_err());
    }

    #[test]
    fn a_result_file_of_an_other_schema_version_is_listed() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = sample("v0.1.0");
        old.schema_version = SCHEMA_VERSION + 1;
        old.write(&dir.path().join("v0.1.0.json")).unwrap();

        let previous = sample("v0.2.0").previous_in(dir.path()).unwrap();

        assert!(previous.found.is_none());
        assert_eq!(previous.incompatible, [dir.path().join("v0.1.0.json")]);
    }

    #[test]
    fn utc_dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(1_798_416_000), "2026-12-28");
        assert_eq!(utc_date(1_795_824_000 - 1), "2026-11-27");
    }
}
