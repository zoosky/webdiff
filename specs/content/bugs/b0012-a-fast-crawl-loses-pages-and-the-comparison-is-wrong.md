---
title: 'B0012: A fast crawl loses pages, and the comparison is wrong'
uid: 01a22177-7eb7-76f1-91a4-9224e167324b
alias: b0012
state: resolved
affects: cli
fixed_in: 'PR #12'
file_refs:
  - cli/src/crawl.rs
  - cli/tests/large_site.rs
related: [b0013, f0004, f0019]
---

# B0012: A fast crawl loses pages, and the comparison is wrong

**Status:** Resolved (2026-11-28, PR #12)
**Priority:** P1. The result of `webdiff site` is wrong, and only a warning
on stderr tells the user
**Affects:** `webdiff site` (f0004)
**Date:** 2026-11-28
**Found by:** the first runs of the benchmark of f0019, on generated sites
of 1,000 articles on loopback

## Problem

`spider` sends each crawled page into a broadcast channel, and the
collector of `cli/src/crawl.rs` copies the page into the inventory. The
channel holds 512 pages. When the crawl sends pages faster than the
collector receives them, the channel overwrites the oldest pages. The
collector counts them as lost and prints a warning, but the inventory is
incomplete, so the comparison reports false missing and new pages.

Without a limit, `spider` derives its concurrency from the CPU count
(`calc_limits`): 144 on a machine with 12 cores. On loopback, 144 crawl
tasks send pages much faster than the collector task gets time on the
runtime.

## Reproduction

On `main` at 9795b74, with the generated sites of f0019 (1,000 articles
each), 12 runs of `webdiff site` gave this result 3 times:

```text
Warning: the crawl of http://127.0.0.1:9202/ lost 46 pages. The comparison is incomplete.
Compared 1021 pages of http://127.0.0.1:9201/ with 975 pages of http://127.0.0.1:9202/.
```

With a channel capacity of 1, each run lost hundreds of pages.

## Resolution

- The crawl of each site sends at most 16 requests at the same time
  (`crawl::CONCURRENCY`), with `Website::with_concurrency_limit`.
- The collector takes the channel guard of `spider`
  (`subscribe_guard`) and confirms each page with `inc`. A crawl task
  waits after each page until the collector has it. So at most 16 pages
  wait in the channel, and a compile-time check makes sure that the
  capacity (512) is at least the concurrency.
- `cli/tests/large_site.rs` crawls generated sites of 1,000 articles. One
  test sets the channel capacity to 16 with the test variable
  `WEBDIFF_PAGE_CHANNEL_CAPACITY`. Without the concurrency limit, this
  test fails, because the crawl loses pages.
- Measured on the same machine: the guard alone does not help. With the
  default concurrency and a capacity of 1, the crawl lost 400 to 800 pages
  of 1,021, with or without the guard. The concurrency limit is the fix,
  and the guard keeps the bound when the collector is slow.
