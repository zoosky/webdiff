//! `webdiff-bench`: the benchmarks of webdiff across releases.
//!
//! - `run` generates an old site and a new site, serves them with the
//!   fixture server, and times `webdiff site` on them with hyperfine. Then
//!   it runs the criterion benchmarks of the library. It writes one result
//!   file.
//! - `compare` compares a result file with the result file of the previous
//!   release, and warns about each metric that is worse by more than the
//!   threshold.
//! - `generate` writes the generated sites into a directory, for a look by
//!   hand with the fixture server.
//! - `hyperfine-version` prints the hyperfine version that `run` requires.
//!
//! The Benchmark workflow (`.github/workflows/benchmark.yml`) runs `run`
//! and `compare` for each release tag. A release commits the result file to
//! `benchmarks/results/`.

mod compare;
mod criterion;
mod hyperfine;
mod results;

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand};
use webdiff_fixture_server::generated as site;
use webdiff_fixture_server::{FixtureServer, Options};

use crate::results::{CliResult, Environment, Results, SCHEMA_VERSION};

/// The command line of `webdiff-bench`.
#[derive(Parser)]
#[command(about = "Benchmarks of the webdiff CLI and library across releases")]
struct Args {
    #[command(subcommand)]
    command: Commands,
}

/// The subcommands of `webdiff-bench`.
#[derive(Subcommand)]
enum Commands {
    /// Run the benchmarks and write a result file.
    Run {
        /// The release tag (for example v0.2.0), or `unreleased`.
        #[arg(long, default_value = "unreleased")]
        version: String,
        /// The result file. The default is target/bench-results/VERSION.json.
        #[arg(long)]
        output: Option<PathBuf>,
        /// The article counts of the generated sites, separated by commas.
        #[arg(long, value_delimiter = ',', default_values_t = [100, 1000])]
        articles: Vec<usize>,
        /// The number of timed runs of each CLI benchmark, 2 or more.
        #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(2..))]
        runs: u64,
        /// Do not run the CLI benchmarks.
        #[arg(long)]
        skip_cli: bool,
        /// Do not run the library benchmarks.
        #[arg(long)]
        skip_library: bool,
        /// Build and time the CLI for this target triple, for example
        /// x86_64-unknown-linux-musl, the static Linux binary (f0028). The
        /// default is the host. The target must be installed.
        #[arg(long, value_name = "TRIPLE")]
        target: Option<String>,
    },
    /// Compare a result file with the result file of the previous release.
    Compare {
        /// The result file of the current run.
        current: PathBuf,
        /// The result file to compare with. The default is the file of the
        /// previous release in the results directory.
        #[arg(long)]
        baseline: Option<PathBuf>,
        /// The directory with the result files of the releases. The default
        /// is benchmarks/results in the workspace.
        #[arg(long)]
        results_dir: Option<PathBuf>,
        /// The change, in percent, that gives a warning.
        #[arg(long, default_value_t = 10.0)]
        threshold: f64,
    },
    /// Write the generated old site and new site into a directory, for a
    /// look by hand with the fixture server.
    Generate {
        /// The directory for the sites `old` and `new`.
        dir: PathBuf,
        /// The number of articles of each site.
        #[arg(long, default_value_t = 1000)]
        articles: usize,
    },
    /// Print the hyperfine version that `run` requires.
    HyperfineVersion,
}

fn main() -> ExitCode {
    let result = match Args::parse().command {
        Commands::Run {
            version,
            output,
            articles,
            runs,
            skip_cli,
            skip_library,
            target,
        } => run(
            &version,
            output,
            &articles,
            runs,
            (skip_cli, skip_library),
            target.as_deref(),
        ),
        Commands::Compare {
            current,
            baseline,
            results_dir,
            threshold,
        } => compare_files(
            &current,
            baseline.as_deref(),
            &results_dir.unwrap_or_else(|| workspace_root().join("benchmarks").join("results")),
            threshold,
        ),
        Commands::Generate { dir, articles } => site::generate(&dir, articles)
            .map(|expected| println!("Wrote the sites to {}: {expected:?}", dir.display()))
            .map_err(|error| format!("the sites cannot be generated: {error}")),
        Commands::HyperfineVersion => {
            println!("{}", hyperfine::VERSION);
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("webdiff-bench: {message}");
            ExitCode::FAILURE
        }
    }
}

/// The root directory of the workspace.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the bench crate is in the workspace")
        .to_path_buf()
}

/// The first line of the output of `program args`, or `None`.
fn output_line(program: &str, args: &[&str], dir: &Path) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output
        .status
        .success()
        .then(|| text.lines().next().unwrap_or_default().trim().to_owned())
}

