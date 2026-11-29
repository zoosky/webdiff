---
title: 'B0016: The examples do not do what examples/README.md describes'
uid: 01a221e8-9a6c-74b6-9fc6-133394a1e8c0
alias: b0016
state: open
priority: p3
affects: examples
file_refs:
  - examples/example.rs
  - examples/crawl.rs
  - examples/README.md
related: [f0015, f0017]
---

# B0016: The examples do not do what examples/README.md describes

**Status:** Open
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
