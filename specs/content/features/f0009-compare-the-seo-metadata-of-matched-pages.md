---
title: 'F0009: Compare the SEO metadata of matched pages'
alias: f0009
state: proposed
priority: high
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs: []
related: [f0010, f0006]
uid: 01a21f0e-67be-730d-b328-e93d96ae6c10
---

# F0009: Compare the SEO metadata of matched pages

**Status:** Proposed
**Priority:** P2
**Dependencies:** f0004

## Problem

A migration can keep every URL and still lose its search rankings. These
regressions occur frequently:

- A title or a meta description changes, or it is empty.
- A canonical link points to the staging host or to the old host.
- A `noindex` from staging stays on the live site.
- The `hreflang` links are missing.
- Structured data (JSON-LD) is gone.

## Proposal

- For each `matched` pair of f0004, fetch both pages and extract:
  - `<title>`, the meta description, and the meta robots value.
  - The canonical link and the `hreflang` links.
  - The first `<h1>`.
  - The Open Graph `og:title`, `og:description`, and `og:image`.
  - The `@type` values of the JSON-LD blocks.
- Compare each field. For each page and field, report `changed`,
  `missing_on_new`, or `new_on_new`.
- Report these problems on site B even with no site A:
  - A canonical link to a different host.
  - `noindex` on a page that A indexes.
  - The same title on more than one page.
- Compare `robots.txt` and the URL sets of `sitemap.xml` of both sites.
- Choose an HTML parser, for example `scraper` or `lol_html`, and record the
  reason here.

## Acceptance criteria

- [ ] Each known difference of these fields in the fixture sites is
      reported, and no other.
- [ ] A canonical link to the staging host is reported as an error.
- [ ] The report (f0006) has one section for each field.
