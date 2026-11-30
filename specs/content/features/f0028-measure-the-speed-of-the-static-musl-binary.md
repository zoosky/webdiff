---
title: 'F0028: Measure the speed of the static musl binary'
uid: 01a22e66-c8fa-7282-80bc-47f41dfb9d23
alias: f0028
state: proposed
priority: p4
group: library_and_distribution
complexity: low
dependencies: [f0025, f0019]
acceptance: []
file_refs:
  - cli/Cargo.toml
  - cli/src/main.rs
  - bench/
related: [f0025, f0019]
---

# F0028: Measure the speed of the static musl binary

**Status:** Proposed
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

## Acceptance criteria

- [ ] A measurement of the glibc binary and of the musl binary, on the same
      runner, is in this spec.
- [ ] When the musl binary is more than 10 percent slower, a change makes
      the difference smaller, and a second measurement shows it.
