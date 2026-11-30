---
title: 'B0020: A crawl with a concurrency limit below 4 loses pages'
uid: 01a22631-c2dc-7368-acc4-a8ff61db310f
alias: b0020
state: resolved
priority: p3
affects: cli
fixed_in: 'PR #62'
file_refs:
  - webdiff/src/crawl/mod.rs
  - webdiff/src/crawl/options.rs
  - webdiff/tests/crawl.rs
  - cli/src/options/args.rs
related: [b0013, f0008]
---

# B0020: A crawl with a concurrency limit below 4 loses pages

**Status:** Resolved (2026-11-30, PR #62). `spider` 2.54.3 has spider-rs/spider#461,
and a crawl accepts a concurrency of 1.
**Priority:** P3. Until the fix, `--concurrency` refused the values that
lose pages, so no result was wrong. But a small server could not get a
crawl of 1 request at a time.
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

## Status

- **Upstream.** spider-rs/spider#460 reports the cause.
  spider-rs/spider#461 fixes the check of `crawl_concurrent_raw`: when
  `links` and `set` are empty, the loop moves the links of `stream` back into
  `links` and starts a new round. Its test crawls a start page with 10 pages
  that have no links, with a limit of 1. With the fix, the probe found each
  page at each limit.
- **webdiff, PR #47.** The smallest `--concurrency` of a crawl is 2
  (`MIN_CONCURRENCY`). The loop loses links only when no task runs while
  links wait in `stream`. With 2 or more permits, a free permit takes the
  next link of `stream` before the last task ends. The probes agree. A
  limit of 1 stays refused, and the message names spider-rs/spider#460.
- **Resolution.** `spider` 2.54.3 (2026-11-30) has spider-rs/spider#461,
  and spider-rs/spider#462 keeps the links that wait for a permit in each
  crawl loop.
  webdiff makes 2.54.3 the minimum version of `spider` in
  `webdiff/Cargo.toml`, and sets `MIN_CONCURRENCY` to 1:
  - `--concurrency 1` and `crawl.concurrency: 1` of the project file now
    crawl, and 0 stays an error.
  - With 1, `webdiff site` also reads `robots.txt` and the sitemap of a
    site one after the other, so each site gets 1 request at a time.
  - The fixture server counts the most requests that it handled at the
    same time (`most_in_flight`).
- **Tests.**
  - The 10 leaf pages: three crawls with a limit of 1 find each page, with
    1 request at a time. A crawl with 4 has more, so the count works. With
    `spider` 2.54.2, the first crawl finds 2 of 11 pages.
  - The generated site of 1,000 articles: a crawl with 1 finds the same
    pages as with 16, with 1 request at a time. So does `webdiff site
    --concurrency 1` on both generated sites.
  - The project file with `concurrency: 1` crawls the fixture sites with 1
    request at a time to each site.

## A resume in webdiff (not used)

The user first decided on a resume in webdiff: after each run of `spider`,
give the links that the crawl did not request to a new run. PR #47 had a
first version. Its review found that it copies the link rules of `spider`
wrongly in common cases:

- After a start URL that redirects from `http://` to `https://`, `spider`
  stores the links with the scheme of the redirect target. The resume took
  the scheme of the start URL, so it could crawl the whole site again over
  `http`, also at the default limit of 16.
- `spider` resolves a relative link against the URL that it requested, and
  a link with an absolute path against the domain of the crawl. The resume
  used the redirect target of the page, so it could request pages that
  `spider` does not request.
- The resume took no links from a page with a `<base>` element, so a site
  with `<base>` on each page still lost pages at a limit of 1.

The fixture tests cannot show a redirect of the scheme, because the guard
refuses it on loopback. The user then decided on 2026-11-29 for a minimum
of 2, and no resume.
