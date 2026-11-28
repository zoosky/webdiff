---
title: 'F0004: Compare the page inventory of two sites'
alias: f0004
state: done
priority: critical
complexity: high
dependencies: [f0002, f0003]
acceptance: []
file_refs:
  - webdiff/src/inventory/
  - cli/src/crawl.rs
  - cli/src/site.rs
  - cli/src/options/sub_command.rs
  - cli/tests/site.rs
related: [f0005, f0006, f0007, b0003, b0006]
uid: 01a21f0e-67bd-7074-9437-b4568c0a94f5
---

# F0004: Compare the page inventory of two sites

**Status:** Done (2026-11-28, PR #10)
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

- [x] `webdiff site` against the fixture sites (f0002) reports each known
      missing page and each known new page, and no other.
- [x] A host change, a prefix rule, and a regular expression rule map URLs
      correctly. Unit tests cover the normalization and the mapping.
- [x] The crawls of A and B run concurrently.
- [x] The `website` command is removed or becomes an alias of `site`, and
      the CHANGELOG says so.

## Result

Delivered in PR #10 on 2026-11-28.

- The library has the module `webdiff::inventory`. It does no network I/O:
  - `Normalizer` gives each URL a comparison key. The `url` crate writes
    the scheme and the host in lower case and removes the default port.
    The normalizer removes the fragment and sorts the query parameters by
    name, with a stable sort. By default, `/blog/` and `/blog` have the
    same key (`TrailingSlash::Ignore`). `TrailingSlash::Keep` makes them
    different.
  - `MapRule` reads `FROM=TO`. The first `=` separates the two parts. A
    FROM that starts with `/` is a path prefix, and it matches at a segment
    boundary. A FROM that starts with `^` is a regular expression, and TO
    can use its capture groups. A rule changes only the path.
  - `UrlMapper` replaces the scheme, the host, and the port with those of
    the new site, and applies the first rule that matches.
  - `compare` gives the classes `matched`, `missing`, and `new`, sorted by
    URL. Only 2xx responses are pages. A 404 of a broken link is no page of
    either site.
  - A page of the new site counts with its requested URL and with its final
    URL. So a redirect on the new site from the expected URL to a page is a
    match, and the page that the redirect reaches is not new.
- `webdiff site <OLD> <NEW> [--map <RULE>]... [--strict-trailing-slash]`
  crawls the two sites with `tokio::join!` and prints one line for each
  missing page and each new page, and the counts. `webdiff::inventory`
  takes the spider pages through a `subscribe` channel (`cli/src/crawl.rs`).
  With the `headers` feature of `spider`, each page keeps its content type.
- Exit status 2 for an invalid argument, and for a site where the crawl
  finds no 2xx page, for example a closed port. Without this check, the
  other site would show each of its pages as missing or new. Missing pages
  and new pages do not change the exit status yet (f0006).
- The `website` command is removed (b0006). The CHANGELOG says so.
- The fixture server records the time of arrival of each request
  (`RecordedRequest::received`).
- Tests:
  - 28 unit tests of the normalization, the mapping rules, and the
    classes, and 7 `proptest` properties. A property found that the `url`
    crate resolves the dot segments `.` and `..`, so the path generator
    does not make them.
  - 7 CLI tests in `cli/tests/site.rs`: the known differences with a prefix
    rule and with a regular expression rule, the moved path without a rule,
    the two error paths, and an unreachable site.
  - The concurrency test gives each fixture response a delay of 150 ms, and
    checks that site-b received its first request before site-a received
    its last request. With the two crawls one after the other, the test
    fails.
- Not in this feature: the crawl of the new site finds only linked pages.
  A page that exists on the new site, but that no page links to, shows as
  missing. f0005 sends requests to the old URLs on the new host.
