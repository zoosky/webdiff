---
title: 'B0002: The cache feature does not compile'
alias: b0002
state: resolved
priority: p3
fixed_in: 'PR #6'
affects: webdiff crate with `--features cache` or `--all-features`
file_refs:
  - webdiff/src/lib.rs
  - webdiff/src/utils/mod.rs
  - webdiff/Cargo.toml
related: [f0001, f0003]
uid: 01a21f0e-67d2-738d-82a5-ce5e9137750e
---

# B0002: The cache feature does not compile

**Status:** Resolved (2026-11-27)
**Priority:** P3. Nobody uses the feature, but the `--all-features` lane of
the quality gate fails
**Affects:** the `webdiff` crate with the `cache` feature on
**Date:** 2026-11-27
**Found by:** a run of the quality gate on `main` at 0c8c620

## Problem

`webdiff/src/lib.rs:18-19` defines the `Client` alias only when the `cache`
feature is off:

```rust
#[cfg(not(feature = "cache"))]
pub type Client = reqwest::Client;
```

`webdiff/src/utils/mod.rs:1` imports `crate::Client` with no condition. With
the `cache` feature on, the import has no target.

The `cache` feature has no dependencies and no implementation
(`webdiff/Cargo.toml`). It only removes the two aliases.

## Reproduction

```bash
cargo check -p webdiff --features cache
```

Result: `error[E0432]: unresolved import crate::Client`. The `--all-features`
clippy lane fails with the same error.

## Fix

Remove the `cache` feature, as f0003 proposes for every feature that does
nothing. Then remove the `#[cfg(not(feature = "cache"))]` conditions on
`Client` and `ClientBuilder`.

## Resolution

Resolved in PR #6 on 2026-11-27.

- `webdiff/Cargo.toml` no longer declares the `cache` feature.
- `webdiff/src/lib.rs` defines `Client` and `ClientBuilder` with no
  condition.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  passes with Rust 1.100.0.
