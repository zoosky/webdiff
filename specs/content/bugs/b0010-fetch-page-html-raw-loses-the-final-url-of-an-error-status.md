---
title: 'B0010: fetch_page_html_raw loses the final URL of an error status'
uid: 01a21f6f-3ee0-71e8-acb5-0cba3ec65f0c
alias: b0010
state: open
affects: webdiff library
file_refs:
  - webdiff/src/utils/mod.rs
related: [b0008, b0009, f0005, f0015]
---

# B0010: fetch_page_html_raw loses the final URL of an error status

**Status:** Open
**Priority:** P2. A migration check must show where an old URL goes, also
when the target page is missing
**Affects:** the public function `webdiff::utils::fetch_page_html_raw`
**Date:** 2026-11-28
**Found by:** `/code-review` of PR #9, then a run against the fixture
server

## Problem

`fetch_page_html_raw` (`webdiff/src/utils/mod.rs:21`) sets `final_url` only
in the branch for a success status. The branch for any other status
(`mod.rs:51`) keeps only `status_code`. When reqwest follows redirects to a
page with a 4xx or 5xx status, the caller cannot see where the redirects
went.

This is the frequent migration error that f0005 must find: an old URL
redirects with 301 to a page that does not exist.

## Reproduction

A fixture site with this `_routes.toml`, and no `/missing` page:

```toml
[[redirect]]
from = "/old"
to = "/missing"
status = 301
```

Fetch `/old`. Result: the request log shows `["/old", "/missing"]`, so the
redirect occurred. But the result has `status_code` 404 and
`final_url` `None`. `error_for_status` is `None` too (see b0008).

## Fix

- Calculate `final_url` before the status match, and set it for each
  status.
- Add a test with a redirect to a missing page. site-b has no such route
  yet, so the test adds one to the route table, and updates
  `fixture-server/sites/README.md`.
