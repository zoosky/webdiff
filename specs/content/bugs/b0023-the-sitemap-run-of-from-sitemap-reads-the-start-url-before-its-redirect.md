---
title: 'B0023: The sitemap run of from_sitemap reads the start URL before its redirect'
uid: 01a22995-6982-7558-94c1-337af25758a6
alias: b0023
state: open
priority: p3
affects: the crawl with --from-sitemap
fixed_in: ""
file_refs:
  - webdiff/src/crawl/from_sitemap.rs
related: [f0008, b0020]
---

# B0023: The sitemap run of from_sitemap reads the start URL before its redirect

**Status:** Open. Not reproduced yet
**Priority:** P3. It applies only to a start URL that redirects to an other
scheme or host, with `--from-sitemap`
**Affects:** the crawl with `--from-sitemap` (`Options::from_sitemap`)
**Date:** 2026-11-30
**Found by:** the review of PR #47 (b0020), from the source of `spider`
2.54.2

## Problem

The second run of `--from-sitemap` (`webdiff/src/crawl/from_sitemap.rs`)
is a chained crawl of `spider`: `set_extra_links`, `persist_links`, and
`crawl`. In that run, `spider` takes the host and the scheme of its links
from `setup_selectors()`, which reads `self.url`. The review says that this
is the start URL before its redirect. `spider` adapts the selectors to the
redirect target only for the first page of a crawl (`modify_selectors`).

When the start URL redirects to an other scheme, the sitemap run can then
store the links of its pages with the scheme of the start URL. These links
are not in the visited set, so `spider` requests them again.

## Expected failure

`webdiff site http://old.example/ ... --from-sitemap`, and `/` redirects to
`https://old.example/`:

1. The first run crawls the site over `https`.
2. The sitemap run requests `https://old.example/orphan.html`.
3. `spider` gives the links of that page the scheme `http`, so they are
   new, and it requests each page again over `http`. Each request is a
   redirect to `https`.

The inventory then has an extra `http` entry with a redirect for each page,
and the limit is used up sooner.

## Reproduction

Not done. The fixture servers serve `http` on loopback, and the guard of
the crawl refuses a redirect to an other scheme on loopback. A test needs a
start URL that redirects to an other host or scheme that the guard permits,
for example two host names of `--resolve` for the same fixture server.

## Fix

- Reproduce it first.
- Before the sitemap run, give `spider` the URL where the start page landed,
  for example with `set_url_only`, as `from_sitemap::landed` computes it.
  Or start the sitemap run only when the landed origin and the origin of
  the start URL are the same.
