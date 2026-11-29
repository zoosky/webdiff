---
title: 'B0012: A fast crawl loses pages, and the comparison is wrong'
uid: 01a22177-7eb7-76f1-91a4-9224e167324b
alias: b0012
state: resolved
priority: p1
affects: cli
fixed_in: 'PR #12'
file_refs:
  - cli/src/crawl.rs
  - cli/tests/large_site.rs
related: [b0013, f0004]
---

# B0012: A fast crawl loses pages, and the comparison is wrong

**Status:** Resolved (2026-11-28, PR #12)
**Priority:** P1. The result of `webdiff site` is wrong, and only a warning
on stderr tells the user
**Affects:** `webdiff site` (f0004)
**Date:** 2026-11-28
**Found by:** the first runs of a benchmark on generated sites of 1,000
articles on loopback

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

On `main` at 9795b74, with generated sites of 1,000 articles each, 12 runs
of `webdiff site` gave this result 3 times:

```text
Warning: the crawl of http://127.0.0.1:9202/ lost 46 pages. The comparison is incomplete.
Compared 1021 pages of http://127.0.0.1:9201/ with 975 pages of http://127.0.0.1:9202/.
```

With a channel capacity of 1, each run lost hundreds of pages.

## Resolution

The CLI no longer uses the page channel. It collects each page with
`Website::with_on_should_crawl_callback_closure`. `spider` calls this
callback in the crawl task of each page. The call comes before the send to
the channel, and before the crawl follows the links of the page. The
callback copies the URL, the status, the redirect target, and the content
type into the inventory under a short mutex lock, and returns `true`. With no subscriber,
`spider` keeps no page for the channel. So there is no queue that can
overflow, and a fast crawl cannot lose a page.

A first fix limited the concurrency and took the channel guard of `spider`
(`subscribe_guard`). The code review of PR #12 showed that the guard does
not hold a crawl task after each page. `channel_send_page` only counts the
page. `ChannelGuard::lock` runs only between two crawl waves, for at most
250 ms. Under load, with 16 test processes at the same time, a capacity
test of that fix failed in 23 of 48 runs. The callback replaces the channel
and the guard.

Checks:

- `cli/tests/large_site.rs` crawls generated sites of 1,000 articles and
  checks the exact counts. A lost page changes them.
- 16 copies of the test binary at the same time, 3 rounds: 0 of 48 failed.
- The concurrency limit of b0013 stays. It does not prevent a lost page,
  but it lowers the load.
