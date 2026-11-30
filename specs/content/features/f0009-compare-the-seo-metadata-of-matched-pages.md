---
title: 'F0009: Compare the SEO metadata of matched pages'
alias: f0009
state: done
priority: p2
group: page_comparison
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs:
  - webdiff/src/seo.rs
  - cli/src/site/seo.rs
  - cli/src/report.rs
  - cli/tests/seo.rs
  - fixture-server/sites/README.md
related: [f0010, f0006]
uid: 01a21f0e-67be-730d-b328-e93d96ae6c10
---

# F0009: Compare the SEO metadata of matched pages

**Status:** Done (2026-11-29, PR #32)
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

## Decisions

The user decided these points on 2026-11-29:

- **Where:** `webdiff site` checks the metadata by default. The crawl reads
  the fields from the HTML of each page, so the check sends no extra
  request. The report has a section `seo`.
- **Exit status:** a new class `seo` of `--fail-on`, not in the default.
  `--fail-on missing,seo` fails a CI job on an SEO difference.
- **Scope:** the fields of each page pair, and the checks of the new site.
  The checks find these problems:
  - A canonical link to an other host.
  - A `noindex` that the old page does not have.
  - The same title on more than one page.

  The comparison of `robots.txt` and `sitemap.xml` is f0023.

The HTML parser is `lol_html`. `spider` depends on it already, so it adds no
crate to `Cargo.lock`, and it reads a page as a stream with CSS selectors.
`scraper` would add `html5ever` and its dependencies. The library has the
check as the module `webdiff::seo`, behind the Cargo feature `seo`, so the
default build of the library stays small (AGENTS.md, feature gating).

A URL field (the canonical link, the `hreflang` links, and `og:image`) of
an old page is compared after the mapping of the old URLs to the new site.
So a canonical link to the page itself is no difference.

## Acceptance criteria

- [x] Each known difference of these fields in the fixture sites is
      reported, and no other (`cli/tests/seo.rs`).
- [x] A canonical link to the staging host is reported as an error: a
      canonical link to an other host is the check `canonical_other_host`.
- [x] The report (f0006) has one section for each field
      (`results.seo.<field>`, also an empty list).
