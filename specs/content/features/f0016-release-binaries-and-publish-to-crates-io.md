---
title: 'F0016: Release binaries and publish to crates.io'
alias: f0016
state: done
priority: p3
group: library_and_distribution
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

**Status:** Done (2026-11-30, PR #72). Steps 1 and 2 (PR #56, PR #57): 0.2.0 is released. PR #58 records the release. The owner tested `brew install`.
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

The workflow does not publish the crates, as the Proposal says. After the
Release workflow, a person publishes them by hand: `cargo publish -p
webdiff`, then `cargo publish -p webdiff_cli` (release step 8 of
AGENTS.md).

The user decided on 2026-11-30:

- **Homebrew.** webdiff gets a formula in the tap `zoosky/homebrew-tap`,
  next to driller and yqr: `brew install zoosky/tap/webdiff`.
- **Repository.** The owner makes `zoosky/webdiff` public before the first
  release tag, as driller and yqr are. Homebrew downloads the binaries of a
  GitHub release with no login.
- **Tooling.** dist (cargo-dist), as in yqr. It generates the release
  workflow, and pushes the formula to the tap.
- **Release.** Version 0.2.0 with the binaries and the formula. Later on
  2026-11-30, the user decided to publish 0.2.0 to crates.io too, after
  the merge of the release PR and the tag.
- **Package.** The CLI package has the name `webdiff_cli` now, because dist
  names the release archives after the package. The rename publishes
  nothing.
- **Targets.** macOS ARM and Intel, and Linux x86_64 and ARM with glibc. The
  Proposal also had Linux musl and Windows x86_64. They are not in step 1:
  - On Linux, the build compiled openssl-sys (sqlx of the feature `disk` of
    spider), so a static musl build needed a vendored OpenSSL. f0025
    removed OpenSSL from the build.
  - Homebrew has no Windows, and no user asked for it.

## Step 1: the release binaries and the Homebrew formula

- `[workspace.metadata.dist]` in the root `Cargo.toml` (dist 0.33.0, as
  yqr) and `.github/workflows/release.yml`, which `dist generate` writes:
  - A tag `vX.Y.Z` builds `webdiff` for `aarch64-apple-darwin`,
    `x86_64-apple-darwin`, `aarch64-unknown-linux-gnu`, and
    `x86_64-unknown-linux-gnu`, each as `webdiff_cli-<target>.tar.xz` with
    a `.sha256`, and a shell installer.
  - The Linux targets are glibc builds on native runners. The runners got
    `libssl-dev` and `pkg-config` (`[workspace.metadata.dist.dependencies.apt]`)
    for the build of openssl-sys, until f0025 removed OpenSSL and these
    packages. The linker drops OpenSSL: the binaries of
    the dry run link only `libc`, `libm`, `libgcc_s`, and the loader, and
    need glibc 2.34 or newer.
  - The `publish-homebrew-formula` job pushes `Formula/webdiff.rb` to the
    tap. It needs the secret `HOMEBREW_TAP_TOKEN` in `zoosky/webdiff`.
  - `.github/scripts/dist-regen.sh` writes the workflow, as in yqr. It
    sets the GitHub Actions bot as the committer of the formula push, in
    place of "axo bot" of dist. `allow-dirty = ["ci"]` permits that change.
  - The workflow does not run on a pull request (`pr-run-mode = "skip"`).
    The `release` job of `ci.sh` checks the plan, and that the workflow
    matches its config. Renovate ignores the workflow.
  - Two dry runs with `pr-run-mode = "upload"` built the four archives on
    PR #56 before the first tag. The first one found that dist cannot copy
    `license-file = "../LICENSE"`, so the CLI package has `license = "MIT"`,
    as the library has.
  - The runners of yqr: `macos-15` for ARM macOS, and `ubuntu-26.04` for
    the jobs that build nothing.
- The package `cli` has the name `webdiff_cli`, with a `homepage`, and
  the dist name `webdiff` for the release notes. clap has the name
  `webdiff`, so `webdiff --version` prints `webdiff X.Y.Z`.
- AGENTS.md has the release steps, with a check of the secret
  `HOMEBREW_TAP_TOKEN`. The install section of `README.md` comes with the
  release PR of 0.2.0, because its commands work only after that release.

## Step 2: the release of 0.2.0, and crates.io

- The release PR (PR #57) bumps `webdiff`, `webdiff_cli`, and `webdiff_examples` to
  0.2.0, and moves the changelog to a section `0.2.0`. `cargo publish
  --dry-run -p webdiff -p webdiff_cli` packages and builds both crates.
- Each crate has `LICENSE`, a link to the file of the root: Cargo packages
  the text. The packages have no `tests/`, because the tests need the
  fixture server, which is not on crates.io.
- After the merge: the tag `v0.2.0` starts the Release workflow. Then
  `cargo publish -p webdiff`, and `cargo publish -p webdiff_cli`.
- The yank of 0.1.0 stays open: the owner decides. It is not a criterion
  of this spec, and f0029 tracks it.

## The release of 0.2.0 (2026-11-30)

- The tag `v0.2.0` (commit `050c2bc`) started the Release workflow (run
  46422985402). Each of its 9 jobs passed: `plan`, the four builds,
  `build-global-artifacts`, `host`, `publish-homebrew-formula`, and
  `announce`.
- The GitHub release has the four archives, a `.sha256` of each, the
  shell installer, the formula, and the source. A download of
  `webdiff_cli-aarch64-apple-darwin.tar.xz` with no login matches its
  checksum, and its `webdiff --version` prints `webdiff 0.2.0`.
- `zoosky/homebrew-tap` has `Formula/webdiff.rb` for 0.2.0 (commit
  `1cfd4e6`, by the GitHub Actions bot).
- `cargo publish -p webdiff`, then `cargo publish -p webdiff_cli`
  published both crates, by `zoosky`, with the license MIT, the author
  "Zoo Sky", and the repository link `https://github.com/zoosky/webdiff`
  (HTTP 200).
- `cargo +1.100.1 install --locked webdiff_cli` installs `webdiff` 0.2.0
  from crates.io. With an older Rust, Cargo refuses the install, because
  `rust-version` is 1.100.1.
- The Benchmark workflow (run 46422985491) gives the first baseline,
  `benchmarks/results/v0.2.0.json`.

## Acceptance criteria

- [x] `cargo install webdiff_cli` installs a `webdiff` binary of the new
      version.
- [x] A tag push creates a GitHub release with a binary and a checksum for
      each target: `aarch64-apple-darwin`, `x86_64-apple-darwin`,
      `aarch64-unknown-linux-gnu`, and `x86_64-unknown-linux-gnu`.
- [x] `brew install zoosky/tap/webdiff` installs the `webdiff` binary of
      the release. The owner tested it on 2026-11-30.
- [x] The crates.io page of each crate shows the new author, and a repository
      link that works or no repository link. crates.io does not show the
      `authors` field. It shows the publisher `zoosky`, and the `Cargo.toml`
      of each published crate has `authors = ["Zoo Sky <...>"]`.
