---
title: 'F0022: Mark the pages that robots.txt disallows in the report'
uid: 01a2264b-a017-7498-870c-01275247f52e
alias: f0022
state: proposed
priority: low
complexity: low
dependencies: [f0008]
acceptance: []
file_refs:
  - webdiff/src/crawl/robots.rs
  - cli/src/site.rs
related: [f0006, f0008]
---

# F0022: Mark the pages that robots.txt disallows in the report

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0008 (the respect for `robots.txt`)

## Problem

Since f0008, the crawl respects `robots.txt` by default. The two sites of a
migration often have different `robots.txt` files, for example a staging
site that disallows a part of the site. Then a page that only one site
disallows is in only one crawl, and the report shows it as missing or new.
With the default `--fail-on missing`, the check fails, although the page can
exist on the new site.

f0008 gives a message on stderr with the number of disallowed URLs of each
crawl (`webdiff/src/crawl/robots.rs`), but the report does not say which pages
are concerned. The review of PR #27 found this.

## Proposal

- Keep the URLs that `robots.txt` disallows in each crawl. The callback of
  `spider` (`with_on_link_blocked_callback`) gives them.
- In `webdiff site`, give a missing page whose expected URL the new site
  disallows its own reason, for example "(robots.txt of the new site
  disallows it)". Give a new page that the old site disallows the same kind
  of reason.
- Add the number of disallowed URLs of each site to the JSON report, for
  example `sites.new.robots_disallowed`. The schema version stays 1, because
  the field is new.
- Decide with the user if a disallowed page counts for `--fail-on`.

## Acceptance criteria

- [ ] A fixture site pair with different `robots.txt` files gives a report
      that names `robots.txt` for each concerned page.
- [ ] The JSON report has the count of disallowed URLs of each site.
