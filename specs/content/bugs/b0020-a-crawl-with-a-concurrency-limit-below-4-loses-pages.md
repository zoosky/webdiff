---
title: 'B0020: A crawl with a concurrency limit below 4 loses pages'
uid: 01a22631-c2dc-7368-acc4-a8ff61db310f
alias: b0020
state: resolved
priority: p3
affects: cli
fixed_in: 'PR #47'
file_refs:
  - webdiff/src/crawl/resume.rs
  - webdiff/src/crawl/mod.rs
  - webdiff/src/crawl/options.rs
  - webdiff/tests/crawl.rs
  - cli/src/options/args.rs
related: [b0013, f0008]
---

# B0020: A crawl with a concurrency limit below 4 loses pages

**Status:** Resolved (2026-11-29, PR #47)
**Priority:** P3. `--concurrency` refuses the values that lose pages, so no
result is wrong. But a small server cannot get a crawl of 1 request at a
time.
**Affects:** the crawl of `webdiff site`, `webdiff page`, and the crawl
source of `webdiff redirects`
**Date:** 2026-11-29
**Found by:** the tests of `--concurrency` (f0008)

## Problem

With `with_concurrency_limit(Some(N))` of `spider` 2.54.2, a crawl with a
small N stops before it reaches each page. A run on 2026-11-29, against the
generated sites of 1,000 articles (1,021 pages for each site):

| N | Pages of the old site | Pages of the new site |
|---|-----------------------|-----------------------|
| 1 | 22 | 22 |
| 2 | 1,021, 1,021, 405 | 1,021, 85, 1,021 |
| 3 | 1,021 (3 runs) | 1,021 (3 runs) |
| 4 | 1,021 (4 runs) | 1,021 (4 runs) |

N = 2 gives a different result on each run, so the cause is a race. b0013
found the same loss with N = 1.

## Fix

- f0008 refuses a `--concurrency` below 4 with exit status 2, so no crawl
  loses pages. N = 3 was complete in 3 runs, but with a race the minimum
  stays at the value that b0013 and f0008 measured.
- Find the cause in `spider`: the crawl loop probably ends when the queue
  looks empty while the permits of the limit are in use. Report it to
  `spider`, or use a semaphore of webdiff for the limit.
- Then allow N = 1, so a crawl can send 1 request at a time to a small
  server. A test with N = 1 must find each page of the generated sites.

## Cause

The cause is in `crawl_concurrent_raw` of `spider` 2.54.2
(`spider/src/website.rs`), the crawl loop of each HTTP crawl. The `main`
branch of `spider` has the same code. Each round of the loop moves the new
links into `stream`, a batch. The inner loop takes a link from `stream` only
when a permit of the limit is free. After each step, this check ends the
whole crawl:

```rust
if links.is_empty() && set.is_empty() || exceeded_budget {
    // ...
    break 'outer;
}
```

The check does not look at `stream`. With a limit of 1, the first link of
the batch runs, and the other links wait in `stream`. When that page adds no
new link, `links` and `set` are empty, so the crawl ends, and the links in
`stream` are lost.

A probe on 2026-11-29, with the crawl of the library:

| Site | Limit 1 | Limit 2 | Limit 4 or 16 |
|------|---------|---------|---------------|
| A start page with links to 10 pages that have no links | 2 of 11 pages, on each run | 11 of 11 | 11 of 11 |
| The generated old site of 1,000 articles | each page | each page | each page |

In the generated site, almost each page links to a page that the crawl has
not requested yet, so `links` is not empty at the check. The losses at a
limit of 2 in the table of the Problem came from the crawl code before
f0015, and they did not come back.

## Resolution

- The user decided on 2026-11-29: a resume in webdiff, and a report to
  `spider`.
- **Upstream.** spider-rs/spider#460 reports the cause.
  spider-rs/spider#461 fixes the check: when `links` and `set` are empty,
  the loop moves the links of `stream` back into `links` and starts a new
  round. Its test crawls a start page with 10 pages that have no links, with
  a limit of 1. With the fix, the probe found each page at each limit.
- **webdiff.** `webdiff/src/crawl/resume.rs` resumes the crawl after each run
  of `spider`:
  - The crawl collects the links of each page (`with_return_page_links`). It
    resolves each `href` as `spider` does: with `convert_abs_path` of
    `spider`, against the URL where the page is. A page with a `<base>`
    element gives no links.
  - After the run, the resume keeps the links on a host of the crawl, with
    the scheme of the crawl, from `get_page_selectors` of `spider`, as
    `parent_host_match` of `spider` decides. It gives the links that the
    crawl did not request to a new run (`persist_links`), as
    `--from-sitemap` does. A run that requests no new URL ends the resume.
  - Each link passes the checks of `spider` again: `robots.txt`, the
    patterns of `--exclude` and of the guard, `--include`, the depth, and the
    limit.
- The smallest `--concurrency` of a crawl is 1 now (`MIN_CONCURRENCY`).
- Tests:
  - `webdiff/tests/crawl.rs` crawls the site of 10 leaf pages with a limit
    of 1 (each page, three runs), with a pattern of `exclude` (no request for
    the pattern, and each page one time), and the generated site of 1,000
    articles (the URLs at a limit of 1 are those at 16). Without the
    resume, the first test gives 2 pages.
  - `cli/tests/crawl_controls.rs` compares the fixture sites with
    `--concurrency 1`.
  - The CLI tests that count the requests of a crawl pass with no change, so
    the resume sends no extra request at the default limit of 16.
- When a release of `spider` has the fix, the resume can go.
