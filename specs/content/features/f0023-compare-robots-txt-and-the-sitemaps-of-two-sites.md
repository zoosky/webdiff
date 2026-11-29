---
title: 'F0023: Compare robots.txt and the sitemaps of two sites'
uid: 01a22763-d5e6-7580-8d8f-770101620785
alias: f0023
state: proposed
priority: medium
complexity: low
dependencies: [f0009]
acceptance: []
file_refs: []
related: [f0009, f0022]
---

# F0023: Compare robots.txt and the sitemaps of two sites

**Status:** Proposed
**Priority:** P2
**Dependencies:** f0009 (the SEO metadata of matched pages)

## Problem

A migration can block search engines on the new site with a `robots.txt`
that stays from staging, or lose pages from its sitemap. f0009 proposed to
compare `robots.txt` and the URL sets of `sitemap.xml` of both sites. The
user decided on 2026-11-29 to build the fields of each page first (f0009),
and to give this comparison its own feature.

## Proposal

- Read `robots.txt` of both sites, and compare the rules for the user agent
  of webdiff and for `*`. Report a rule of the new site that disallows a
  path that the old site allows, for example `Disallow: /`.
- Read the sitemaps of both sites (the sitemap reader of f0005 and f0008),
  map the old URLs to the new site, and report:
  - An old URL of the sitemap whose page is not in the sitemap of the new
    site.
  - A URL of the new sitemap that gives no 2xx status in the crawl.
- Add the results to the `seo` section of the report of `webdiff site`, and
  to the class `seo` of `--fail-on`.

## Acceptance criteria

- [ ] A `Disallow: /` of the new site only is reported.
- [ ] A page of the old sitemap that the new sitemap does not list is
      reported.
