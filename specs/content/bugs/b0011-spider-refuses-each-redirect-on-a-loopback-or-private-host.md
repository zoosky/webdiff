---
title: 'B0011: spider refuses each redirect on a loopback or private host'
uid: 01a22122-5c8c-76a7-b5f4-8b27e947e485
alias: b0011
state: resolved
priority: p2
fixed_in: 'PR #17'
affects: cli
file_refs:
  - cli/src/crawl.rs
related: [f0004, f0005, f0008]
---

# B0011: spider refuses each redirect on a loopback or private host

**Status:** Resolved (2026-11-28, PR #17)
**Priority:** P2. A staging site on an internal address loses each page
behind a redirect, and the fixture tests cannot test a redirect
**Affects:** `webdiff site` and `webdiff page`, which crawl with `spider`
**Date:** 2026-11-28
**Found by:** the code review of PR #10 (f0004), then a manual run on the
branch `feature/f0004-site-inventory`

## Problem

The default redirect policy of `spider` 2.53.6 is `RedirectPolicy::Loose`.
It screens each redirect hop with `Website::is_ssrf_redirect`
(`spider/src/website.rs:2834`). That function refuses a redirect to:

- `localhost`, a loopback address, or an unspecified address.
- A private address (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`) or a
  unique local IPv6 address.
- A link-local address and the cloud metadata hosts.

The check also refuses a redirect inside the same host. A crawl of
`http://127.0.0.1:9102/` cannot follow `/de/produkte/` to `/de/products/`
on the same server.

webdiff checks staging sites before a cutover, and these sites are often on
an internal address or on `localhost`. Each redirect on such a site gives a
request error, so the page is not in the inventory. The fixture server runs
on `127.0.0.1`, so no test of webdiff can follow a redirect with `spider`.

## Reproduction

```bash
cargo run -p webdiff-fixture-server -- --site site-a --port 9101 &
cargo run -p webdiff-fixture-server -- --site site-b --port 9102 &
# /de/produkte/ on site-b gives 301 to /de/products/ on the same server.
webdiff site http://127.0.0.1:9101/ http://127.0.0.1:9102/de/produkte/
echo $?
```

Result:

```text
The crawl of http://127.0.0.1:9102/de/produkte/ found no page: error following redirect for url (http://127.0.0.1:9102/de/produkte/). Make sure that the URL is correct and that the site is available.
2
```

## Fix

- Set a redirect policy on the `Website` in `crawl::website` that follows a
  redirect on the host of the crawl, also when that host is internal. Check
  the `Strict` policy and `with_redirect_policy` of `spider` first.
- Keep the SSRF screen for a redirect to an other internal host, or make it
  an option of f0008 (for example `--allow-internal-redirects`).
- Add a CLI test against the fixture server with a redirect on the same
  host: a start URL that redirects, and a link that redirects.

## Resolution

`spider` has no setting for an other redirect policy: `Loose` and `Strict`
both refuse each internal redirect. But `Website::set_http_client` takes a
client, and the setup of `spider` uses it.

- `crawl::website` builds the client with the builder of `spider`
  (`configure_http_client_builder`), so it keeps the headers, the pool, and
  the timeouts of `spider`. Then it sets the redirect policy of webdiff, and
  gives the client to `spider`.
- The policy (`redirect_decision` in `cli/src/crawl.rs`):
  - It follows a redirect on the host and the port of the crawl, also when
    the host is internal. The user decided that an other port is an other
    site, because an old site and a new site can run on one host. So a
    redirect from `http` to `https` on an internal host leaves the site.
  - It refuses a redirect to an other internal site or service. The check
    covers more than the check of `spider`:
    - The loopback, private, link-local, unspecified, shared
      (100.64.0.0/10), benchmark, documentation, reserved, and multicast
      ranges.
    - IPv4 addresses inside IPv6: IPv4-mapped, IPv4-compatible, NAT64
      (also the local-use prefix), and 6to4.
    - `localhost`, the names with one label (`metadata`), and the names
      under `.localhost`, `.internal`, and `.local`
      (`instance-data.ec2.internal`, `metadata.google.internal`).
  - An automated security review of the PR asked for the wider ranges.
    The check looks only at the host of the URL, not at the address that a
    host name resolves to (b0014).
  - It follows a redirect to a public host.
  - It keeps the redirect limit of `spider` (7 redirects), and refuses a
    scheme other than `http` and `https`.
- The start URL of the policy is the URL that `spider` parsed. The user
  decided that `webdiff page` needs `http` or `https` URLs, as
  `webdiff site` does.
- Tests:
  - 6 unit tests of `redirect_decision`, `same_service`, and
    `is_internal`.
  - `cli/tests/redirect.rs`: a start URL that redirects on loopback, and a
    link that redirects to a page that no other page links to. With the
    policy of `spider`, both tests fail.
- The reproduction above now crawls 9 pages of site-b. The old
  `/de/produkte/` matches through the redirect of the new site, also with
  no mapping rule.
