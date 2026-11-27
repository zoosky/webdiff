---
title: 'F0016: Release binaries and publish to crates.io'
alias: f0016
state: proposed
priority: medium
complexity: medium
dependencies: [f0001, f0015]
acceptance: []
file_refs:
  - cli/Cargo.toml
  - webdiff/Cargo.toml
  - CHANGELOG.md
related: [f0017]
uid: 01a21f0e-67c1-7776-a8de-5027a09c8189
---

# F0016: Release binaries and publish to crates.io

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0001, f0015

## Problem

The `zoosky` account published `webdiff` 0.1.0 and `webdiff_cli` 0.1.0 to
crates.io on 2024-06-29. Since then:

- The CLI package has the name `cli`, so a publish does not update
  `webdiff_cli`.
- The `repository` link in the published metadata points to a private GitHub
  repository. A user of the crate gets a 404.
- The published 0.1.0 crates still name the old author. crates.io does not
  delete a published version. Only a new release has the new author.
- There are no prebuilt binaries. A user needs a Rust toolchain to install
  webdiff.

## Proposal

- Rename the CLI package back to `webdiff_cli`. The binary name stays
  `webdiff`.
- Make the repository public, or remove the `repository` key. The owner
  decides.
- Add a release workflow that starts on a `vX.Y.Z` tag. It builds binaries
  with checksums for these targets: macOS arm64 and x86_64, Linux x86_64 and
  arm64 (glibc and musl), and Windows x86_64. `cargo-dist` is an option.
- The workflow publishes `webdiff` first and then `webdiff_cli`.
- After 0.2.0, consider a yank of 0.1.0. A yank stops new projects from
  selecting the version, but it does not delete the files.

## Acceptance criteria

- [ ] `cargo install webdiff_cli` installs a `webdiff` binary of the new
      version.
- [ ] A tag push creates a GitHub release with a binary and a checksum for
      each target.
- [ ] The crates.io page of each crate shows the new author, and a repository
      link that works or no repository link.
