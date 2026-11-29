---
title: 'B0013: A crawl opens a new TCP connection for almost each request'
uid: 01a22177-7ec0-74a0-9951-900e2738101c
alias: b0013
state: resolved
priority: p2
affects: cli
fixed_in: 'PR #12'
file_refs:
  - cli/src/crawl.rs
  - cli/tests/large_site.rs
  - fixture-server/src/lib.rs
related: [b0005, b0012, f0008]
---

# B0013: A crawl opens a new TCP connection for almost each request

**Status:** Resolved (2026-11-28, PR #12)
**Priority:** P2. Each request costs a TCP handshake on the target site,
and repeated runs can exhaust the local ports
**Affects:** `webdiff site` and `webdiff page`
**Date:** 2026-11-28
**Found by:** the first runs of a benchmark on generated sites of 1,000
articles

## Problem

Without a limit, the crawl of `spider` opened a new TCP connection for
almost each request. One run of `webdiff site` on two generated sites of
1,000 articles left 1,958 client sockets in `TIME_WAIT`. That is about one
connection for each of the 2,042 requests.

macOS has 16,384 ephemeral ports (49152 to 65535). A socket stays in
`TIME_WAIT` for 30 seconds. After 8 runs in a row, each new connection
failed with "Can't assign requested address", also for `curl`.

The cause in `spider` or in its HTTP client is not known. A first version
of this report named `pool_max_idle_per_host(10)`, but that setting belongs
to the remote cache client of `spider`, not to the crawl client. The
measurements below show the effect of the limit.

## Resolution

- The crawl of each site sends at most 16 requests at the same time
  (`crawl::CONCURRENCY`, with `Website::with_concurrency_limit`).
- The fixture server counts each TCP connection that it accepts
  (`FixtureServer::connections`). The count includes the connections that
  close with no request. Each request also has the ID of its connection
  (`RecordedRequest::connection`).
- Measured on the generated sites of 1,000 articles. The accepted
  connections of the old site and of the new site:

  | Limit | Pages crawled | Connections |
  |-------|---------------|-------------|
  | none | 1,021 | 1,000 and 905. Only 731 and 786 of them sent a request |
  | 64 | 1,021 | 72 and 69 |
  | 16 | 1,021 | 16 and 17 |
  | 4 | 1,021 | 4 and 4 |
  | 1 | 22 | 1 and 1 |

  With a limit of 1, `spider` 2.54.2 crawled only 22 of the 1,021 pages.
  f0008 must handle this value.
- `the_crawl_reuses_its_connections` in `cli/tests/large_site.rs` allows
  at most 32 connections for each site. Without the concurrency limit, the
  test found 470 and 506 connections for 1,021 requests.
- f0008 adds an option for the concurrency. Until then, the limit of 16 is
  fixed.
