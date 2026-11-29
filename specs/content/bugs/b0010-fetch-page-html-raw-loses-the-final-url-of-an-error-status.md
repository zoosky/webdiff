---
title: 'B0010: fetch_page_html_raw loses the final URL of an error status'
uid: 01a21f6f-3ee0-71e8-acb5-0cba3ec65f0c
alias: b0010
state: resolved
priority: p2
fixed_in: 'PR #24'
affects: webdiff library
file_refs:
  - webdiff/src/utils/mod.rs
  - fixture-server/sites/site-b/_routes.toml
related: [b0008, b0009, f0005, f0015]
---

# B0010: fetch_page_html_raw loses the final URL of an error status

**Status:** Resolved (2026-11-28, PR #24)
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

## Resolution

`fetch_page_html_raw` calculates `final_url` before it reads the status,
so each status has it. site-b has a new route, `/moved-to-missing`, a 301
to `/missing.html`, which does not exist. `fixture-server/sites/README.md`
lists it.

Test: `reports_the_final_url_of_a_redirect_to_a_missing_page`
(`webdiff/tests/fetch.rs`). The status is 404, `final_url` is
`/missing.html`, and the server receives both requests.