/// Runs the benchmarks and writes the result file. `skip` tells if the
/// CLI benchmarks and the library benchmarks are skipped. With `triple`, the
/// CLI benchmarks build and time the CLI for that target, not for the host.
fn run(
    version: &str,
    output: Option<PathBuf>,
    articles: &[usize],
    runs: u64,
    (skip_cli, skip_library): (bool, bool),
    triple: Option<&str>,
) -> Result<(), String> {
    let workspace = workspace_root();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let target = target_dir(&cargo, &workspace)?;
    let work = tempfile::tempdir().map_err(|error| format!("no temporary directory: {error}"))?;
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());

    let mut results = Results {
        schema_version: SCHEMA_VERSION,
        version: version.to_owned(),
        commit: output_line("git", &["rev-parse", "HEAD"], &workspace)
            .unwrap_or_else(|| "unknown".to_owned()),
        date: results::utc_date(seconds),
        environment: environment(&workspace),
        cli: Vec::new(),
        library: Vec::new(),
    };

    if !skip_cli {
        hyperfine::check_version()?;
        cargo_build_cli(&cargo, &workspace, triple)?;
        // Cargo puts the build of an other target into a directory of its
        // own, `TARGET/TRIPLE/release`.
        let release = match triple {
            Some(triple) => target.join(triple).join("release"),
            None => target.join("release"),
        };
        let webdiff = release.join(format!("webdiff{}", std::env::consts::EXE_SUFFIX));
        for &count in articles {
            results
                .cli
                .push(cli_benchmark(&webdiff, count, runs, work.path())?);
        }
    }
    if !skip_library {
        results.library = criterion::run(&cargo, &workspace, &work.path().join("criterion"))?;
    }

    let output =
        output.unwrap_or_else(|| target.join("bench-results").join(format!("{version}.json")));
    results
        .write(&output)
        .map_err(|error| format!("{} cannot be written: {error}", output.display()))?;
    println!("Wrote the results to {}.", output.display());
    Ok(())
}

