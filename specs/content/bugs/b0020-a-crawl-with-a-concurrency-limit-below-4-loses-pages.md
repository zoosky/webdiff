---
title: 'B0020: A crawl with a concurrency limit below 4 loses pages'
uid: 01a22631-c2dc-7368-acc4-a8ff61db310f
alias: b0020
state: open
priority: p3
affects: cli
fixed_in: ""
file_refs:
  - webdiff/src/crawl/mod.rs
  - cli/src/options/args.rs
related: [b0013, f0008]
---

# B0020: A crawl with a concurrency limit below 4 loses pages

**Status:** Open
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
