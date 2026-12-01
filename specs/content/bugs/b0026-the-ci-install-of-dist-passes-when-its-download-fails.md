---
title: 'B0026: The CI install of dist passes when its download fails'
uid: 01a23054-5ae7-74a8-9d8c-f258f5aad4da
alias: b0026
state: resolved
priority: p4
affects: the step "Install the pinned dist" of the CI workflow
fixed_in: 'this pull request'
file_refs:
  - .github/workflows/ci.yml
related: [f0016, f0026]
---

# B0026: The CI install of dist passes when its download fails

**Status:** Resolved (2026-12-01)
**Priority:** P4. Only the message of a failed CI job is unclear. A rerun
of the job passes.
**Affects:** the step "Install the pinned dist (cargo-dist-version of
Cargo.toml)" of `.github/workflows/ci.yml`, in the `release` job
**Date:** 2026-12-01
**Found by:** the CI run of PR #79

## Problem

The step pipes the download of the dist installer into `sh`:

```bash
curl --proto '=https' --tlsv1.2 -LsSf "https://github.com/axodotdev/cargo-dist/releases/download/v$version/cargo-dist-installer.sh" | sh
```

The default shell of a GitHub Actions step is `bash -e {0}`, with no
`pipefail`. When the download fails, `curl` exits with an error, but `sh`
gets an empty script and exits with status 0. The status of the pipe is
the status of `sh`, so the step passes. The next step then fails with
"dist is not installed", which does not say that the download failed.

## Reproduction

The CI run 46589747013 of PR #79, 2026-12-01:

```text
Install the pinned dist (cargo-dist-version of Cargo.toml)
  curl: (22) The requested URL returned error: 618
  -> the step passes
Run the job
  dist is not installed. Install the pinned version 0.33.0: ...
```

A rerun of the failed job passed, so the download error was temporary.

## Fix

- Download the installer into a file in `$RUNNER_TEMP`, then run it. With
  `--fail` (the `f` of `-LsSf`), `curl` stops the step with the HTTP error.
- Check the install with `dist --version`.

No other step of the CI workflow pipes a download into a shell. The
Release workflow comes from dist (`.github/scripts/dist-regen.sh`), so it
is not edited by hand.

## Resolution

The step downloads the installer into `$RUNNER_TEMP/cargo-dist-installer.sh`
and runs it, then runs `dist --version`. A failed download now stops the
step with the error of `curl`. The `release` job of the PR checks that the
install still works.