/// The cargo target directory of the workspace.
fn target_dir(cargo: &str, workspace: &Path) -> Result<PathBuf, String> {
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(workspace)
        .output()
        .map_err(|error| format!("cargo metadata cannot start: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("the output of cargo metadata is not valid: {error}"))?;
    metadata["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| "cargo metadata gives no target directory".to_owned())
}

/// Builds the release binary of the CLI, for the target `triple` or for
/// the host.
fn cargo_build_cli(cargo: &str, workspace: &Path, triple: Option<&str>) -> Result<(), String> {
    let mut args = vec!["build", "--release", "--locked", "-p", "webdiff_cli"];
    if let Some(triple) = triple {
        args.extend(["--target", triple]);
    }
    let status = Command::new(cargo)
        .args(args)
        .current_dir(workspace)
        .status()
        .map_err(|error| format!("cargo build cannot start: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo build of the CLI failed: {status}"))
    }
}

/// The machine and the toolchain of this run.
fn environment(workspace: &Path) -> Environment {
    let runner = if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
        let image = std::env::var("ImageOS")
            .or_else(|_| std::env::var("RUNNER_OS"))
            .unwrap_or_else(|_| "unknown".to_owned());
        format!("GitHub Actions {image}")
    } else {
        "local".to_owned()
    };
    Environment {
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        cpus: std::thread::available_parallelism().map_or(1, usize::from),
        rustc: output_line("rustc", &["--version"], workspace)
            .unwrap_or_else(|| "unknown".to_owned()),
        runner,
    }
}

/// Generates the sites with `articles` articles, checks one run of
/// `webdiff site` on them, and times it with hyperfine.
fn cli_benchmark(
    webdiff: &Path,
    articles: usize,
    runs: u64,
    work: &Path,
) -> Result<CliResult, String> {
    let sites = work.join(format!("sites-{articles}"));
    let expected = site::generate(&sites, articles)
        .map_err(|error| format!("the sites cannot be generated: {error}"))?;
    let options = Options {
        sites_dir: sites,
        ..Options::default()
    };
    let start = |name| {
        FixtureServer::start_with(name, options.clone())
            .map_err(|error| format!("the fixture server of {name} cannot start: {error}"))
    };
    let (old, new) = (start(site::OLD)?, start(site::NEW)?);
    let program = webdiff.to_string_lossy();
    // The generated sites have missing pages. `--fail-on none` keeps the
    // exit status at 0, so the check and hyperfine accept the run.
    let args = [
        "site".to_owned(),
        format!("{}/", old.url()),
        format!("{}/", new.url()),
        "--map".to_owned(),
        site::MAP_RULE.to_owned(),
        "--fail-on".to_owned(),
        "none".to_owned(),
    ];

    let output = Command::new(webdiff)
        .args(&args)
        .output()
        .map_err(|error| format!("{program} cannot start: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let found = counts(&stdout);
    let wanted = (
        expected.old_pages,
        expected.new_pages,
        expected.matched,
        expected.missing,
        expected.new,
    );
    if !output.status.success() || found != Some(wanted) {
        return Err(format!(
            "webdiff site gave an other result than the generated sites need, so the benchmark stops.\nExpected (old, new, matched, missing, new): {wanted:?}\nstdout:\n{stdout}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    hyperfine::run(
        &format!("site/{articles}"),
        articles,
        &program,
        &args,
        runs,
        work,
    )
}

/// The counts of the output of `webdiff site`: the pages of the old site and
/// of the new site, and the matched, missing, and new pages.
fn counts(stdout: &str) -> Option<(usize, usize, usize, usize, usize)> {
    let number = |text: &str| -> Option<usize> {
        text.trim_start()
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    };
    let header = stdout.lines().find(|line| line.starts_with("Compared "))?;
    let old = number(header.strip_prefix("Compared ")?)?;
    let new = number(header.split(" with ").nth(1)?)?;
    let last = stdout.lines().find(|line| line.starts_with("Matched: "))?;
    let mut parts = last.split(". ");
    let mut value = |label: &str| number(parts.next()?.trim().strip_prefix(label)?);
    Some((
        old,
        new,
        value("Matched:")?,
        value("Missing:")?,
        value("New:")?,
    ))
}

/// True when the process runs in GitHub Actions.
fn in_github_actions() -> bool {
    std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true")
}

/// Prints a warning, also as an annotation in GitHub Actions.
fn warn(message: &str) {
    println!("Warning: {message}");
    if in_github_actions() {
        println!("::warning title=Benchmark::{message}");
    }
}

/// Appends `text` to the job summary of GitHub Actions, when there is one.
fn add_to_job_summary(text: &str) -> Result<(), String> {
    let Ok(summary) = std::env::var("GITHUB_STEP_SUMMARY") else {
        return Ok(());
    };
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(&summary)
        .map_err(|error| format!("{summary} cannot be opened: {error}"))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("{summary} cannot be written: {error}"))
}

/// Compares `current` with `baseline`, or with the previous release in
/// `results_dir`, and prints the table.
///
/// In GitHub Actions, each worse metric and each warning also gives an
/// annotation, and the job summary gets the table. A run with no earlier
/// release gets a job summary that says so.
///
/// # Errors
///
/// Returns a message for the user when a result file cannot be read, when
/// `results_dir` does not exist, or when the job summary cannot be written.
fn compare_files(
    current: &Path,
    baseline: Option<&Path>,
    results_dir: &Path,
    threshold: f64,
) -> Result<(), String> {
    let now = Results::read(current).map_err(|error| error.to_string())?;
    let then = match baseline {
        Some(path) => Some((
            path.to_path_buf(),
            Results::read(path).map_err(|error| error.to_string())?,
        )),
        None => {
            let previous = now.previous_in(results_dir)?;
            for path in &previous.incompatible {
                warn(&format!(
                    "{} has an other schema version, so the comparison ignores it.",
                    path.display()
                ));
            }
            previous.found
        }
    };
    let Some((then_path, then)) = then else {
        let message = format!(
            "No earlier release has a result file in {}. This run is the first baseline.",
            results_dir.display()
        );
        println!("{message}");
        return add_to_job_summary(&format!("## Benchmark: {}\n\n{message}\n", now.version));
    };

    let fraction = threshold / 100.0;
    let rows = compare::rows(&then, &now);
    let title = format!(
        "{} ({}) against {} ({})",
        now.version,
        short(&now.commit),
        then.version,
        then_path.display()
    );
    println!("Benchmark: {title}");
    let note = compare::environment_note(&then, &now);
    if let Some(note) = &note {
        println!("Note: {note}");
    }
    for name in compare::missing_benchmarks(&then, &now) {
        warn(&format!(
            "{} has the benchmark {name}, but the current run does not. Its regressions stay hidden.",
            then.version
        ));
    }
    if rows.is_empty() {
        warn("No metric of the two runs compares.");
    }
    print!("{}", compare::text_table(&rows, fraction));
    let worse: Vec<&compare::Row> = rows
        .iter()
        .filter(|row| row.verdict(fraction) == compare::Verdict::Worse)
        .collect();
    println!(
        "{} of {} metrics are worse by more than {threshold}%.",
        worse.len(),
        rows.len()
    );
    if in_github_actions() {
        for row in &worse {
            println!(
                "::warning title=Benchmark regression::{} {} is {} against {}",
                row.benchmark,
                row.metric,
                row.change_text(),
                then.version
            );
        }
    }

    let mut text = format!("## Benchmark: {title}\n\n");
    if let Some(note) = &note {
        text.push_str(&format!("{note}\n\n"));
    }
    text.push_str(&compare::markdown_table(&rows, fraction));
    add_to_job_summary(&text)
}

/// The first 7 characters of a commit hash.
fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counts_of_the_output_of_webdiff_site() {
        let stdout = "Compared 103 pages of http://127.0.0.1:1/ with 1 page of http://127.0.0.1:2/.\n\
                      missing  http://127.0.0.1:1/a -> http://127.0.0.1:2/a (not found in the crawl)\n\
                      Matched: 101. Missing: 2. New: 0.\n";
        assert_eq!(counts(stdout), Some((103, 1, 101, 2, 0)));
        assert_eq!(counts("Matched: 1. Missing: 0. New: 0.\n"), None);
    }
}
