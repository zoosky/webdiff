---
title: 'B0022: The library warns about an unused serde with only the seo feature'
uid: 01a2296c-6ed7-7193-a7cb-f603dab2f46d
alias: b0022
state: resolved
priority: p3
affects: webdiff (the feature seo alone), the quality gate output
fixed_in: 'PR #46'
file_refs:
  - webdiff/Cargo.toml
  - .github/scripts/ci.sh
related: [f0009, f0010, f0015, b0018]
---

# B0022: The library warns about an unused serde with only the seo feature

**Status:** Resolved (2026-11-29, PR #46)
**Priority:** P3. The warning is noise, and a real warning can hide in it
**Affects:** a build of the `webdiff` library with only the feature `seo`,
for example `cargo build -p webdiff --no-default-features --features seo`
**Date:** 2026-11-29
**Found by:** the work on f0010, which built the library with each feature
alone

## Problem

A build of the library with only the feature `seo` gives this warning:

```text
warning: unused dependency `serde`
  --> webdiff/Cargo.toml:40:1
   |
40 | serde = { version = "1", optional = true, features = ["derive"] }
   = note: `cargo::unused_dependencies` is set to `warn` by default
```

The feature `seo` turned on `serde`, but no code of `seo` uses it. The SEO
metadata reads JSON-LD with `serde_json` only. `serde` serializes these
data, and each of them needs the feature `crawl`, which turns on `serde`
too:

- the JSON reports of `webdiff::site` and `webdiff::redirects`,
- the data of the HTML page of `site::Report::content_html` (the feature
  `html`, which turns on `crawl`).

The quality gate did not see the warning. Its clippy runs use
`--all-targets`, and cargo runs the lint `unused_dependencies` only for the
default targets.

## Reproduction

```bash
cargo build -p webdiff --no-default-features --features seo
```

## Fix

- The feature `seo` no longer turns on `serde`: `seo = ["dep:lol_html",
  "dep:serde_json", "dep:quick-xml"]`. Each feature alone, and no feature,
  builds with no warning.
- `webdiff/Cargo.toml` denies the lint: `[lints.cargo] unused_dependencies =
  "deny"`. So the next unused optional dependency is an error, not a
  warning.
- The `clippy` job of `.github/scripts/ci.sh` also runs `cargo check` of the
  library with no feature and with each feature alone, with no target flag.
  So the lint runs. With `dep:serde` back in `seo`, the job fails with
  `error: unused dependency serde`.
