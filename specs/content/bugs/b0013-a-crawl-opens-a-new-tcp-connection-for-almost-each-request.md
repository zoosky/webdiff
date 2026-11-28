---
title: 'B0013: A crawl opens a new TCP connection for almost each request'
uid: 01a22177-7ec0-74a0-9951-900e2738101c
alias: b0013
state: resolved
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

Without a limit, `spider` sends up to 144 requests at the same time on a
machine with 12 cores. Its HTTP client keeps at most 10 idle connections
for each host (`pool_max_idle_per_host(10)`). So after each request, most
connections close, and the next request opens a new one.

One run of `webdiff site` on two generated sites of 1,000 articles left
1,958 client sockets in `TIME_WAIT`: about one connection for each of the
2,042 requests. macOS has 16,384 ephemeral ports (49152 to 65535), and a
socket stays in `TIME_WAIT` for 30 seconds. After 8 runs in a row, each
new connection failed with "Can't assign requested address", also for
`curl`.

## Resolution

- The crawl of each site sends at most 16 requests at the same time
  (`crawl::CONCURRENCY`, with `Website::with_concurrency_limit`). So the
  connections return to the pool. One run on the same sites now opens 34
  connections.
- The fixture server gives each TCP connection an ID
  (`RecordedRequest::connection`), and `FixtureServer::connections` counts
  the connections.
- `the_crawl_reuses_its_connections` in `cli/tests/large_site.rs` allows
  at most 32 connections for each site. Without the concurrency limit, the
  test found 470 and 506 connections for 1,021 requests.
- f0008 adds an option for the concurrency. Until then, the limit of 16 is
  fixed.
