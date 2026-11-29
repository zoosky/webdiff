---
title: 'B0021: A crawl sends no Basic Auth after the start URL'
uid: 01a2264b-a00e-72b0-bc28-72b474449322
alias: b0021
state: resolved
affects: cli
fixed_in: 'PR #28'
file_refs:
  - cli/src/crawl/mod.rs
  - cli/src/crawl/credentials.rs
  - fixture-server/sites/staging/about.html
related: [f0007, f0008, b0011]
---

# B0021: A crawl sends no Basic Auth after the start URL

**Status:** Resolved (2026-11-29, PR #28)
**Priority:** P2. A staging site behind Basic Auth is a usual target of a
migration check, and the crawl of such a site gets HTTP 401 for each page
after the start URL.
**Affects:** the crawl of `webdiff site`, `webdiff page`, and the crawl
source of `webdiff redirects`
**Date:** 2026-11-29
**Found by:** the review of PR #27 (f0008, `--from-sitemap`)

## Problem

A start URL with credentials, for example
`https://review:secret@staging.example/`, or `basic_auth` of the project
file (f0007), gives Basic Auth only to some requests. A crawl of a temporary
fixture site behind Basic Auth on 2026-11-29 sent these requests:

| Request | `Authorization` header |
|---------|------------------------|
| `/robots.txt` | yes |
| `/` (the start URL) | yes |
| `/linked.html` (a link of the start page) | no |

`spider` 2.54.2 removes the credentials from the links that it finds on a
page. reqwest sends Basic Auth only for a URL with credentials. So each page
after the start URL gets HTTP 401, and the crawl follows none of its links.
The f0008 plan says that a URL with credentials gives Basic Auth, and that
`--basic-auth` is not necessary. For the crawl, that is not true.

`--from-sitemap` (PR #27) gives the credentials to the URLs of the sitemap,
so these requests have Basic Auth. The links of their pages have none.

## Fix

- Give each link on the origin of the start URL the credentials of the
  start URL, for example with the link callback of `spider`
  (`with_on_link_find_callback`). A link to an other origin gets none, so
  the credentials do not leave the start host.
- Check that the reports hide the password of each page, as `shown` does
  for the start URL, and that the comparison maps the URLs with
  credentials.
- Test: a crawl of a fixture site behind Basic Auth requests each page with
  `Authorization`, and finds each page with HTTP 200.

## Resolution

`cli/src/crawl/credentials.rs` gives `spider` a link callback
(`with_on_link_find_callback`). `spider` calls it in the task of each
request, after its checks. The callback gives each link on the origin of the
start URL the credentials of the start URL. So the visited URLs keep the form
with no credentials, and each request gets Basic Auth. A link to an other
origin, also an other scheme or port of the start host, gets none.

The staging fixture site has a second page, `/about.html`, so a test sees
the requests after the start URL:

- `cli/tests/site.rs`: each request of a crawl of the staging site has an
  `Authorization` header, and the comparison matches 2 pages.
- `cli/tests/crawl_controls.rs`: the same for `--from-sitemap`.
- Without the callback, the three tests fail.
