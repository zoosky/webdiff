---
title: 'F0018: Upgrade the project to Rust 1.100'
uid: 01a2215e-b905-74ff-be1c-ecbc68d171a3
alias: f0018
state: done
priority: critical
complexity: low
dependencies: []
acceptance: []
file_refs:
  - rust-toolchain.toml
  - Cargo.lock
  - webdiff/Cargo.toml
  - cli/Cargo.toml
  - examples/Cargo.toml
  - fixture-server/Cargo.toml
  - README.md
related: [b0004, f0001]
---

# F0018: Upgrade the project to Rust 1.100

**Status:** Done (2026-11-28, PR #11)
**Priority:** P1. The user asked for the whole project on the latest Rust
**Dependencies:** none

## Problem

The development toolchain is Rust 1.100.0, but the minimum supported Rust
version (`rust-version`) is 1.88 (b0004). Resolver 3 prefers dependency
versions that fit `rust-version`, so the lock file holds versions for Rust
1.88. Rust 1.100.1 (2026-11-25) is the latest stable release.

The README shows no state of the project: no CI status, no crate version,
and no supported Rust version.

## Proposal

1. Pin the development toolchain to the latest patch release, 1.100.1.
2. Set `rust-version = "1.100"` in the four manifests. The `msrv` job then
   checks Rust 1.100.0.
3. Run `cargo update`, so resolver 3 selects the latest versions for Rust
   1.100. Bump a direct dependency to a new semver-incompatible release
   when the code compiles without a change.
4. Add the usual badges to the top of `README.md`: CI, crates.io, docs.rs,
   downloads, `rust-version`, and the license.
5. Update AGENTS.md and the CHANGELOG.

## Acceptance criteria

- [x] `rust-toolchain.toml` pins 1.100.1, and all manifests declare
      `rust-version = "1.100"`.
- [x] `cargo update --dry-run` changes nothing. The remaining old versions
      are pinned by other crates.
- [x] `ci.sh --parallel` passes on 1.100.1, and the `msrv` job passes on
      1.100.0.
- [x] `README.md` starts with the badges.

## Result

Delivered in PR #11 on 2026-11-28.

- Toolchain 1.100.1 and `rust-version = "1.100"` in `webdiff`, `cli`,
  `examples`, and `fixture-server`.
- `cargo update` changed 144 packages to the highest versions for Rust
  1.100, for example `spider` 2.53.6 to 2.54.2, `tokio` 1.53.1 to 1.54.1,
  `reqwest` 0.13.4 to 0.13.5, and `clap` 4.6.6 to 4.6.10.
- `base64` 0.22 to 0.23 in the fixture server. The code compiles without a
  change. Version 0.22.1 stays in the lock file for other crates.
- Still behind, because other crates pin them: `generic-array` 0.14.7
  (0.14.9 exists) and `matchit` 0.8.4 (0.8.6 exists).
- The README badges. The CI badge gives 404 without a login while the
  repository is private. The crates.io, docs.rs, and download badges show
  the published release 0.1.0.
- AGENTS.md: the versions, and the steps for the next Rust release.
- CLAUDE.md: the merge command of the work cycle. The ruleset of `main`
  requires a linear history and a review, so the cycle merges with
  `--squash --admin`, as the user allowed.
