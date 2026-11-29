---
title: 'B0023: The sitemap run of from_sitemap reads the start URL before its redirect'
uid: 01a22995-6982-7558-94c1-337af25758a6
alias: b0023
state: open
priority: p2
affects: the crawl with --from-sitemap
fixed_in: ""
file_refs:
  - webdiff/src/crawl/from_sitemap.rs
related: [f0008, b0020]
---

# B0023: The sitemap run of from_sitemap reads the start URL before its redirect

**Status:** Open. Not reproduced yet
**Priority:** P2. The trigger is usual in a migration check: a start URL
with `http://` or the bare domain that redirects to `https://` or `www.`.
The inventory is then wrong. The workaround: give the landed URL as the
start URL.
**Affects:** the crawl with `--from-sitemap` (`Options::from_sitemap`)
**Date:** 2026-11-30
**Found by:** the review of PR #47 (b0020), from the source of `spider`
2.54.2

## Problem

The second run of `--from-sitemap` is a chained crawl of `spider`
(`webdiff/src/crawl/from_sitemap.rs:93`): `set_extra_links`,
`persist_links`, and `crawl`. In that run, `spider` takes the host and the
scheme of its links from `setup_selectors()`, which reads `Website::url`.

`Website::url` is the start URL before its redirect. For the first page,
`spider` adapts the selectors to the redirect target with
`modify_selectors` (`spider/src/utils/mod.rs:9826`). But the caller
(`spider/src/page.rs:4954`) gives it a local copy of the URL. So
`domain_parsed` moves to the redirect target, and `Website::url` keeps the
start URL. `from_sitemap.rs:53` reads the landed base from
`get_url_parsed()`, so the sitemap itself comes from the right origin.

So the sitemap run uses the scope and the scheme of the start URL:

- **An other scheme.** The run gives the links of its pages the scheme of
  the start URL. These links are not in the visited set, so `spider`
  requests them again.
- **An other host.** The run refuses each link on the landed host, because
  the host is not the host of the start URL. The first run also kept the
  links back to the start host (`base.2` of `modify_selectors`), and
  `setup_selectors` leaves `base.2` empty.

## Expected failure

With an other scheme: `webdiff site http://old.example/ ... --from-sitemap`,
and `/` redirects to `https://old.example/`.

1. The first run crawls the site over `https`.
2. The sitemap run requests `https://old.example/orphan.html`.
3. `spider` gives the links of that page the scheme `http`, and requests
   each page again over `http`. Each request is a redirect to `https`.

The inventory has an extra `http` entry for each page, and the crawl
reaches the limit sooner.

With an other host: `/` redirects to `https://www.old.example/`, the case
of the doc comment of `from_sitemap::crawl`.

1. The sitemap run requests `https://www.old.example/orphan.html`.
2. `spider` refuses each link of that page, because its host is not
   `old.example`.

A page that only an orphan page links to is not in the inventory. The
comparison then reports it as missing.

## Reproduction

Not done. No fixture path is known yet:

- A redirect to an other scheme on loopback goes to an other port too. A
  fixture server can serve HTTPS (`Options { tls: true, .. }`), but on its
  own port. The guard refuses each other port of an internal start host.
- Two host names of `--resolve` for one fixture server do not help. The
  guard refuses each host other than the start host that resolves to an
  internal address.

A test of `spider` alone, with no guard, can show the cause. The start URL
`http://localhost:PORT/` redirects to `http://127.0.0.1:PORT/` on the same
fixture server. After the first run, `setup_selectors()` still gives the
host `localhost:PORT`.

## Fix

- Reproduce the problem first, for both cases.
- Before the sitemap run, give `spider` the landed URL with
  `Website::set_url_only`. Do it only when the landed origin is not the
  origin of the start URL.
- Use `website.get_url_parsed()` as it is. Do not use
  `from_sitemap::landed`: it adds the credentials of the start URL, and the
  URL of `spider` must have none (b0021).
- `setup_selectors` then has no prior host in `base.2`, so a link back to
  the start host is out of the scope of the run. Keep that link, as the
  first run does, or record the difference.
- Add a test for each case: the scheme, and the host.
