---
title: 'F0001: Run the quality gate in CI'
alias: f0001
state: done
priority: p2
group: foundation
complexity: medium
dependencies: [b0001, b0002, b0004]
acceptance: []
file_refs:
  - .github/workflows/ci.yml
  - .github/scripts/ci.sh
  - rust-toolchain.toml
  - specs/.accent-version
  - AGENTS.md
related: [f0002]
uid: 01a21f0e-67b8-76e2-b7b1-833fb4e977ad
---

# F0001: Run the quality gate in CI

**Status:** Done (2026-11-27, PR #7)
**Priority:** P2
**Dependencies:** b0001, b0002, and b0004. The jobs cannot pass until these
bugs are resolved

## Problem

The repository has no CI. The only check on a pull request is GitGuardian.
AGENTS.md defines a local quality gate: fmt, clippy for the default features
and for all features, tests, and docs. Nothing runs it, so a change that
breaks the gate can merge. On `main` the gate fails today (b0001, b0002).
Nothing checks the specs site either, so a spec with a bad field or a
broken link can merge.

CI alone is not sufficient. A round trip through GitHub takes minutes. A
developer or an agent who waits for CI to find a lint loses that time on
each push. A local script helps only when it runs the same checks as CI. A
local script that differs from CI gives false confidence: it passes on the
machine and fails on GitHub.

## Proposal

### One script defines every job

`.github/scripts/ci.sh` is the only place that defines the commands of the
quality gate. The workflow and the local run both call it, so they cannot
drift apart.

| Job | Command |
|-----|---------|
| `fmt` | `cargo fmt --all --check` |
| `clippy` | `cargo clippy --workspace --all-targets -- -D warnings` |
| `clippy-all-features` | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| `test` | `cargo nextest run --workspace`, then `cargo test --workspace --doc` for the doctests. The nextest version is pinned in `.config/nextest.toml` |
| `doc` | `cargo doc --workspace --no-deps`, with `RUSTDOCFLAGS=-D warnings` |
| `msrv` | `cargo check --workspace --all-targets` on the toolchain that `rust-version` names |
| `specs` | `accent validate --config specs/config.yaml`, then `accent build --config specs/config.yaml --clean` into a temporary directory |

- `ci.sh <job>` runs one job. `ci.sh` with no argument runs all jobs.
- `ci.sh --list` prints the job names, one on each line.
- The script reads each pinned version from one file, so CI and the local
  run use the same versions:
  - The development toolchain: `rust-toolchain.toml` (Rust 1.100.0). rustup
    selects it for each cargo command, so the script needs no toolchain
    argument. To move CI and the local run to a new Rust version, change
    only this file.
  - The MSRV: `rust-version` in the manifests. The script stops when the
    three manifests do not agree.
  - The Accent CMS version: `specs/.accent-version`, for example `v0.29.0`.
- At the end, the script prints a summary: each job, its result (`pass`,
  `fail`, or `skipped`), and its duration. The exit status is 0 only when no
  job failed.

### The workflow runs the script

Add `.github/workflows/ci.yml`. It runs on each pull request and on each push
to `main`, on GitHub-hosted `ubuntu-latest`.

- A matrix has one entry for each job of `ci.sh --list`, with
  `fail-fast: false`. Each entry runs `bash .github/scripts/ci.sh <job>`.
- The workflow only prepares the runner. It contains no gate command of its
  own:
  - The toolchain that `rust-toolchain.toml` pins, with `rustfmt` and
    `clippy`. The `msrv` entry also installs the toolchain that
    `rust-version` names.
  - `Swatinem/rust-cache`, with one cache key for each job.
  - For the `specs` entry: install `accentup` with
    `cargo install accent --locked --version <ACCENTUP_VERSION>`, then run
    `accentup install` with `ACCENT_VERSION` from `specs/.accent-version`.
    `accentup` downloads the published release from `AccentCMS/accent` and
    verifies its signed checksums. `ACCENTUP_VERSION` is a workflow
    variable (0.1.4 today), because only the runner needs `accentup`. Cache
    the `accentup` binary by its version. The Accent CMS docs site installs
    its release in CI the same way (`docs-validate.yml`).
- A drift check: each run of `ci.sh` compares `ci.sh --list` with the
  matrix in `ci.yml`. A job that is in one list but not in the other is an
  error, locally and in CI.

### The local run is fast

- `ci.sh --parallel` runs the jobs concurrently. Jobs that compile with
  different settings use separate `CARGO_TARGET_DIR` directories:
  `target/` for the default features, `target-all-features/`, and
  `target-msrv/`. So they do not invalidate the cache of each other. The
  cost is more disk space for the extra target directories.
- The script installs nothing. When a tool is missing or has a different
  version than the pin (the MSRV toolchain, `accent`), the job fails and
  prints the command that installs the correct version.
- `--skip <job>` skips a job on purpose. The summary shows each skipped job,
  so a local run that skipped a job never looks like a full pass.
- AGENTS.md tells developers and agents to run `ci.sh --parallel` before
  each push.

## Out of scope

- Path filters that skip jobs for a change, for example the cargo jobs for
  a change to `specs/` only. Add them in a follow-up when the job durations
  justify it. The filter must then live in `ci.sh` too, so CI and the local
  run skip the same jobs.
- A self-hosted runner.

## Acceptance criteria

- [x] A pull request shows one check for each job of `ci.sh --list`.
- [x] Each job except `msrv` uses the toolchain of `rust-toolchain.toml`,
      in CI and locally.
- [x] `ci.yml` contains no gate command. Each matrix entry runs
      `ci.sh <job>`.
- [x] Each job fails on a deliberate violation: an unformatted file, a clippy
      warning, a failing test, a broken doc link, a missing spec field, and a
      broken link in a spec.
- [x] A job added to `ci.sh` but not to the matrix, or the opposite, makes
      `ci.sh` fail, locally and in CI.
- [x] The `specs` job installs the Accent CMS version from
      `specs/.accent-version`, and a local run with a different `accent`
      version fails with the install command.
- [x] `ci.sh --parallel` gives the same pass or fail result for each job as
      the workflow on the same commit.
- [x] The summary shows the result and the duration of each job, and each
      skipped job.
- [x] The jobs pass on `main` after b0001, b0002, and b0004 are resolved.
- [x] AGENTS.md names the workflow and the script, and tells developers and
      agents to run `ci.sh --parallel` before each push.

## Result

Delivered in PR #7 on 2026-11-27, at commit f8af6cc.

- CI run 46078663109 of the PR: 7 of 7 jobs pass. Each job reports its
  toolchain: `rustc 1.100.0` for each Rust job, `rustc 1.88.0` for `msrv`,
  and `accent 0.29.0` for `specs`.
- Durations on a cold cache in CI: `fmt` 13 s, `specs` 2 min, the cargo jobs
  2 min 19 s to 4 min 4 s (`test`). A local `ci.sh --parallel` on a warm
  cache takes about 15 s.
- `ci.sh --parallel` on the same commit: 7 of 7 jobs pass, with bash 3.2
  (the macOS default) and with bash 5.3.
- Deliberate violations, each restored after the test:

  | Violation | Result |
  |-----------|--------|
  | Unformatted file | `fmt` fails |
  | Clippy warning | `clippy` and `clippy-all-features` fail |
  | Clippy warning inside `#[cfg(feature = "headers")]` | only `clippy-all-features` fails |
  | Failing test | `test` fails |
  | Broken intra-doc link | `doc` fails |
  | Spec with no `uid` | `specs` fails |
  | Broken link in a spec | `specs` fails |
  | A job only in `ci.sh`, or only in the matrix | `ci.sh` fails before any job and names the job |
  | `specs/.accent-version` set to v0.28.0 | `specs` fails and prints the install command |
  | `rust-version` 1.80, which is not installed | `msrv` fails and prints the install command |
  | A different `rust-version` in one manifest | `msrv` fails and lists each manifest |
  | `RUSTUP_TOOLCHAIN=1.99.1` | `fmt` fails: rustc is not the pinned toolchain |
  | `--skip specs` | exit status 0, and the summary shows the skip |

- The jobs passed on the merge ref of the PR, which is `main` with the
  change. The first push to `main`, the merge of PR #7 (09c4072), then
  passed all 7 jobs on `main` itself in run 46079244805.
- 2026-11-28: the `test` job runs cargo-nextest, with the version pinned in
  `.config/nextest.toml` (0.9.152), and then `cargo test --doc` for the
  doctests. The workflow caches the nextest build, as it caches `accentup`.
