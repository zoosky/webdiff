---
title: 'F0030: Compare a release with the previous release on the same runner'
uid: 01a2339a-a432-7488-95f6-1b5d619849d0
alias: f0030
state: done
priority: p3
group: library_and_distribution
complexity: medium
dependencies: [f0019]
acceptance: []
file_refs:
  - bench/src/main.rs
  - bench/src/compare.rs
  - bench/src/results.rs
  - .github/workflows/benchmark.yml
related: [f0019, f0028]
---

# F0030: Compare a release with the previous release on the same runner

**Status:** Done (PR #87).
**Priority:** P3
**Dependencies:** f0019

## Problem

The Benchmark workflow (f0019) compares the result of a release with the
result file of the previous release in `benchmarks/results/`. That file
comes from an other run, so from an other machine of the same runner image.
The machines differ much more than the 10 to 20 percent that
`bench/README.md` says.

The release 0.4.0 showed it on 2026-12-01. The module `inventory` and its
benchmarks did not change between v0.3.0 and v0.4.0, and the toolchain and
the number of CPUs were the same. Its four timings still moved by 7 to 92
percent across the two attempts:

| Run | site/1000 | inventory/key/1000 | inventory/map/1000 |
|-----|-----------|--------------------|--------------------|
| v0.3.0 tag | 223.9 ms | 50.8 µs | 208.3 µs |
| v0.4.0 tag, attempt 1 | 271.9 ms | 97.7 µs | 223.1 µs |
| v0.4.0 tag, attempt 2 | 346.0 ms | 69.5 µs | 331.9 µs |

So a warning of the comparison does not show a regression, and a real
regression of 20 percent can hide in the noise. The result file of v0.4.0
is the file of attempt 2.

## Proposal

- Time the previous release in the same job, on the same runner: build the
  CLI and run the library benchmarks of the previous release tag (for
  example in a `git worktree`), then the current ones, and compare the two
  results of the run. The result file of the previous release stays for
  the record.
- Record the CPU model in the environment of a result file (for example
  from `/proc/cpuinfo`), so the note of `compare` names a different CPU.
- Correct the range of the runner noise in `bench/README.md`.

## Decisions

The user decided on 2026-12-01 to build f0030 as proposed, with about 10
more minutes for the Benchmark run of a release.

## Implementation

- The checkout of the Benchmark workflow fetches the whole history, so the
  tags are there.
- A step finds the previous release: the highest final tag below the base
  version of the run (v0.5.0 for v0.5.0-rc.1), with `sort -V`. A run that
  is not a release uses the highest final tag. A pre-release tag is never
  the previous release.
- The job checks out that tag in a `git worktree`, with a target directory
  of its own. It builds the bench, the CLI, and the library benchmarks of
  that release, then those of the current release. So no timing comes
  right after a cold build.
- The bench of a release accepts only its own hyperfine version. When it
  differs, the job installs that version for the steps of the previous
  release.
- The previous release runs before and after the current run, with the
  bench of that release. `compare` compares the current result with both.
  A real change shows in both tables. A drift of the runner, or a bias of
  the order, shows with opposite signs.
- A same-runner result that cannot be compared, for example with an other
  schema version, gives a warning. With no same-runner result, the
  comparison uses the result file in `benchmarks/results/`, with a warning.
  The steps of the previous release have `continue-on-error` and a timeout.
- The job uploads the same-runner results as an artifact, for the record.
  The release commits only its own result file, as before.
- `Environment` has the field `cpu`: the first `model name` of
  `/proc/cpuinfo`, or `machdep.cpu.brand_string` on macOS. `compare` notes a
  different CPU when both files know theirs.

## The test runs

The Benchmark runs of the branch on 2026-12-04 are not releases, so they
took v0.4.0 as the previous release. The second run (47308753900) has the
final layout: both builds first, then v0.4.0, the branch, and v0.4.0 again,
on the same runner:

| Benchmark | v0.4.0 before | branch | v0.4.0 after |
|-----------|---------------|--------|--------------|
| site/100 wall time | 49.1 ms | 50.1 ms | 52.4 ms |
| site/1000 wall time | 264.7 ms | 265.6 ms | 267.8 ms |
| inventory/compare/1000 | 2.33 ms | 2.41 ms | 2.33 ms |
| inventory/compare/10000 | 25.72 ms | 27.79 ms | 25.71 ms |
| inventory/key/1000 | 99.4 µs | 98.6 µs | 96.7 µs |
| inventory/map/1000 | 219.9 µs | 216.4 µs | 226.2 µs |

- The two runs of v0.4.0 enclose the branch, so the order gives no bias.
- Neither comparison gives a warning. The largest gap is
  `inventory/compare/10000`, 8 percent in both tables, with the same code:
  that is the noise that stays on one runner.
- Between the runs of two releases, the same code moved by 7 to 92
  percent.

The first run (47305276230) had v0.4.0 only before the branch, right after
its cold build. It showed −9 percent for site/100, which the second layout
does not show.

## Acceptance criteria

- [x] The Benchmark run of a release times the previous release on the same
      runner, and compares the two results of that run (the test run
      47308753900 runs the same steps).
- [x] A result file has the CPU model, and `compare` notes a different CPU
      (`bench/src/main.rs`, `bench/src/compare.rs`, with unit tests).
