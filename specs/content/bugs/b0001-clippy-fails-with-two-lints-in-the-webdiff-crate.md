---
title: 'B0001: Clippy fails with two lints in the webdiff crate'
alias: b0001
state: resolved
priority: p2
fixed_in: 'PR #6'
affects: webdiff crate, every clippy lane of the quality gate
file_refs:
  - webdiff/src/lib.rs
  - webdiff/src/utils/mod.rs
related: [f0001, b0008]
uid: 01a21f0e-67d2-738d-82a5-ce5dacf382d2
---

# B0001: Clippy fails with two lints in the webdiff crate

**Status:** Resolved (2026-11-27)
**Priority:** P2. The quality gate in AGENTS.md cannot pass, so CI (f0001)
cannot start green
**Affects:** the `webdiff` crate, with the default features and with all
features
**Date:** 2026-11-27
**Found by:** a run of the quality gate on `main` at 0c8c620, with clippy
from Rust 1.97.1. Rust 1.100.0, the pinned development toolchain, gives the
same two errors

## Problem

`cargo clippy --workspace --all-targets -- -D warnings` stops with two
errors:

1. `clippy::empty_line_after_doc_comments` at `webdiff/src/lib.rs:6`. The
   doc comment `/// A page scraped.` has an empty line after it, so it
   documents no item.
2. `clippy::single_match` at `webdiff/src/utils/mod.rs:85`. A `match` has
   one arm and a `_ => ()` arm.

A related defect that clippy does not find: the doc comment at
`webdiff/src/lib.rs:10` says "A website to crawl.", but the item under it is
`pub use case_insensitive_string::CaseInsensitiveString`.

## Reproduction

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Result: `error: empty line after doc comment` and `error: you seem to be
trying to use match for destructuring a single pattern`, then `could not
compile webdiff`.

## Fix

- Remove the orphan doc comment at `lib.rs:6`. Correct the comment at
  `lib.rs:10`.
- Replace the `match` at `utils/mod.rs:85` with `if let Ok(text) = item`.
  That code also drops stream errors. b0008 changes the same lines, so fix
  both in one PR, or fix b0001 first.

## Resolution

Resolved in PR #6 on 2026-11-27.

- `webdiff/src/lib.rs`: the orphan doc comment is gone, and the doc comment
  of the `CaseInsensitiveString` re-export describes that item.
- `webdiff/src/utils/mod.rs`: `if let Ok(text) = item` replaces the `match`.
  A comment marks the dropped stream error for b0008.
- `cargo clippy --workspace --all-targets -- -D warnings` passes with Rust
  1.100.0.
