//! The comparison of two result files.
//!
//! For each metric of a benchmark that both files have, [`rows`] gives the
//! value of the baseline and of the current run. A change over the threshold
//! is a warning, not a failure: shared CI runners can differ by 10 to 20
//! percent between two runs of the same code.

use std::fmt::Write as _;

use crate::results::Results;

/// The unit of a metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Seconds.
    Seconds,
    /// Nanoseconds.
    Nanoseconds,
    /// Bytes.
    Bytes,
    /// A count, for example of CPU instructions.
    Count,
}

/// One metric of one benchmark, in the baseline and in the current run. For
/// each metric, a lower value is better.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The benchmark name.
    pub benchmark: String,
    /// The metric, for example `wall time`.
    pub metric: &'static str,
    /// The unit of the two values.
    pub unit: Unit,
    /// The value of the baseline.
    pub baseline: f64,
    /// The value of the current run.
    pub current: f64,
}

/// The result of a comparison of one row with the threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The current run is worse by more than the threshold.
    Worse,
    /// The current run is better by more than the threshold.
    Better,
    /// The change is in the threshold.
    Same,
}

impl Row {
    /// The relative change from the baseline, for example `0.12` for 12
    /// percent more. A rise from a baseline of 0 is infinite, so it is
    /// worse for each threshold.
    pub fn change(&self) -> f64 {
        match (self.baseline == 0.0, self.current == 0.0) {
            (true, true) => 0.0,
            (true, false) => f64::INFINITY,
            (false, _) => (self.current - self.baseline) / self.baseline,
        }
    }

    /// The change in percent for the tables, for example `+12.0%`, or
    /// `from 0` for a rise from a baseline of 0.
    pub fn change_text(&self) -> String {
        let change = self.change();
        if change.is_infinite() {
            "from 0".to_owned()
        } else {
            format!("{:+.1}%", change * 100.0)
        }
    }

    /// Compares the change with `threshold`, a fraction such as `0.10`.
    pub fn verdict(&self, threshold: f64) -> Verdict {
        let change = self.change();
        if change > threshold {
            Verdict::Worse
        } else if change < -threshold {
            Verdict::Better
        } else {
            Verdict::Same
        }
    }
}

/// The rows of the metrics that `baseline` and `current` both have, in the
/// order of `current`.
pub fn rows(baseline: &Results, current: &Results) -> Vec<Row> {
    let mut rows = Vec::new();
    for now in &current.cli {
        let Some(then) = baseline.cli.iter().find(|then| then.name == now.name) else {
            continue;
        };
        let mut push = |metric, unit, before: Option<f64>, after: Option<f64>| {
            if let (Some(baseline), Some(current)) = (before, after) {
                rows.push(Row {
                    benchmark: now.name.clone(),
                    metric,
                    unit,
                    baseline,
                    current,
                });
            }
        };
        push(
            "wall time",
            Unit::Seconds,
            Some(then.wall_s.mean),
            Some(now.wall_s.mean),
        );
        push(
            "peak memory",
            Unit::Bytes,
            then.memory_peak_bytes,
            now.memory_peak_bytes,
        );
        push(
            "instructions",
            Unit::Count,
            then.instructions,
            now.instructions,
        );
    }
    for now in &current.library {
        if let Some(then) = baseline.library.iter().find(|then| then.name == now.name) {
            rows.push(Row {
                benchmark: now.name.clone(),
                metric: "time",
                unit: Unit::Nanoseconds,
                baseline: then.mean_ns,
                current: now.mean_ns,
            });
        }
    }
    rows
}

/// The names of the benchmarks of `baseline` that `current` does not have,
/// in the order of `baseline`. Their regressions stay hidden, so the caller
/// warns about them.
pub fn missing_benchmarks(baseline: &Results, current: &Results) -> Vec<String> {
    let cli = baseline
        .cli
        .iter()
        .map(|then| &then.name)
        .filter(|name| current.cli.iter().all(|now| &now.name != *name));
    let library = baseline
        .library
        .iter()
        .map(|then| &then.name)
        .filter(|name| current.library.iter().all(|now| &now.name != *name));
    cli.chain(library).cloned().collect()
}

