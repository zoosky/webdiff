---
title: 'F0030: Compare a release with the previous release on the same runner'
uid: 01a2339a-a432-7488-95f6-1b5d619849d0
alias: f0030
state: proposed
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

**Status:** Proposed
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

## Acceptance criteria

- [ ] The Benchmark run of a release times the previous release on the same
      runner, and compares the two results of that run.
- [ ] A result file has the CPU model, and `compare` notes a different CPU.
