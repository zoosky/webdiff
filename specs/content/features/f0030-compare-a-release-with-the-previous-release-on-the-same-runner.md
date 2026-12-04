---
title: 'F0030: Compare a release with the previous release on the same runner'
uid: 01a2339a-a432-7488-95f6-1b5d619849d0
alias: f0030
state: in_progress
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

**Status:** In Progress. In review.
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
- A step finds the previous release: the highest tag below the version of
  the run, or the highest tag for a run that is not a release.
- The next step checks out that tag in a `git worktree`, and runs the bench
  of that release there, with a target directory of its own. So the
  previous release runs with its own CLI, its own library benchmarks, and
  its own bench. The current run comes right after it.
- `compare` takes the same-runner result as `--baseline`. When the previous
  release cannot run (the step has `continue-on-error`), it uses the result
  file in `benchmarks/results/`, with a line that says so.
- The job uploads the same-runner result as an artifact, for the record.
  The release commits only its own result file, as before.
- `Environment` has the field `cpu`: the first `model name` of
  `/proc/cpuinfo`, or `machdep.cpu.brand_string` on macOS. `compare` notes a
  different CPU when both files know theirs.

## Acceptance criteria

- [ ] The Benchmark run of a release times the previous release on the same
      runner, and compares the two results of that run.
- [ ] A result file has the CPU model, and `compare` notes a different CPU.
