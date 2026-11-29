---
title: 'B0016: The examples do not do what examples/README.md describes'
uid: 01a221e8-9a6c-74b6-9fc6-133394a1e8c0
alias: b0016
state: resolved
priority: p3
affects: examples
fixed_in: 'PR #39'
file_refs:
  - examples/crawl.rs
  - examples/site.rs
  - examples/README.md
  - examples/tests/examples.rs
related: [f0015, f0017]
---

# B0016: The examples do not do what examples/README.md describes

**Status:** Resolved (2026-11-29, PR #39)
**Priority:** P3. An example is the first code that a new user reads
**Affects:** the package `webdiff_examples`
**Date:** 2026-11-28
**Found by:** the project review of 2026-11-28
(`specs/content/input/2026-11-28-project-review.md`), checked on `main` at
90a43ec

## Problem

- `examples/README.md` calls `example` a "Simple concurrent run".
  `examples/example.rs` only prints "Hello, world!".
- `examples/crawl.rs` crawls a site with the defaults of `spider`. It sets
  no delay and no concurrency limit. It has none of the settings of the
  CLI: the limit of 16 requests at the same time (b0013), and the redirect
  policy (b0011). It writes
  the links into a file in the current directory, named after the URL
  (`.gitignore` ignores `/http_*.txt` and `/https_*.txt`). The README does
  not say so.
- No example uses the library `webdiff`. f0015 asks for an example that
  runs a site comparison through the library in less than 30 lines.

## Reproduction

```bash
cargo run --example example   # prints "Hello, world!"
```

## Fix

- Remove `example.rs`, or replace it with an example of
  `webdiff::inventory`: two `Inventory` values and `compare`, with no
  network.
- In `crawl.rs`, set a delay and a concurrency limit, or remove it when
  f0015 gives the library a crawl.
- Make `examples/README.md` describe each example, the output file of
  `crawl`, and the rule to crawl only sites that you may test.

## Resolution

Step 4 of f0015 (PR #39) fixed each part of the problem:

- `examples/example.rs` is gone. It printed only "Hello, world!".
- `examples/crawl.rs` crawls through `webdiff::crawl`. So it has the settings
  of the CLI: the limit of 16 requests at the same time (b0013), the guard
  (b0011), and the respect for `robots.txt`. A crawl that finds no page is an
  error. The name of its output file starts with `http_` or `https_`, so
  `.gitignore` ignores it, and the name has no password.
- `examples/site.rs` runs a site comparison through `webdiff::site` in 29
  lines, as f0015 asks.
- `examples/README.md` describes each example, the output file of `crawl`,
  the exit statuses, and the rule to crawl only sites that you may test.
- `examples/tests/examples.rs` runs both examples against the fixture sites.

PR #39 did not update this record. The pull request of this record moves
the rule about the sites to the top of `examples/README.md`, so it applies
to both examples.