/// A note when the two runs come from different machines or toolchains, or
/// `None` when they compare.
pub fn environment_note(baseline: &Results, current: &Results) -> Option<String> {
    let (a, b) = (&baseline.environment, &current.environment);
    let mut differences = Vec::new();
    if (&a.os, &a.arch, a.cpus) != (&b.os, &b.arch, b.cpus) {
        differences.push(format!(
            "the machine ({} {} with {} CPUs, then {} {} with {} CPUs)",
            a.os, a.arch, a.cpus, b.os, b.arch, b.cpus
        ));
    }
    if a.runner != b.runner {
        differences.push(format!("the runner ({}, then {})", a.runner, b.runner));
    }
    if a.rustc != b.rustc {
        differences.push(format!("the toolchain ({}, then {})", a.rustc, b.rustc));
    }
    (!differences.is_empty()).then(|| {
        format!(
            "The two runs differ in {}. A change can come from this difference.",
            differences.join(", and ")
        )
    })
}

/// A value with its unit, for example `1.23 s` or `52.3 µs`.
pub fn format_value(value: f64, unit: Unit) -> String {
    match unit {
        Unit::Seconds if value < 1.0 => format!("{:.1} ms", value * 1e3),
        Unit::Seconds => format!("{value:.3} s"),
        Unit::Nanoseconds if value >= 1e6 => format!("{:.2} ms", value / 1e6),
        Unit::Nanoseconds if value >= 1e3 => format!("{:.1} µs", value / 1e3),
        Unit::Nanoseconds => format!("{value:.0} ns"),
        Unit::Bytes => format!("{:.1} MB", value / 1e6),
        Unit::Count => format!("{:.1} M", value / 1e6),
    }
}

/// The verdict as a word for the tables.
fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Worse => "worse",
        Verdict::Better => "better",
        Verdict::Same => "same",
    }
}

/// The comparison as a plain text table.
pub fn text_table(rows: &[Row], threshold: f64) -> String {
    let mut text = String::new();
    let width = rows
        .iter()
        .map(|row| row.benchmark.len() + row.metric.len() + 1)
        .max()
        .unwrap_or(0)
        .max("BENCHMARK".len());
    // A write to a String does not fail.
    let _ = writeln!(
        text,
        "{:<width$}  {:>12}  {:>12}  {:>8}  RESULT",
        "BENCHMARK", "BASELINE", "CURRENT", "CHANGE"
    );
    for row in rows {
        let _ = writeln!(
            text,
            "{:<width$}  {:>12}  {:>12}  {:>8}  {}",
            format!("{} {}", row.benchmark, row.metric),
            format_value(row.baseline, row.unit),
            format_value(row.current, row.unit),
            row.change_text(),
            verdict_word(row.verdict(threshold))
        );
    }
    text
}

