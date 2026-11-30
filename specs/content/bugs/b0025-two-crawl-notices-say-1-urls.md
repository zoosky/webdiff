---
title: 'B0025: Two crawl notices say 1 URLs'
uid: 01a22df1-a1f4-707d-bd4d-e7385ef719fc
alias: b0025
state: open
priority: p4
affects: two notices of the crawl, in the library and the CLI
fixed_in: ""
file_refs:
  - webdiff/src/crawl/outcome.rs
  - cli/tests/crawl_controls.rs
related: [f0008, b0023]
---

# B0025: Two crawl notices say 1 URLs

**Status:** Open
**Priority:** P4. The text is wrong only for a count of 1, and the meaning
stays clear.
**Affects:** two variants of `crawl::Notice`, in the library and in each
command that crawls
**Date:** 2026-11-30
**Found by:** a trial of the release 0.2.0 (the Homebrew binary) on the
fixture sites

## Problem

The `#[error]` texts of two variants of `Notice`
(`webdiff/src/crawl/outcome.rs:157`) have the plural "URLs" for each
count:

- `RobotsBlocked` (`webdiff/src/crawl/outcome.rs:177`): "robots.txt of
  ORIGIN disallows 1 URLs that the crawl found, so the crawl did not
  request them".
- `SitemapOffOrigin` (`webdiff/src/crawl/outcome.rs:196`): "the sitemap
  SITEMAP lists no URL on ORIGIN, so the crawl uses none of its 1 URLs".

The other texts with a count give the singular for 1. Examples are `urls`
(`webdiff/src/site/links/text.rs:72`) and `pages`
(`cli/src/site/mod.rs:271`). The CLI test
`cli/tests/crawl_controls.rs:503` expects the wrong text "disallows 1
URLs".

## Reproduction

The `robots.txt` of the fixture sites `site-a` and `site-b` disallows
`/private/`, and one link of each site goes there:

```bash
cargo run -p webdiff-fixture-server -- --site site-a --port 9121 &
cargo run -p webdiff-fixture-server -- --site site-b --port 9122 &

webdiff site http://127.0.0.1:9121/ http://127.0.0.1:9122/
# webdiff: robots.txt of http://127.0.0.1:9121 disallows 1 URLs that the crawl found, ...
```

## Fix

- Give the two `#[error]` texts a helper that gives "1 URL" or "N URLs".
  An additional format argument of `thiserror` can call it.
- Change the expected text of `cli/tests/crawl_controls.rs:503` to
  "disallows 1 URL".
- Add a unit test for each notice, with a count of 1 and of 2.
