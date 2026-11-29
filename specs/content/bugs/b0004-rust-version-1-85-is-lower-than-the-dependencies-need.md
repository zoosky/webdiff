---
title: 'B0004: rust-version 1.85 is lower than the dependencies need'
alias: b0004
state: resolved
priority: p2
fixed_in: 'PR #6'
affects: All crates
file_refs:
  - webdiff/Cargo.toml
  - cli/Cargo.toml
  - examples/Cargo.toml
  - Cargo.toml
  - Cargo.lock
related: [f0001]
uid: 01a21f0e-67d3-7267-b714-fcb09f508273
---

# B0004: rust-version 1.85 is lower than the dependencies need

**Status:** Resolved (2026-11-27)
**Priority:** P2. The manifests promise a minimum Rust version that the
locked dependencies do not support
**Affects:** all three crates
**Date:** 2026-11-27
**Found by:** a check of the `rust-version` values in `cargo metadata` for
`Cargo.lock` on `main` at 0c8c620

## Problem

The three manifests declare `rust-version = "1.85"`. The locked dependency
tree has crates that need a newer compiler:

| Crate | Locked version | `rust-version` |
|-------|----------------|----------------|
| `sysinfo` | 0.38.4 | 1.88 |
| `time` | 0.3.55 | 1.88.0 |
| `cookie_store` | 0.22.1 | 1.88.0 |

The workspace sets `resolver = "2"` (`Cargo.toml`). Resolver 2 does not
consider `rust-version` when it selects dependency versions. Resolver 3,
the default for edition 2024, prefers versions that fit `rust-version`.

The build was not tried with Rust 1.85 to 1.87, because those toolchains
are not installed on the machine that found the defect. Cargo refuses to
build a package whose `rust-version` is above the active compiler, so the
build is expected to fail.

## Fix

- Raise `rust-version` to 1.88 in the three manifests. Confirm with
  `cargo +1.88 check --workspace --all-targets`.
- Set `resolver = "3"` in the workspace, so future updates stay inside the
  declared version.
- Add the MSRV job of f0001, so CI finds the next drift.

## Resolution

Resolved in PR #6 on 2026-11-27.

- The three manifests declare `rust-version = "1.88"`.
- The workspace sets `resolver = "3"`. `Cargo.lock` did not change.
- `cargo +1.88.0 check --workspace --all-targets` passes. With 1.87.0,
  cargo refuses the build: `cli@0.1.0 requires rustc 1.88`.
- AGENTS.md adds this check as step 6 of the quality gate. f0001 adds it to
  CI as the `msrv` job.
