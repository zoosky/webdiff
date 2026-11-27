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

- `Configuration` does nothing.
- `put_hybrid_cache` is an empty function.
- `fetch_page_html_raw` hides errors (b0008).
- The crate re-exports `reqwest`, `tokio`, `tokio_stream`, `url`, and
  `string_concat`, with no reason.

The CLI does not use the library, so another tool cannot use the checks of
webdiff.

## Proposal

- The library owns all checks. The CLI only parses the arguments, reads the
  project file, and writes the output.
- Main types:
  - `Site`: a live base URL with its crawl settings, or a snapshot (f0013).
  - `UrlMap`: the mapping rules of f0004.
  - `Crawl`: the result of a crawl.
  - `Check`: one comparison.
  - `Report`: the results, serializable.
- Errors: one `webdiff::Error` enum with `thiserror`. Library code does not
  use `unwrap` or `expect`.
- The `Crawl` type hides `spider`, so the crawler can change with no API
  break.
- Each public type has a doc comment with an example.
- Release the new API as 0.2.0, because it breaks the 0.1.0 API.

## Acceptance criteria

- [ ] `cli` uses only the public API of `webdiff`. It has no direct `spider`
      dependency.
- [ ] An example in `examples/` runs a site comparison through the library in
      less than 30 lines.
- [ ] `#![warn(missing_docs)]` is on, and `cargo doc` gives no warning.
