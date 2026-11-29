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

`bench/Cargo.toml` gives the bench target `test = true`, with a comment
that gives the reason:

```toml
[[bench]]
name = "inventory"
harness = false
test = true
```

So `cargo test` and nextest build the benchmarks too, and run each one one
time, in the test mode of criterion. The test mode writes no result into
`target/criterion/`. The four benchmarks take about 0.6 s in nextest. The
bench target uses `criterion` and `webdiff`, so the lint has no reason to
warn. `cargo test --workspace --no-run` and `ci.sh test` give no warning
now, and the lint stays on for each dependency of each package.

The first fix of PR #43 was `[lints.cargo] unused_dependencies = "allow"`
in `bench/Cargo.toml`. The lint reference of Cargo
(<https://doc.rust-lang.org/cargo/reference/lints.html>) shows such a
`[lints.cargo]` table, and it has no key for one dependency. So the table
turned the lint off for each dependency of `webdiff-bench`, also for its
normal dependencies. The review of PR #43 found the per-target option
`test = true`, which keeps the lint on.

The same page says, under the drawbacks of `unused_dependencies`: "As there
is no way to select all cargo targets that use `[dev-dependencies]`, they
are unchecked". cargo 1.100.1 checked the two dev-dependencies all the same.
With `test = true`, the fix does not depend on that difference.
