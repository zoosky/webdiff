---
title: 'F0015: Define the public library API'
alias: f0015
state: proposed
priority: high
complexity: high
dependencies: [f0003]
acceptance: []
file_refs:
  - webdiff/src/lib.rs
  - cli/Cargo.toml
related: [f0004, f0006, b0008, f0016]
uid: 01a21f0e-67c1-7776-a8de-50263ba43201
---

# F0015: Define the public library API

**Status:** Proposed
**Priority:** P2
**Dependencies:** f0003

## Problem

The `webdiff` crate is on crates.io and docs.rs, but its API is not useful:

- `Configuration` has only `tld` and `delay`, and nothing reads them.
- `fetch_page_html_raw` hid errors (b0008), reported a redirect that did
  not happen (b0009), and lost the final URL of an error status (b0010).
  The fixes of these bugs give it the result `Result<PageResponse,
  FetchError>`, and remove `PageResponse::error_for_status` and
  `utils::log`. `FetchError` can move into one `webdiff::Error`.
- The public types are those of `reqwest` (`StatusCode`, `Response`,
  `Error`), which the crate re-exports as `webdiff::reqwest`.
- `fetch_page_html_raw` has no timeout: it uses the client of the caller,
  and `Client::new()` has none. A server that does not answer stops the
  caller with no limit. The crawl of the CLI has the request timeout of
  `spider` (120 seconds).
- The library has no `#![warn(missing_docs)]`, so a public item with no doc
  comment does not fail the quality gate.

f0003 removed the dead code: `put_hybrid_cache`, the unused fields, and the
re-exports other than `reqwest`.

The CLI uses the library only for the inventory comparison of f0004
(`webdiff::inventory`). It crawls with `spider` directly (`cli/src/crawl/`),
so another tool cannot use the crawl of webdiff.

## Proposal

- The library owns all checks. The CLI only parses the arguments, reads the
  project file, and writes the output.
- Main types:
  - `Site`: a live base URL with its crawl settings, or a snapshot (f0013).
  - `UrlMapper`: the mapping rules of f0004. It exists in
    `webdiff::inventory`.
  - `Crawl`: the result of a crawl.
  - `Check`: one comparison.
  - `Report`: the results, serializable.
- Errors: one `webdiff::Error` enum with `thiserror`. Library code does not
  use `unwrap` or `expect`.
- The `Crawl` type hides `spider`, so the crawler can change with no API
  break.
- Each public type has a doc comment with an example.
- Release the new API as 0.2.0, because it breaks the 0.1.0 API.

## Decisions

The user decided on 2026-11-29:

- f0023 comes before f0015.
- The crawl of the library is behind a Cargo feature `crawl` that is on by
  default. So `webdiff = "0.2"` can crawl with no extra setting. A user who
  needs only the inventory comparison disables it with
  `default-features = false`.

## Acceptance criteria

- [ ] `cli` uses only the public API of `webdiff`. It has no direct `spider`
      dependency.
- [ ] An example in `examples/` runs a site comparison through the library in
      less than 30 lines.
- [ ] `#![warn(missing_docs)]` is on, and `cargo doc` gives no warning.
- [ ] The public API has no `utils::log`, and no type or field that no code
      sets, for example `PageResponse::error_for_status`.
- [ ] Each request of the library has a default timeout, and the caller can
      change it.
