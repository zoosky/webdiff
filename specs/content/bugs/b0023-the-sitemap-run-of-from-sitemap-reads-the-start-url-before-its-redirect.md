---
title: 'B0023: The sitemap run of from_sitemap reads the start URL before its redirect'
uid: 01a22995-6982-7558-94c1-337af25758a6
alias: b0023
state: resolved
priority: p2
affects: the crawl with --from-sitemap
fixed_in: 'PR #51'
file_refs:
  - webdiff/src/crawl/from_sitemap.rs
related: [f0008, b0020]
---

# B0023: The sitemap run of from_sitemap reads the start URL before its redirect

**Status:** Resolved (2026-11-30, PR #51)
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

## Resolution

The review of PR #51 found that the first probe of b0023 was wrong. The
fixture server builds `{{origin}}` from the `Host` header of the request, so
its redirect from `localhost` went to `localhost` again. The host did not
change, and the probe showed no bug. A probe with a real change of host,
`to = "http://127.0.0.1:{{port}}/home.html"`, with `spider` 2.54.2 alone:

- After the first run, `get_url()` gives the start URL `localhost`, and
  `get_url_parsed()` gives the redirect target `127.0.0.1`.
- The first run requested the links of the redirect target on the landed
  host.
- The chained run requested the orphan page, but not its links `/b.html`
  and `{{origin}}/d.html`. They were lost, as the Problem section expects.

So `from_sitemap.rs:53` reads the sitemap from the landed origin, which is
correct. The chained run then loses the links of its pages.

The fix: `adopt_landed_url` in `webdiff/src/crawl/from_sitemap.rs` gives
`spider` the landed URL with `set_url_only` before the chained run, when
the landed origin is not the origin of the start URL. The base URL of
`spider` has no credentials (b0021), so the fix uses it as it is. A link
back to the start host is then out of the scope of the chained run. The
first run kept such a link, but the start host only redirects.

Tests, with `spider` alone, because the guard refuses a redirect to an
other loopback name:

- `a_chained_run_after_a_redirect_crawls_the_links_on_the_landed_host`
  crawls a start page that redirects from `localhost` to `127.0.0.1`. It
  checks the requests of the server. Without the fix, the chained run gets
  no link of the orphan page. With it, it gets both. When a release of
  `spider` fixes the chained run, the first check fails, and the fix can go.
- `the_landed_url_changes_only_after_a_redirect_to_an_other_origin`.

The case of an other scheme has no test: a fixture server serves one
scheme. The fix gives the chained run the scheme of the landed URL too.
