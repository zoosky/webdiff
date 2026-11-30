---
title: 'B0025: Two crawl notices say 1 URLs'
uid: 01a22df1-a1f4-707d-bd4d-e7385ef719fc
alias: b0025
state: resolved
priority: p4
affects: two notices of the crawl, in the library and the CLI
fixed_in: 'PR #67'
file_refs:
  - webdiff/src/crawl/outcome.rs
  - webdiff/src/site/notice.rs
  - webdiff/src/site/text.rs
  - cli/tests/crawl_controls.rs
  - webdiff/tests/site.rs
related: [f0008, b0023]
---

# B0025: Two crawl notices say 1 URLs

**Status:** Resolved (2026-11-30, PR #67)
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

## Resolution

- `urls` gives `1 URL` or `N URLs`, and `them` gives `it` or `them`. The
  `#[error]` texts of `RobotsBlocked` and `SitemapOffOrigin` call both, so
  the pronoun agrees with the count too:
  - "robots.txt of ORIGIN disallows 1 URL that the crawl found, so the
    crawl did not request it".
  - "the crawl read 1 URL from the sitemap SITEMAP, but none on ORIGIN, so
    it does not use it". The old text "lists no URL on ORIGIN, so the crawl
    uses none of its 3 URLs" changed for each count. For a sitemap index,
    the count is of the URLs of the child sitemaps that the crawl read, so
    "read" is exact, and "lists" was not.
- Unit tests in `outcome.rs` check each notice with a count of 1 and of 2.
- Two tests expected the wrong text: `cli/tests/crawl_controls.rs`, and
  also `webdiff/tests/site.rs`, which the report did not name. Both expect
  the singular now.
- The review of PR #67 found the same defect in two notices of the site
  check. The note of the content pairs with no main element said "in 1 of
  1 compared page pairs ... Their text", in the notice, the text report,
  the HTML report, and the content diff page. The progress notice of the
  screenshots said "screenshots of 1 of 1 pages". `site::text::fallback`
  now gives the note, with "Its" for one pair, and the templates choose the
  word. Unit tests check both notices with 1 and with more.
