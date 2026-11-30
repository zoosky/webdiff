---
title: 'F0003: Remove dead code and unused dependencies'
alias: f0003
state: done
priority: p2
group: foundation
complexity: low
dependencies: []
acceptance: []
file_refs:
  - webdiff/Cargo.toml
  - cli/Cargo.toml
  - webdiff/src/lib.rs
  - webdiff/src/configuration.rs
  - webdiff/src/utils/mod.rs
related: [b0002, f0006, f0014, f0015]
uid: 01a21f0e-67bb-7743-a8f5-ae7425f13a9a
---

# F0003: Remove dead code and unused dependencies

**Status:** Done (2026-11-28, PR #9)
**Priority:** P2
**Dependencies:** none

## Problem

Most of the `webdiff` library is code adapted from the internals of `spider`,
and nothing uses it:

- `Configuration` has about 12 fields. Only `tld` and `delay` have setters,
  and no code reads any field.
- `put_hybrid_cache` is an empty function.
- The CLI calls `spider` directly. It uses the library only for its `tokio`
  re-export.

These dependencies are not used:

- In `webdiff`: `serde-xml-rs`, `strum`, `smallvec`, `minijinja`, and
  `spider`.
- In `cli`: `serde_json`.

Cargo 1.100.0, the pinned development toolchain, already warns about three
of them: `unused dependency minijinja`, `serde-xml-rs`, and `spider`. No code
in `webdiff/src` names `strum` or `smallvec` either, but cargo does not warn
about these two.

They add compile time and supply-chain surface. The four Cargo features
`cache_chrome_hybrid`, `chrome`, `headers`, and `sitemap` have no
dependencies and enable nothing real. A fifth feature, `cache`, broke the
build, and the fix of b0002 removed it.

## Proposal

- Remove the unused dependencies. Add a dependency back in the PR that first
  uses it. For `minijinja`, see [Report templating](#report-templating).
- Remove the `Configuration` fields that no code reads, and the
  `put_hybrid_cache` stub.
- Keep `fetch_page_html_raw` until f0015 defines the public API. Fix b0008
  in it before then.
- Remove the four features. Add a feature again when a spec needs one, for
  example `visual` for f0012.
- Remove the `pub extern crate` re-exports that are not a deliberate part of
  the API.

### Report templating

webdiff renders its result reports from the data that it gathers with
MiniJinja 3, the latest major version. The latest release is 3.1.0, published
on 2026-11-07, with `rust-version` 1.70. The locked `minijinja` 2.24.0 is not
used, so:

- Remove `minijinja` 2 in this feature, with the other unused dependencies.
- The PR with the first report template adds `minijinja = "3"`. That is the
  HTML report of f0014, or a text or Markdown summary of f0006 if it uses a
  template. Never add `minijinja` 2 again.
- The templates read the serializable `Report` (f0006, f0015) and compute
  nothing. One data model gives each output format.
- Embed the templates in the binary (`include_str!`), so the CLI needs no
  template files at run time.
- The report data uses `Vec` and `BTreeMap`, never `HashMap`. A template
  iterates a map in the order of the data, and the order of a `HashMap`
  changes from run to run. A stable order keeps the golden report files of
  f0006 and f0014 valid.
- The HTML template escapes all gathered data, because page titles, URLs,
  and text come from the crawled sites.

## Acceptance criteria

- [x] `cargo machete` or `cargo udeps` reports no unused dependency, and
      `cargo build` gives no `unused dependency` warning.
- [x] `Cargo.lock` contains no `minijinja` 2.x.
- [x] `webdiff/Cargo.toml` declares no feature that does nothing.
- [x] The quality gate passes, including the `--all-features` lane.

## Result

Delivered in PR #9 on 2026-11-28.

- Removed from `webdiff`:
  - The features `cache_chrome_hybrid`, `chrome`, `headers`, and `sitemap`,
    and the code they gated: `PageResponse::headers`, `put_hybrid_cache`,
    and the condition on `Configuration::new`.
  - The `Configuration` fields that no code read. `tld` and `delay` stay,
    with their setters and a unit test.
  - `HttpResponse` and `HttpVersion`, which only `put_hybrid_cache` used.
  - The re-exports of `reqwest`, `tokio`, `tokio_stream`, `url`,
    `string_concat`, and `CaseInsensitiveString`.
  - The dependencies `minijinja`, `serde-xml-rs`, `strum`, `smallvec`,
    `compact_str`, `case_insensitive_string`, `string_concat`, `url`, and
    `spider`. `tokio` is a dev-dependency of the tests now.
- Removed from `cli`: `serde_json`, and the dependency on the `webdiff`
  library. The CLI used the library only for its `tokio` re-export, so it
  depends on `tokio` directly. f0015 makes the CLI use the library.
- `fetch_page_html_raw` stays as it is, with its error behavior (b0008).
- MiniJinja: this feature removes version 2 and does not add version 3.
  The first report template adds it (see Report templating).
- Checks:
  - `cargo build --workspace --all-targets` gives no warning. Before, cargo
    1.100.0 warned about three unused dependencies.
  - `cargo machete` 0.10.1 finds no unused dependency. On `main` before
    this change, it reported unused dependencies, for example `spider` and
    `strum`.
  - `Cargo.lock` contains no `minijinja`, and no `serde-xml-rs`.
  - `ci.sh --parallel`: 7 of 7 jobs pass with cargo-nextest 0.9.152, the
    version of `.config/nextest.toml`. With an older nextest, the `test` job
    stops at the version check and prints the install command.
  - CI of the PR: 7 of 7 jobs pass. The first `test` job builds nextest
    0.9.152 (about 6 minutes), and later runs restore it from the cache.
- `/code-review` of the PR found no blocking issue. It found four existing
  defects of `fetch_page_html_raw`: b0009 and b0010 record two of them,
  and b0008 now includes the other two. The PR also corrects the review
  nits: it keeps the `reqwest` re-export, because the public API uses
  `reqwest` types, and it corrects stale docs and the CI tool caches.
- The same PR moves the `test` job to cargo-nextest (see f0001), and adds
  the work cycle to `CLAUDE.md`.
