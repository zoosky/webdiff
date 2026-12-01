---
title: 'F0028: Measure the speed of the static musl binary'
uid: 01a22e66-c8fa-7282-80bc-47f41dfb9d23
alias: f0028
state: done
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

**Status:** Done. Step 1 is PR #81, and steps 2 and 3 are PR #82.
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

- `webdiff-bench run --profile NAME --target TRIPLE` builds the CLI with
  that profile and target (`bench/src/build.rs`). The path of the binary
  comes from the JSON messages of `cargo build`, so it is right also with
  `CARGO_BUILD_TARGET` and with the file extension of the target.
- `--target` needs `--skip-library`, because the library benchmarks run on
  the host. A build that is not the default adds its profile and its
  target to the name of the default result file, and the environment of
  the result file records them. `compare` names a different build in its
  note.
- `compare --cli-only` compares only the CLI benchmarks, so the library
  benchmarks of the baseline give no warning.
- The Benchmark workflow has the input `musl` for a run on demand (default
  false). With it, the job installs `musl-tools` and the target
  `x86_64-unknown-linux-musl`, as dist does. It builds the glibc binary and
  the musl binary with the profile `dist`, the profile of the released
  binaries. Then it times them one after the other, compares them with
  `--cli-only`, and uploads both result files. Their names
  (`glibc-VERSION`, `musl-VERSION`) are not semver, so `compare` never
  takes them for a release. The run of a release tag does not time them,
  until step 3 decides.

### The measurement of step 1

The Benchmark workflow on `main` (9e948a3), run 46594903126 on 2026-12-01,
with the input `musl`. Both binaries have the profile `dist`, and the
runner is GitHub Actions ubuntu24 with 4 CPUs and rustc 1.100.1. Each value
is the mean of 10 runs of `webdiff site` on the generated sites:

| Benchmark | glibc | musl | Change |
|-----------|-------|------|--------|
| site/100 wall time | 42.1 ms (± 4.2 ms) | 136.0 ms (± 2.5 ms) | +223 % |
| site/1000 wall time | 226.3 ms (± 2.2 ms) | 1.003 s (± 34.7 ms) | +343 % |
| site/100 peak memory | 24.4 MB | 18.5 MB | −24 % |
| site/1000 peak memory | 39.3 MB | 32.4 MB | −18 % |

The musl binary is 3.2 to 4.4 times slower, far over the 10 percent of
step 2. The spread of the runs is small, so the difference is real. A
slower binary that uses less memory fits an allocator that serializes the
threads.

## Step 2: mimalloc for musl

PR #82.

- `cli/Cargo.toml` has `mimalloc` 0.1 for `cfg(target_env = "musl")` only,
  and `cli/src/main.rs` sets it as the `#[global_allocator]` there. The
  glibc and macOS builds keep the allocator of the system.
- Its C code needs the C compiler of musl. dist installs `musl-tools` for
  the musl builds, and so does the Benchmark workflow.
- mimalloc asks for the define `MI_LIBC_MUSL` with musl, and
  `libmimalloc-sys` does not set it. `.cargo/config.toml` sets it with the
  flags variable of the `cc` crate for each musl target, so the release
  build of dist has it too.
- The checks on the pull request:
  - A dist dry run of the release (`pr-run-mode = "upload"`) built each
    target of the release, also both musl targets. The PR set `"skip"`
    again before the merge, and `release.yml` equals the one of `main`.
  - A temporary workflow built the musl binary on its native runner,
    x86_64 and ARM. It found the define in the build log, checked that the
    binary is static, and ran `webdiff site` on generated sites of 1,000
    articles. The PR removed it before the merge.
  - Benchmark runs of the branch with `musl=true` measured again.

### The measurement of step 2

The Benchmark runs 46597214575 (mimalloc v3) and 46599085140 (mimalloc v2,
on the branch `exp/f0028-mimalloc-v2`) on 2026-12-01. Each run compares the
musl binary with the glibc binary of the same run. Both have the profile
`dist`:

| Benchmark | glibc | musl, v3 | musl, v2 |
|-----------|-------|----------|----------|
| site/100 wall time | 39.5 ms | 40.7 ms (+3 %) | 38.1 ms (−8 %) |
| site/1000 wall time | 224.2 ms | 171.0 ms (−24 %) | 163.9 ms (−26 %) |
| site/100 peak memory | 24.1 MB | 71.9 MB (+198 %) | 68.4 MB (+182 %) |
| site/1000 peak memory | 38.9 MB | 106.8 MB (+175 %) | 88.1 MB (+124 %) |

The glibc column is of the v3 run. The glibc binary of the v2 run had
41.7 ms, 220.6 ms, 24.3 MB, and 39.3 MB. mimalloc removes the slowdown: the
musl binary is as fast as the glibc binary, or faster. It needs about two
to three times the memory of the glibc binary.

## Decisions

The user decided on 2026-12-01:

- **The allocator.** The musl binaries use mimalloc v3, the default of the
  `mimalloc` crate. It is as fast as v2. Its peak memory is higher, and the
  user accepts that.
- **A release.** The fix goes out in a release when it is merged, so the
  users of the static binary get it.
- **Step 3: the benchmark of a release.** A release does not time the musl
  binary. A run on demand is enough: `gh workflow run benchmark.yml -f
  musl=true`.

## Acceptance criteria

- [x] A measurement of the glibc binary and of the musl binary, on the same
      runner, is in this spec (step 1).
- [x] When the musl binary is more than 10 percent slower, a change makes
      the difference smaller, and a second measurement shows it (step 2).
