---
title: 'F0025: Build the Linux binaries with no OpenSSL'
uid: 01a22c63-09fa-77ed-9dfd-c7659c13b8a9
alias: f0025
state: proposed
priority: p3
group: library_and_distribution
complexity: medium
dependencies: [f0016]
acceptance: []
file_refs:
  - webdiff/Cargo.toml
  - Cargo.toml
related: [f0016, f0008]
---

# F0025: Build the Linux binaries with no OpenSSL

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0016

## Problem

The build of the Linux binaries of the release (f0016) compiles OpenSSL
(`openssl-sys`). `webdiff` uses `spider` with its default features, and two
of them use OpenSSL on Linux:

- `reqwest_native_tls_native_roots` (in `basic_tls`): the HTTP client of
  spider uses native-tls.
- `disk_native_tls` (in `__basic`): sqlx with SQLite, for a disk cache that
  webdiff does not use.

`cargo tree -p webdiff_cli -e normal -i openssl-sys --target
x86_64-unknown-linux-gnu` shows both paths. The review of PR #56 found this.
The linker drops OpenSSL from the binary, because webdiff calls no code of
it: the binaries of the dry run link only glibc. But the build needs the
headers of OpenSSL, and a static musl build needs a vendored OpenSSL. The
two features also compile code that webdiff does not use.

## Proposal

- Turn off the default features of `spider`, and turn on only the features
  that webdiff needs, with rustls in place of native-tls. Each feature of
  `__basic` needs a check: for example `encoding` for the charset of a page,
  `sync`, `cookies`, and `balance`.
- Then add `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` as
  static targets of dist, as yqr has.

## Acceptance criteria

- [ ] `cargo tree -i openssl-sys --target x86_64-unknown-linux-gnu` of the
      CLI finds nothing.
- [ ] The quality gate passes, and the crawl of each fixture site gives the
      same pages as before.
- [ ] The release has a static Linux binary (musl), which needs no glibc.
