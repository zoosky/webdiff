---
title: 'F0022: Mark the pages that robots.txt disallows in the report'
uid: 01a2264b-a017-7498-870c-01275247f52e
alias: f0022
state: done
priority: p3
group: migration_check
complexity: low
dependencies: [f0008]
acceptance: []
file_refs:
  - webdiff/src/crawl/robots.rs
  - webdiff/src/site/disallowed.rs
  - webdiff/src/site/json.rs
  - webdiff/src/site/text.rs
  - webdiff/src/site/templates/report.html.j2
  - cli/tests/robots_report.rs
related: [f0006, f0008]
---

# F0022: Mark the pages that robots.txt disallows in the report

**Status:** Done (PR #53)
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

## Decision

The user decided on 2026-11-30: a marked page still counts for
`--fail-on`. The crawl did not request the page, so the check cannot say
that the page exists. The mark tells the user why the page is missing or
new, and `--ignore-robots` lets the crawl request it on a site that the user
operates.

## Implementation

- `Crawl::robots_disallowed` (`webdiff/src/crawl/robots.rs`) has the URLs
  that `robots.txt` disallowed: the crawl found a link to each one and did
  not request it. They are sorted, each one time, with no credentials. A
  crawl with `--ignore-robots` has none.
- `site::Disallowed` (`webdiff/src/site/disallowed.rs`) connects them to the
  comparison, with the mapping rules and the normalizer of the inventory
  comparison:
  - A missing page whose expected URL the crawl of the new site did not
    request, and that `robots.txt` of the new site disallows.
  - A new page with a URL on the old site that `robots.txt` of the old site
    disallows. The disallowed links of the old site map to the new site.
- The rules of each `robots.txt` (from f0023) mark a page too, also when
  the crawl found no link to it, for example a page below a disallowed
  directory. For a new page, the rules apply to the same path on the old
  site, and to the old path of each prefix rule (`MapRule::reverse`). The
  mapper confirms each such candidate. The rules count only for a crawl
  that respects `robots.txt`.
- The text report gives the reason "robots.txt of the new site disallows
  it" for a missing page, and "robots.txt of the old site disallows <old
  URL>" for a new page. The HTML report has the same marks, and a note with
  the count of each site.
- The JSON report has `robots_disallowed` on each missing page and each new
  page, `old` on each new page, and `robots_disallowed` (a count) on each
  site. The schema version stays 1.
- f0023 already counts a disallow rule of the new site as an SEO problem
  (`robots_disallow`). f0022 explains the effect of the rule on the
  inventory comparison.

## Acceptance criteria

- [x] A fixture site pair with different `robots.txt` files gives a report
      that names `robots.txt` for each concerned page
      (`cli/tests/robots_report.rs`: the text, the JSON, and the HTML
      report).
- [x] The JSON report has the count of disallowed URLs of each site.
