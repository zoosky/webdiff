---
title: 'F0028: Measure the speed of the static musl binary'
uid: 01a22e66-c8fa-7282-80bc-47f41dfb9d23
alias: f0028
state: in_progress
priority: p4
group: library_and_distribution
complexity: low
dependencies: [f0025, f0019]
acceptance: []
file_refs:
  - cli/Cargo.toml
  - cli/src/main.rs
  - bench/
  - .github/workflows/benchmark.yml
related: [f0025, f0019]
---

# F0028: Measure the speed of the static musl binary

**Status:** In Progress. Step 1 is in review (PR #81).
**Priority:** P4
**Dependencies:** f0025, f0019

## Problem

f0025 added static Linux binaries (musl) to the release. They use the
allocator of musl, because webdiff sets no global allocator. That allocator
is slow when many threads allocate at the same time, and a crawl with a
multi-thread tokio runtime that parses HTML does that. The review of PR #71
found this.

The shell installer takes the static binary on each host with a glibc
older than 2.35, for example RHEL 9 and Amazon Linux 2023. So these users
can get a slower `webdiff site` than the users of the glibc binary. The
benchmarks (f0019) measure only the glibc and macOS binaries.

## Proposal

- Measure `webdiff site` of the generated sites of 1,000 articles with the
  glibc binary and with the musl binary, on the same Linux runner, with
  `webdiff-bench`.
- When the musl binary is clearly slower, set a global allocator only for
  `cfg(target_env = "musl")`, for example mimalloc, and measure again.
- Decide with the user if the benchmark workflow measures the musl binary
  at each release.

## Steps

1. A way to time the musl binary on the same runner as the glibc binary:
   `webdiff-bench run --target TRIPLE`, and the input `musl` of the
   Benchmark workflow. Then a run on demand, and its numbers in this spec.
2. When the musl binary is more than 10 percent slower: a global allocator
   for `cfg(target_env = "musl")` only, and a second measurement.
3. The decision of the user: does each release time the musl binary?

## Step 1: the measurement

PR #81.

- `webdiff-bench run --target TRIPLE` builds the CLI with `cargo build
  --target TRIPLE`, and times `TARGET/TRIPLE/release/webdiff`. The default
  stays the host.
- The Benchmark workflow has the input `musl` for a run on demand (default
  false). With it, the job also installs `musl-tools` and the target
  `x86_64-unknown-linux-musl`, as dist does for the release, and times the
  musl binary with `--skip-library`. `compare` then compares the musl
  result with the glibc result of the same run, as its `--baseline`, and
  the job uploads both result files. The run of a release tag does not
  time it, until step 3 decides.

## Acceptance criteria

- [ ] A measurement of the glibc binary and of the musl binary, on the same
      runner, is in this spec.
- [ ] When the musl binary is more than 10 percent slower, a change makes
      the difference smaller, and a second measurement shows it.
