---
title: 'F0019: Benchmark the CLI and the library across releases'
uid: 01a2216a-44c9-73ae-b05e-f793a769813c
alias: f0019
state: done
priority: p2
group: library_and_distribution
complexity: medium
dependencies: [f0002, f0004]
acceptance: []
file_refs:
  - bench/
  - benchmarks/results/
  - .github/workflows/benchmark.yml
  - fixture-server/src/generated.rs
related: [f0016, b0012, b0013]
---

# F0019: Benchmark the CLI and the library across releases

**Status:** Done (2026-11-28, PR #13)
**Priority:** P2. The user asked for a performance record across releases
**Dependencies:** f0002 (the fixture server), f0004 (`webdiff site`)

## Problem

Nothing measures the performance of webdiff. A slower crawl or comparison
goes unnoticed until a user finds it on a large site.

## Proposal

The user chose these two options on 2026-11-28:

- **Scope: the CLI and the library.** hyperfine times `webdiff site` end to
  end on generated sites on loopback. criterion measures the normalization,
  the mapping, and the comparison of the library. The CLI numbers show what
  a user sees, and the library numbers find the cause of a change.
- **Record: a committed result file for each release.** Each release
  commits `benchmarks/results/vX.Y.Z.json`. A CI job on a release tag
  compares the result with the previous release. A change over the
  threshold is a warning, not a failure, because shared runners differ by
  10 to 20 percent. There is no external service.

## Acceptance criteria

- [x] One command runs all benchmarks and writes one result file.
- [x] A second command compares two result files, finds the previous
      release by itself, and warns about each worse metric.
- [x] The CLI benchmark checks the counts of one run before it times the
      runs, so it never times a wrong comparison.
- [x] A workflow runs both for each release tag, and the release steps say
      how to commit its result file.

## Result

Delivered in PR #13 on 2026-11-28.

- `bench/` (package `webdiff-bench`, `publish = false`) has these
  subcommands:
  - `run` generates sites of 100 and 1,000 articles with
    `webdiff_fixture_server::generated` and serves them on loopback. It
    checks one run of `webdiff site`, and then times 10 runs with hyperfine
    2.0.0. It runs the criterion benchmarks `inventory/key`,
    `inventory/map`, and `inventory/compare`, and writes one result file
    (schema version 1).
  - `compare` finds the result file of the previous release in
    `benchmarks/results/`, or takes `--baseline`. It prints a table of
    each metric, with a warning above `--threshold` (10 percent). In
    GitHub Actions, it adds warning annotations and a job summary. It notes
    a change of the machine or the toolchain.
  - `generate` writes the sites into a directory, for a look by hand.
  - `hyperfine-version` prints the required version, for the workflow.
- hyperfine 2.0 writes a new JSON format (`schema_version` 2, a `summary`
  for each metric). The parser reads that format and refuses the format of
  hyperfine 1. A test reads a real export of 2.0.0. The instruction count
  is optional, because a runner can block the CPU counters.
- criterion 0.8 writes its results into `CRITERION_HOME`. So `run` gives it
  a new directory, and old results in `target/criterion` cannot change the
  result.
- `.github/workflows/benchmark.yml` runs on `v*` tags and on demand, on
  `ubuntu-24.04`. It caches the hyperfine build and uploads the result
  file as an artifact. A workflow of this repository cannot open a pull
  request, so the Benchmark step of the release steps in AGENTS.md commits
  the file.
- The first local run (macOS, 28 CPUs): `site/100` 28 ms, `site/1000`
  195 ms ± 2 ms with 25 MB of peak memory, and `inventory/compare/10000`
  13 ms. A full run takes about one minute.
- The first run of the workflow on `main` passed in about 10 minutes, with
  the first build of hyperfine. It was run 46134795051, on demand, on
  `ubuntu-24.04` with 2 CPUs. `site/100` took 23 ms, and `site/1000` 152 ms ± 6 ms
  with 17 MiB of peak memory. `inventory/compare/10000` took 17 ms. The
  runner gives no access to the CPU counters, so the result file has no
  instruction count. `compare` reported the first baseline.
- The first runs found b0012 (a fast crawl lost pages) and b0013 (a new
  TCP connection for almost each request). PR #12 resolved both, before
  this feature.
- 22 unit tests: the result files and the previous release, the hyperfine
  and criterion formats, the quotes of the hyperfine command, the
  comparison and its tables, the dates, and the parse of the output of
  `webdiff site`.
- `/code-review` of the PR found 1 important problem and 10 nits. The PR
  corrects all of them. The important one: hyperfine writes `null` for
  the standard deviation of one run, so `--runs 1` failed after all the
  timed runs. `--runs` must now be 2 or more. Other corrections:
  - The hyperfine command quotes each part.
  - A rise from 0 is worse.
  - `compare` reads the results directory of the workspace, and fails when
    it does not exist.
  - It warns about result files of an other schema version, and about
    benchmarks that the current run does not have.
  - The first release gets a job summary too.
  - The workflow uploads the result file also after a failed comparison.
