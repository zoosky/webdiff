---
title: 'F0016: Release binaries and publish to crates.io'
alias: f0016
state: in_progress
priority: p3
complexity: medium
dependencies: [f0001, f0015]
acceptance: []
file_refs:
  - Cargo.toml
  - cli/Cargo.toml
  - webdiff/Cargo.toml
  - .github/workflows/release.yml
  - CHANGELOG.md
related: [f0017]
uid: 01a21f0e-67c1-7776-a8de-5027a09c8189
---

# F0016: Release binaries and publish to crates.io

**Status:** In Progress. Step 1 (the release binaries and the Homebrew formula) is done (PR #56).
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

## Decisions

The user decided on 2026-11-30:

- **Homebrew.** webdiff gets a formula in the tap `zoosky/homebrew-tap`,
  next to driller and yqr: `brew install zoosky/tap/webdiff`.
- **Repository.** The owner makes `zoosky/webdiff` public before the first
  release tag, as driller and yqr are. Homebrew downloads the binaries of a
  GitHub release with no login.
- **Tooling.** dist (cargo-dist), as in yqr. It generates the release
  workflow, and pushes the formula to the tap.
- **Release.** Version 0.2.0 with the binaries and the formula. The
  crates.io publish comes in a later release, because a publish cannot be
  undone.
- **Package.** The CLI package has the name `webdiff_cli` now, because dist
  names the release archives after the package. The rename publishes
  nothing.

## Step 1: the release binaries and the Homebrew formula

- `[workspace.metadata.dist]` in the root `Cargo.toml` (dist 0.33.0, as
  yqr) and `.github/workflows/release.yml`, which `dist generate` writes:
  - A tag `vX.Y.Z` builds `webdiff` for `aarch64-apple-darwin`,
    `x86_64-apple-darwin`, `aarch64-unknown-linux-gnu`, and
    `x86_64-unknown-linux-gnu`, each as `webdiff_cli-<target>.tar.xz` with
    a `.sha256`, and a shell installer.
  - The CLI uses rustls with `aws-lc-sys`, so the Linux targets are glibc
    builds on native runners. A static musl build needs more setup.
  - The `publish-homebrew-formula` job pushes `Formula/webdiff.rb` to the
    tap. It needs the secret `HOMEBREW_TAP_TOKEN` in `zoosky/webdiff`.
  - On a pull request, the workflow runs only its `plan` job.
  - The runners of yqr: `macos-15` for ARM macOS, and `ubuntu-26.04` for
    the jobs that build nothing.
- The package `cli` has the name `webdiff_cli`, with a `homepage`.
- `README.md` has an install section. AGENTS.md has the release steps.

## Step 2: crates.io

- Publish `webdiff` and then `webdiff_cli`, and decide about the yank of
  0.1.0.

## Acceptance criteria

- [ ] `cargo install webdiff_cli` installs a `webdiff` binary of the new
      version.
- [ ] A tag push creates a GitHub release with a binary and a checksum for
      each target.
- [ ] `brew install zoosky/tap/webdiff` installs the `webdiff` binary of
      the release.
- [ ] The crates.io page of each crate shows the new author, and a repository
      link that works or no repository link.
