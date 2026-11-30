---
title: 'F0011: Check the links and assets of the new site'
alias: f0011
state: done
priority: p3
group: page_comparison
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs:
  - webdiff/src/site/links/
  - webdiff/src/crawl/page.rs
  - webdiff/src/site/links/external.rs
  - webdiff/src/site/json/links.rs
  - cli/tests/link_check.rs
related: [f0008]
uid: 01a21f0e-67c0-72d2-9f51-79f6d45eb2db
---

# F0011: Check the links and assets of the new site

**Status:** Done. Step 1 (the internal links and the assets) is in PR #54, and step 2 (`--check-external`) is in PR #55.
**Priority:** P3
**Dependencies:** f0004

## Problem

A new site often has links to the old host, to the staging host, or to pages
that do not exist. Assets (images, scripts, style sheets, PDF files) can be
missing, or an `https://` page can load them over `http://`.

## Proposal

- During the crawl of B, record each link and each asset URL, with the page
  where it occurs.
- Give each problem one result:

  | Result | Meaning |
  |--------|---------|
  | `broken` | 4xx or 5xx, or no response |
  | `to_old_host` | A link to the host of site A |
  | `to_staging` | A link to a configured staging host |
  | `mixed_content` | An `http://` asset on an `https://` page |
  | `redirected` | An internal link that goes through a redirect |

- Check external links only with `--check-external`, and with a lower rate
  limit, because these requests go to third parties.

## Decisions

The user decided on 2026-11-30:

- **Place.** The check is a part of `webdiff site`: a new result class
  `links` in the text, the JSON, and the HTML report. `to_old_host` needs the
  host of the old site, and the crawl of the new site runs there already.
- **Assets.** The check sends one `HEAD` request for each distinct asset URL
  on the new site (`GET` when `HEAD` gives 405 or 501), with the delay and
  the concurrency of the crawl. So `broken` covers the assets too.
- **fail-on.** `--fail-on links` counts `broken`, `to_old_host`,
  `to_staging`, and `mixed_content`. `redirected` is in the report as
  information only. `links` is not in the default `--fail-on missing`.
- **Steps.** Two pull requests:
  1. The internal links and the assets, with all five results and
     `--staging-host`.
  2. `--check-external`, with a lower rate for the requests to other hosts:
     one at a time for each host, and at least 1 s between two requests.

## Step 1: the internal links and the assets

- `site::links::References` (`webdiff/src/site/links/parse.rs`) reads the
  links (`a` and `area`) and the assets (`img`, `source`, `script`,
  `iframe`, `embed`, `video`, `audio`, `track`, `object`, `input`, and `link`
  with an asset `rel`, also `srcset`) of a page. It resolves them against the
  first `<base href>`, and keeps only `http` and `https` URLs.
- The crawl of the new site reads them in its one parse of each page
  (f0024), with `Crawler::with_links`. They are in `Crawl::references`.
- `site::links::check` (`webdiff/src/site/links/mod.rs`) gives the results:
  - The status of a link comes from the crawl. An asset, and a link in the
    scope of the crawl that the crawl did not request, get a `HEAD` request
    with the guarded client of the site (`fetch.rs`).
  - No request goes to an other host, and none that `robots.txt` or
    `--exclude` disallow. A link outside `--include` or `--depth`, or after
    the page limit, gets no request. These URLs count as `unchecked`.
  - The client follows no redirect itself. The check follows a redirect
    only on the origin of the new site, and only when the guard permits it.
    A redirect to an other origin, or one that the guard refuses, gives
    `redirected` with its target, and no request to it.
  - Each URL gets one result of each kind, with `kind: asset` when a page
    loads it as an asset. An asset gets its request also when the same URL
    is a link outside the scope of the crawl.
  - `srcset` follows the rules of the HTML standard, so a URL with a comma,
    for example a `data:` placeholder, stays one URL.
  - `to_old_host` compares the host with no port, and does not apply when
    the old site and the new site have the same host. The host of the new
    site is never a staging host.
- `--staging-host` (repeatable) and `site.staging_hosts` of the project file
  name the staging hosts. A port comes from the text of the value, and
  compares with the default port of the scheme of a URL. A value with a
  scheme, a path, or no host is an error before the crawl
  (`Error::StagingHost`).
- Fixture site B has each result on `/about.html`, outside its `main`
  element: a missing script, a redirected link, a link to a staging host,
  and an `http://` image. `cli/tests/link_check.rs` serves site B over HTTPS
  for the mixed content, and names site A `old.example` with `--resolve`.

## Step 2: the links and the assets on other hosts

- `--check-external` (and `site.check_external` of the project file), and
  `Check::with_external_check` in the library, request the URLs on other
  hosts (`webdiff/src/site/links/external.rs`).
- These requests go to third parties, so the check is polite:
  - One request at a time for each host, and at least 1 s
    (`EXTERNAL_INTERVAL`, or a longer `--delay`) from the end of a request
    to the start of the next one. A `GET` after a refused `HEAD` waits for
    its own turn. The hosts take turns. A host that answers 429 or 503
    gets no more requests.
  - No header, no cookie, and no Basic Auth of the site go to an other
    host. When the site has credentials, a URL or a redirect on the host of
    the new site (with an other scheme or port) or on a staging host gets
    no request.
  - The check of the certificates stays on, also with
    `--accept-invalid-certs`.
  - The guard of the crawl decides about each URL and each redirect. A URL
    that it refuses, or a host that resolves to an internal address, gets
    no request.
- A URL on an other host can only be `broken`. A redirect there is no
  result. A 401, 403, 429, or 503 status is no proof of a broken link. The
  JSON report counts the requests in `results.links.external`, and the URLs
  with no status in `results.links.external_unchecked`.
- A redirect loop is `broken`, on the new site and on an other host. The
  guard gives the reason `TOO_MANY_REDIRECTS`.
- A status of the crawl counts for a URL on an other host only when the
  crawl requested the URL itself, and the status is not 3xx.
- A loopback fixture server is an internal service for the guard, so the
  CLI test checks the refusals (`the_external_check_sends_no_request_that_the_guard_refuses`).
  The unit test of `external.rs` runs the requests with a client with no
  guard against two fixture sites, and checks the interval.

## Acceptance criteria

- [x] Each result class occurs in the fixture site B and is reported. Each
      result names its source page (step 1, `cli/tests/link_check.rs`).
- [x] Without `--check-external`, webdiff sends no request to an external
      host (`the_link_check_sends_no_request_to_an_other_host`). With it,
      the requests go through the guard, with the rate of step 2.