/// The comparison as a Markdown table, for the job summary of GitHub
/// Actions.
pub fn markdown_table(rows: &[Row], threshold: f64) -> String {
    let mut text = String::from(
        "| Benchmark | Metric | Baseline | Current | Change | Result |\n|---|---|---:|---:|---:|---|\n",
    );
    for row in rows {
        let _ = writeln!(
            text,
            "| {} | {} | {} | {} | {} | {} |",
            row.benchmark,
            row.metric,
            format_value(row.baseline, row.unit),
            format_value(row.current, row.unit),
            row.change_text(),
            verdict_word(row.verdict(threshold))
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;

    #[test]
    fn rows_pair_the_metrics_of_the_same_benchmark() {
        let baseline = sample("v0.2.0");
        let mut current = sample("v0.3.0");
        current.cli[0].wall_s.mean = 1.25;
        current.library[0].mean_ns = 850_000.0;

        let rows = rows(&baseline, &current);

        let summary: Vec<_> = rows
            .iter()
            .map(|row| (row.benchmark.as_str(), row.metric, row.verdict(0.10)))
            .collect();
        // `instructions` is None in both runs, so it has no row.
        assert_eq!(
            summary,
            [
                ("site/1000", "wall time", Verdict::Worse),
                ("site/1000", "peak memory", Verdict::Same),
                ("inventory/compare/1000", "time", Verdict::Better),
            ]
        );
        assert!((rows[0].change() - 0.25).abs() < 1e-12);
    }

    #[test]
    fn a_benchmark_of_only_one_run_has_no_row() {
        let baseline = sample("v0.2.0");
        let mut current = sample("v0.3.0");
        current.cli[0].name = "site/5000".to_owned();
        current.library.clear();
        assert!(rows(&baseline, &current).is_empty());
    }

    #[test]
    fn the_verdict_uses_the_threshold() {
        let row = |current| Row {
            benchmark: "b".to_owned(),
            metric: "time",
            unit: Unit::Nanoseconds,
            baseline: 100.0,
            current,
        };
        assert_eq!(row(110.0).verdict(0.10), Verdict::Same);
        assert_eq!(row(111.0).verdict(0.10), Verdict::Worse);
        assert_eq!(row(89.0).verdict(0.10), Verdict::Better);
    }

    #[test]
    fn a_rise_from_0_is_worse() {
        let row = |baseline, current| Row {
            benchmark: "b".to_owned(),
            metric: "peak memory",
            unit: Unit::Bytes,
            baseline,
            current,
        };
        assert_eq!(row(0.0, 50e6).verdict(0.10), Verdict::Worse);
        assert_eq!(row(0.0, 50e6).change_text(), "from 0");
        assert_eq!(row(0.0, 0.0).verdict(0.10), Verdict::Same);
        assert_eq!(row(100.0, 125.0).change_text(), "+25.0%");
    }

    #[test]
    fn the_benchmarks_that_the_current_run_does_not_have() {
        let baseline = sample("v0.2.0");
        let mut current = sample("v0.3.0");
        assert!(missing_benchmarks(&baseline, &current).is_empty());
        current.cli[0].name = "site/5000".to_owned();
        current.library.clear();
        assert_eq!(
            missing_benchmarks(&baseline, &current),
            ["site/1000", "inventory/compare/1000"]
        );
    }

    #[test]
    fn a_different_machine_gives_a_note() {
        let baseline = sample("v0.2.0");
        let mut current = sample("v0.3.0");
        assert_eq!(environment_note(&baseline, &current), None);
        current.environment.cpus = 8;
        current.environment.runner = "local".to_owned();
        let note = environment_note(&baseline, &current).unwrap();
        assert!(note.contains("with 4 CPUs, then linux x86_64 with 8 CPUs"));
        assert!(note.contains("the runner (GitHub Actions ubuntu24, then local)"));
    }

    #[test]
    fn values_have_readable_units() {
        assert_eq!(format_value(0.25, Unit::Seconds), "250.0 ms");
        assert_eq!(format_value(1.5, Unit::Seconds), "1.500 s");
        assert_eq!(format_value(1_304_219.0, Unit::Nanoseconds), "1.30 ms");
        assert_eq!(format_value(52_305.0, Unit::Nanoseconds), "52.3 µs");
        assert_eq!(format_value(830.0, Unit::Nanoseconds), "830 ns");
        assert_eq!(format_value(50_000_000.0, Unit::Bytes), "50.0 MB");
    }

    #[test]
    fn the_tables_show_each_row() {
        let baseline = sample("v0.2.0");
        let mut current = sample("v0.3.0");
        current.cli[0].wall_s.mean = 1.25;
        let rows = rows(&baseline, &current);

        let text = text_table(&rows, 0.10);
        assert!(text.contains("site/1000 wall time"), "{text}");
        assert!(text.contains("+25.0%  worse"), "{text}");

        let markdown = markdown_table(&rows, 0.10);
        assert!(
            markdown.contains("| site/1000 | wall time | 1.000 s | 1.250 s | +25.0% | worse |"),
            "{markdown}"
        );
    }
}
