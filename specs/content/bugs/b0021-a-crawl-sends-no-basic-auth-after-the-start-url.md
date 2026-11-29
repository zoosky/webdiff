---
title: 'B0021: A crawl sends no Basic Auth after the start URL'
uid: 01a2264b-a00e-72b0-bc28-72b474449322
alias: b0021
state: resolved
priority: p2
affects: cli
fixed_in: 'PR #28'
file_refs:
  - cli/src/crawl/mod.rs
  - cli/src/crawl/credentials.rs
  - cli/src/guard/links.rs
  - fixture-server/sites/staging/about.html
  - fixture-server/sites/staging/team.html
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

The first fix of PR #28 gave each link the credentials in a link callback of
`spider`. Its review found that `spider` resolves a relative link against
the URL of its request. So a page had two forms in the visited set, and
`--exclude` and `--include` saw the wrong form. Also, the log of `--verbose`
showed the password.

The fix of PR #28 keeps the credentials out of the URLs of `spider`
(`cli/src/crawl/credentials.rs`):

- `spider` gets the start URL with no user name and no password.
- The client of the crawl sends the Basic Auth of the start URL with each
  request, as a default header. The header is sensitive, so no log shows it.
  The value has the decoded bytes of the user name and the password.
- The crawl stays on the origin of the start URL (`Guard::with_credentials`):
  - The guard refuses the links to an other scheme or port of the start
    host, as for an internal host.
  - The redirect policy refuses each redirect to an other origin. reqwest
    removes the header on such a redirect, but `spider` would then crawl
    the new host, and its requests would get the header again. A security
    review of the commit found this.
  - `--tld` with credentials is an error.
  - The redirect policy stops at a redirect to an other origin, so the
    redirect response is the page. Its `Location` makes it a page on an
    other host, as without credentials. A start URL that redirects to an
    other origin gives an error with advice.
- The sitemap reader of `--from-sitemap` has its own client, so its start
  URL keeps the credentials.

The staging fixture site has three pages, with relative links and absolute
paths. The tests:

- `cli/tests/page.rs`: a crawl of the staging site requests each page one
  time, and each request has an `Authorization` header. `--exclude` with a
  full URL applies to a relative link. The log of `--verbose` has no
  password, and `--tld` with credentials is an error.
- `cli/tests/site.rs`: the comparison of the staging site matches 3 pages.
- `cli/tests/crawl_controls.rs`: each request of `--from-sitemap` has Basic
  Auth.
- `cli/src/crawl/mod.rs` and `cli/src/guard/mod.rs`: a public start host
  with credentials follows no link to an other scheme, and no redirect to
  an other host.
- Mutation checks: without the header, with the credentials in the URL of
  `spider`, or without the flag of the guard, the tests fail.

The second review of PR #28 found two older bugs on the same path. PR #28
fixes them too:

- A `%` in `basic_auth` of the project file was decoded, so the server got
  an other password. The reader encodes `%` before it puts the credentials
  in the URL.
- A sitemap index behind Basic Auth gave HTTP 401 for its sitemaps. Each
  sitemap on the origin of the index gets the credentials of the index.

`cli/tests/basic_auth.rs` tests the redirects to an other origin, and
`cli/tests/crawl_controls.rs` tests the sitemap index.
