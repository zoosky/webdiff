---
title: 'F0015: Define the public library API'
alias: f0015
state: done
priority: p2
group: library_and_distribution
complexity: high
dependencies: [f0003]
acceptance: []
file_refs:
  - webdiff/src/lib.rs
  - webdiff/src/error.rs
  - webdiff/src/utils/mod.rs
  - webdiff/src/crawl/mod.rs
  - webdiff/src/site/mod.rs
  - cli/src/crawl.rs
  - webdiff/src/redirects/run.rs
  - cli/src/site/mod.rs
  - cli/src/redirects.rs
  - cli/Cargo.toml
  - examples/site.rs
related: [f0004, f0006, b0008, f0016]
uid: 01a21f0e-67c1-7776-a8de-50263ba43201
---

# F0015: Define the public library API

**Status:** Done. The four steps are in PR #34, PR #35, PR #36, PR #38,
and PR #39. The release of 0.2.0 stays a step of
the user.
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
- f0015 has four steps, each a pull request:
  1. Hygiene: `#![warn(missing_docs)]`, one `webdiff::Error`, a default
     timeout for each request, and no dead `Configuration`.
  2. The crawl and the guard move into `webdiff::crawl`, behind the feature
     `crawl`.
  3. The checks of `site` and `redirects`, and the report, move into the
     library.
  4. An example in `examples/` of less than 30 lines.

  The release of 0.2.0 (the tag, and the publish to crates.io) stays a step
  of the user.
- The crawl of the library is behind a Cargo feature `crawl` that is on by
  default. So `webdiff = "0.2"` can crawl with no extra setting. A user who
  needs only the inventory comparison disables it with
  `default-features = false`.

The user decided on 2026-11-29 for step 3:

- Step 3 has two pull requests: 3a moves the site check and its report,
  and 3b moves the redirect check and its report.
- The whole report is in the library: the JSON report with `fail_on` and
  `failed`, and the text output. The CLI only writes the result to stdout
  or to a file.
- The feature `seo` is on by default, and serde is a dependency of `seo`.
  The module `webdiff::site` exists when the features `crawl` and `seo` are
  on. No new feature.

Note of 2026-11-29: b0022 moved serde to the feature `crawl` only. The
feature `seo` alone uses no serde, and the library denies an unused
dependency. Each user of serde needs `crawl`: the JSON reports, and the
data of the HTML page of f0010. The decision "no new feature" stays.

## Step 2: the crawl of the library

The crawl, the guard, and the sitemap reader moved from `cli/src/` to
`webdiff::crawl`, behind the feature `crawl`:

- `Crawler::new(url, &Options)` and `Crawler::run` replace `crawl::prepare`
  and `crawl::crawl` of the CLI. `Options` has the crawl settings, so the
  library does not know the command line.
- The library prints nothing (AGENTS.md rule 9). A notice of a crawl goes
  to the callback of `Crawler::on_notice`, at the time that it occurs. A
  `Crawl-delay` notice comes before the first page, so a callback can show
  it before a slow crawl.
- A crawl that cannot start is `Error::NotStarted` with a `NotStarted`
  reason. The reasons name the fields of `Options`. `cli/src/crawl.rs` gives
  the same messages as before, with the names of the options of the command
  line.
- `crawl::guard`, `crawl::sitemap`, and `crawl::credentials` are public,
  because the redirect check and the file check of the CLI use them. Step 3
  moves these checks into the library. Then step 3 decides which of these
  modules stay public.

## Step 3a: the site check of the library

`webdiff::site` has the comparison of two sites that `webdiff site` had:

- `Check::new(old, new, options).run()` crawls the two sites at the same
  time, and compares the inventories, the SEO metadata, and the
  `robots.txt` files and sitemaps. A `Site` is a start URL with its own
  `crawl::Options`.
- The `Report` has the results, the classes of `fail_on` with an entry,
  the JSON report (`to_json`), and the text output (`text`). The JSON
  report stays the same. The text output names no option of the command
  line.
- `Check::on_notice` gives the notices of the comparison: the notices of
  the two crawls, and those of the files. The CLI writes them to stderr,
  with the names of its options.
- The CLI keeps the arguments, the output file, the notes on stderr, and
  the exit status.

## Step 3b: the redirect check of the library

`webdiff::redirects` has the check of a list of old URLs that
`webdiff redirects` had, with the feature `crawl`:

- `Check::new(from, host, options).run()` reads the old URLs of a
  `Source`: a sitemap, a crawl, a text file, or a list. It checks the
  chain of each one with the guard of the crawl. `CheckOptions` has the
  target, the rules, the redirect limit, `fail_on`, and the crawl options
  of the host and of the source.
- The `Report` has the checked chains, the outcomes of `fail_on` with a
  chain, the JSON report (`to_json`), and the text output (`text`). The
  JSON report stays the same.
- The JSON report of a redirect check needs no SEO metadata. So the
  feature `crawl` also gives serde, as `seo` does. This is no new feature,
  as the user decided for step 3.
- The CLI keeps the arguments, the output file, the note on stderr, and
  the exit status. It has no serde dependency now.

## Step 4: the example

`examples/site.rs` compares two sites through `webdiff::site` in 29 lines.
It takes the old site, the new site, and the mapping rules from the command
line. It writes the text report. The exit status is 1 for a missing page,
and 2 for an error.
The `crawl` example uses `webdiff::crawl` now, so the examples crate has no
direct `spider` dependency.

## Acceptance criteria

- [x] `cli` uses only the public API of `webdiff`. It has no direct `spider`
      dependency (step 2).
- [x] An example in `examples/` runs a site comparison through the library in
      less than 30 lines: `examples/site.rs` has 29 lines (step 4).
- [x] `#![warn(missing_docs)]` is on, and `cargo doc` gives no warning
      (step 1).
- [x] The public API has no `utils::log`, and no type or field that no code
      sets, for example `PageResponse::error_for_status`. Step 1 removed
      `Configuration`.
- [x] Each request of the library has a default timeout, and the caller can
      change it: `utils::DEFAULT_TIMEOUT`, `fetch_page_html_raw_with`, and
      `redirects::Options::timeout` (step 1).
