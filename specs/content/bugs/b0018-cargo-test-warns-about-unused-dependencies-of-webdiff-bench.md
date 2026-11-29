---
title: 'B0018: cargo test warns about unused dependencies of webdiff-bench'
uid: 01a221e8-9a7f-7300-ac57-b614d4297d5f
alias: b0018
state: resolved
priority: p3
affects: webdiff-bench, the quality gate output
fixed_in: 'PR #43'
file_refs:
  - bench/Cargo.toml
related: [f0019]
---

# B0018: cargo test warns about unused dependencies of webdiff-bench

**Status:** Resolved (2026-11-29, PR #43)
**Priority:** P3. The warnings are noise, and a real warning can hide in
them
**Affects:** each `cargo test --workspace` and `cargo nextest run
--workspace`, also the `test` job of the quality gate
**Date:** 2026-11-28
**Found by:** the project review of 2026-11-28
(`specs/content/input/2026-11-28-project-review.md`), checked on `main` at
90a43ec

## Problem

`criterion` and `webdiff` are dev-dependencies of `webdiff-bench`
(`bench/Cargo.toml:26` and `:28`), and only the bench target
`benches/inventory.rs` uses them. `cargo test` does not build bench
targets, so cargo 1.100 reports them:

```text
warning: unused dependency `criterion`
  --> bench/Cargo.toml:26:1
warning: unused dependency `webdiff`
  --> bench/Cargo.toml:28:1
```

The lint `cargo::unused_dependencies` is on by default. The dependencies are
not unused: `cargo bench` and `clippy --all-targets` need them.

## Reproduction

```bash
cargo test --workspace --no-run 2>&1 | grep "unused dependency"
```

## Fix

- Find the options of cargo 1.100 for this lint. For example, try
  `[lints.cargo] unused_dependencies = "allow"` in `bench/Cargo.toml`. Or
  find a way to mark a dependency for a bench target only. Keep the lint on
  for the other crates.
- Or move the criterion benchmarks into their own package, so their
  dependencies are normal dependencies.
- Make sure that `ci.sh test` gives no warning after the fix.

## Resolution

The lint reference of Cargo
(<https://doc.rust-lang.org/cargo/reference/lints.html>) documents
`unused_dependencies`: a warn-by-default lint of the group `style`. It
says that a package sets the level in its own `[lints.cargo]` table, with
no `[workspace.lints]`. It has no key for one dependency.

So `bench/Cargo.toml` has this table, with a comment that gives the reason:

```toml
[lints.cargo]
unused_dependencies = "allow"
```

The lint is off only for `webdiff-bench`, which has `publish = false`.
Each other package keeps it. `cargo test --workspace --no-run` and
`ci.sh test` give no warning now. Without the table, the two warnings come
back.

A separate package for the criterion benchmarks does not help: its only
target would be a bench target, which `cargo test` does not build either.
