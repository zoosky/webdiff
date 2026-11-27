---
title: 'F0001: Run the quality gate in CI'
alias: f0001
state: proposed
priority: high
complexity: low
dependencies: [b0001, b0002, b0004]
acceptance: []
file_refs:
  - .github/workflows/ci.yml
  - AGENTS.md
related: [f0002]
uid: 01a21f0e-67b8-76e2-b7b1-833fb4e977ad
---

# F0001: Run the quality gate in CI

**Status:** Proposed
**Priority:** P2
**Dependencies:** b0001, b0002, and b0004. The jobs cannot pass until these
bugs are resolved

## Problem

The repository has no CI. The only check on a pull request is GitGuardian.
AGENTS.md defines a local quality gate: fmt, clippy for the default features
and for all features, tests, and docs. Nothing runs it, so a change that
breaks the gate can merge. On `main` the gate fails today (b0001, b0002).

## Proposal

Add `.github/workflows/ci.yml`. It runs on each pull request and on each push
to `main`, on GitHub-hosted `ubuntu-latest`. Jobs:

| Job | Command |
|-----|---------|
| `fmt` | `cargo fmt --all --check` |
| `clippy` | `cargo clippy --workspace --all-targets -- -D warnings` |
| `clippy-all-features` | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| `test` | `cargo test --workspace` |
| `doc` | `cargo doc --workspace --no-deps`, with `RUSTDOCFLAGS=-D warnings` |
| `msrv` | `cargo check --workspace --all-targets` on the toolchain that `rust-version` names |

- Cache the build with `Swatinem/rust-cache`.
- Resolve b0001 and b0002 before this PR or in it.
- Record in AGENTS.md that the workflow mirrors the local gate. A change to
  one needs the same change to the other.

## Out of scope

A job that runs `accent validate --config specs/config.yaml`. It needs the
`accent` binary on the runner. Add it in a follow-up spec when the install
step is clear.

## Acceptance criteria

- [ ] A pull request shows the six checks.
- [ ] Each job fails on a deliberate violation: an unformatted file, a clippy
      warning, a failing test, and a broken doc link.
- [ ] The jobs pass on `main` after b0001, b0002, and b0004 are resolved.
- [ ] AGENTS.md names the workflow.
