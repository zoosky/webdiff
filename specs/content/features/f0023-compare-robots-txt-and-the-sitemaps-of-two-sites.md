---
title: 'F0023: Compare robots.txt and the sitemaps of two sites'
uid: 01a22763-d5e6-7580-8d8f-770101620785
alias: f0023
state: done
priority: p2
group: page_comparison
complexity: low
dependencies: [f0009]
acceptance: []
file_refs:
  - webdiff/src/seo/robots.rs
  - cli/src/site/files.rs
  - cli/src/sitemap.rs
  - cli/tests/seo.rs
related: [f0009, f0022]
---

# F0023: Compare robots.txt and the sitemaps of two sites

**Status:** Done (2026-11-29, PR #33)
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

## Design

- `webdiff::seo::robots` reads a `robots.txt` file as RFC 9309 defines it:
  the groups of the product token of the user agent, else of `*`. The
  longest pattern wins, and `Allow` wins on the same length, with `*` and
  `$`.
- Each site gives its files with its own options (f0008), through the
  guarded client of the sitemap reader. A 4xx `robots.txt` allows each
  path. A file that cannot be read gives a message, and its comparison has
  no effect.
- The comparison of `robots.txt` evaluates each page of the old site: the
  old URL against the old file, and the mapped URL against the new file.
  The problems are grouped by the rule of the new file.
- `sitemap_broken` counts only a URL that the crawl found. The crawl can
  stop at its limit, so a URL that it did not reach is no problem.

The review of PR #33 gave these rules:

- The page of `sitemap_missing` is the URL on the new site, and its detail
  is the old URL. So each check sorts by a URL of the new site.
- A sitemap that lists no URL on the origin of its crawl gives no
  comparison. An old URL with an error status on the old site does not
  count, and an old URL that redirects counts with its target.
- A new site with no sitemap (4xx) gives `no_sitemap` when the old site has
  one. A `robots.txt` with a 5xx status disallows each path (RFC 9309).
- The parser removes a BOM, takes CR as a line end, matches the product
  token of a `User-agent` value, and compares a rule and a path in one
  percent-encoding.

## Acceptance criteria

- [x] A `Disallow: /` of the new site only is reported (with
      `--ignore-robots`, else the crawl of the new site cannot start).
- [x] A page of the old sitemap that the new sitemap does not list is
      reported (`/team.html` of the fixture sites).
