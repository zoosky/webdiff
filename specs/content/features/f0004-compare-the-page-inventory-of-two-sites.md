---
title: 'F0004: Compare the page inventory of two sites'
alias: f0004
state: proposed
priority: critical
complexity: high
dependencies: [f0002, f0003]
acceptance: []
file_refs:
  - webdiff/src/
  - cli/src/options/sub_command.rs
  - cli/src/main.rs
related: [f0005, f0006, f0007, b0003, b0006]
uid: 01a21f0e-67bd-7074-9437-b4568c0a94f5
---

# F0004: Compare the page inventory of two sites

**Status:** Proposed
**Priority:** P1. This is the central check of the product
**Dependencies:** f0002, f0003

## Problem

The central question of a migration is: "Does each page of the old site
exist on the new site?" webdiff cannot answer it. The `website` command
crawls one site and discards the result (b0006). The `page` command ignores
its second URL.

A plain comparison of two URL lists is not sufficient. A migration often
changes the host (`www.old.example` to `www.new.example`) and some paths
(`/de/produkte/` to `/de/products/`). The tool must map each old URL to the
URL where its page is expected on the new site.

## Proposal

1. Crawl site A and site B concurrently, with the same crawl settings. For
   each URL, record the final status code, the redirect target, and the
   content type.
2. Normalize each URL before the comparison:
   - Use lower case for the scheme and the host.
   - Remove the default port and the fragment.
   - Sort the query parameters.
   - Apply the trailing-slash rule of the site.
3. Map each URL of A to an expected URL on B:
   1. Replace the host.
   2. Apply the mapping rules in order. A rule is a path prefix
      (`/de/produkte/` to `/de/products/`) or a regular expression with
      capture groups.
4. Put each URL into one class:
   - `matched`: the mapped URL exists on B with a 2xx status.
   - `missing`: the mapped URL is not on B, or it returns 4xx or 5xx.
   - `new`: a URL on B that no URL of A maps to.
5. Add the command `webdiff site <OLD> <NEW> [--map <RULE>]...`. It prints a
   console summary. f0006 adds the JSON report and the exit codes.

## Out of scope

- The content of matched pages (f0010) and their metadata (f0009).
- Redirects on the old host after the cutover (f0005).
- Saved crawls (f0013).

## Acceptance criteria

- [ ] `webdiff site` against the fixture sites (f0002) reports each known
      missing page and each known new page, and no other.
- [ ] A host change, a prefix rule, and a regular expression rule map URLs
      correctly. Unit tests cover the normalization and the mapping.
- [ ] The crawls of A and B run concurrently.
- [ ] The `website` command is removed or becomes an alias of `site`, and
      the CHANGELOG says so.
