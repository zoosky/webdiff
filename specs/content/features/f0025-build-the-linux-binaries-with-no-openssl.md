---
title: 'F0025: Build the Linux binaries with no OpenSSL'
uid: 01a22c63-09fa-77ed-9dfd-c7659c13b8a9
alias: f0025
state: done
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

**Status:** Done (2026-11-30). Step 1, the build with no OpenSSL (PR #70). Step 2,
the static musl binaries (PR #71).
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

## Step 1: the build with no OpenSSL

In spider 2.54.3, `reqwest_native_tls_native_roots` gives reqwest with
rustls, despite its name. So only `disk_native_tls` still used OpenSSL:
`sqlx` with SQLite and native-tls, for the disk store of spider.

- `webdiff/Cargo.toml` turns off the default features of spider, and turns
  on each feature of its `default`, `basic`, `__basic`, and `basic_tls`
  but `disk_native_tls`. It names `reqwest_rustls_tls` in place of
  `reqwest_native_tls_native_roots`: both map to `reqwest/rustls`. No code of spider tests these umbrella names, and
  none tests `disk_native_tls` or `reqwest_native_tls_native_roots`.
  `cargo tree -e features` of spider differs only in the umbrella names,
  `disk`, `disk_native_tls`, and `sqlx`.
- With `disk`, spider made a sqlite store for each crawl. It moved its set
  of visited URLs there under memory pressure, or above 15,000 URLs. Now
  the set stays in memory, with no bound, and spider writes no sqlite file.
  Above 15,000 URLs, spider logs a warning. The other bound, `bloom`, can
  skip a URL, so webdiff does not use it. Cargo.lock has 722 fewer lines.
- `cargo tree --workspace -i openssl-sys` and `-i native-tls` find
  nothing, for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`.
- A build of `main` and a build of the branch crawled `site-a`, `site-b`,
  and `staging` (with Basic Auth):
  - The page lists of `webdiff page` are the same: 8, 8, and 3 pages.
  - The summary of `webdiff site` of `site-a` and `site-b` is the same.
- `aws-lc-sys`, the crypto of rustls, builds with the `cc` builder: it
  needs a C compiler, and uses `pkg-config` only to find a system AWS-LC.
  So the release config installs no apt package now. `release.yml` does
  not change: `dist build` installs the packages. The README names the C
  compiler for `cargo install`, and the OpenSSL headers only for 0.2.0.
  `zstd-sys` needs the C compiler too.
- The `clippy` job of `ci.sh` fails when `cargo tree --all-features
  --target all` finds `openssl-sys` or `native-tls`.
- sqlx turned on the `log` feature of `tracing`, so `--verbose` printed the
  events of the crates that log with `tracing`. The CLI now turns it on
  itself.

## Step 2: the static musl binaries

- The dist targets are now also `x86_64-unknown-linux-musl` and
  `aarch64-unknown-linux-musl`, as yqr has the first. `dist plan` builds
  each on a native runner (`ubuntu-22.04` and `ubuntu-22.04-arm`), and
  installs `musl-tools` there. `musl-gcc` compiles the C code of
  `aws-lc-sys` and `zstd-sys`.
- yqr has no C code, so only a real build could show that the build works.
  So PR #71 first set `pr-run-mode = "upload"`, for a dry run. The Release
  workflow then built each of the six targets on the pull request, with no
  release and no publish. Each build passed.
- The two musl archives of the dry run have a valid checksum. `file`
  gives "static-pie linked" for x86_64 and "statically linked" for
  aarch64.
- The review of PR #71 asked for a run of the binaries (rule 8). A
  temporary workflow of PR #71 (run 46519386507) ran the two binaries of
  the dry run on an x86_64 and an ARM runner. Each check passed on both:
  - `--version`.
  - `webdiff page` of the fixture site `site-a` gives 8 pages, over HTTP,
    through the name `localhost` (the resolver of musl), and over HTTPS
    with `--accept-invalid-certs` (rustls with aws-lc).
  - With no `--accept-invalid-certs`, the invalid certificate stops the
    crawl.
  - `webdiff site` of `site-a` and `site-b` gives "Matched: 7. Missing: 1.
    New: 1. SEO: 11. Content: 7. Links: 2.", as the glibc build.
  - In Alpine, which has no glibc, `--version` and a crawl of 8 pages.
  A later commit removed the workflow.
- The installer and the formula of the dry run show two more facts. The
  shell installer takes the glibc binary from glibc 2.35 on, the glibc of
  the build runner, and else the static binary. The Homebrew formula
  always takes the glibc binary on Linux. The README says so.
- The static binary uses the allocator of musl, which can be slow with
  many threads. f0028 measures it.
- A later commit of PR #71 set `pr-run-mode = "skip"` again. The README
  and the changelog name the static binaries.

## Acceptance criteria

- [x] `cargo tree -i openssl-sys --target x86_64-unknown-linux-gnu` of the
      CLI finds nothing.
- [x] The quality gate passes, and the crawl of each fixture site gives the
      same pages as before.
- [x] The release has a static Linux binary (musl), which needs no glibc:
      the dry run of PR #71 built it for x86_64 and ARM, and the binaries
      ran on Linux and in Alpine. The next release has them.
