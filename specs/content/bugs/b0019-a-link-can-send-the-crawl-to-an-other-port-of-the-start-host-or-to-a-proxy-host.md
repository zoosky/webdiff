---
title: 'B0019: A link can send the crawl to an other port of the start host or to a proxy host'
uid: 01a22246-5a4b-742b-9eee-b2f23ae65c6b
alias: b0019
state: open
affects: cli
fixed_in: ""
file_refs:
  - cli/src/crawl.rs
  - cli/src/guard/mod.rs
related: [b0011, b0014]
---

# B0019: A link can send the crawl to an other port of the start host or to a proxy host

**Status:** Open
**Priority:** P2. A site can send the crawl to an internal service on the
start host or on a proxy host, with a link
**Affects:** `webdiff site` and `webdiff page`
**Date:** 2026-11-28
**Found by:** the second code review of PR #19 (b0014)

## Problem

The guard of the crawl (`cli/src/guard/`) checks redirects and the
addresses of host names. It does not check the links that the crawl
follows. `spider` decides which links to follow, and it has two gaps:

- **An other port or scheme of the start host.** `spider` compares the host
  of a link with the start host, with no port (`parent_host_match` in
  `spider/src/page.rs`). When the start URL has no port, a link to an other
  port of the start host passes. A link to an other scheme passes too. The
  resolver lets the start host pass on each port, because it does not see
  ports.
- **A proxy host.** The resolver lets each proxy name pass, because the
  client resolves it to connect to the proxy. With `--tld`, `spider`
  follows a link to an other host of the same root domain. When that host
  is a proxy host in `NO_PROXY`, the request goes direct, and no check
  applies.

The user decided that an other port or scheme of the same host is an other
site (b0011). The redirect policy refuses them, but a link does not go
through the redirect policy.

## Reproduction

1. Start an internal site on `http://staging.corp/` (port 80), with a page
   that links to `http://staging.corp:2375/containers/json`.
2. Run `webdiff site http://staging.corp/ http://new.example/`.
3. The crawl requests `http://staging.corp:2375/containers/json`, for
   example the Docker API of the host.

With a start URL that has a port, for example `http://staging.corp:8080/`,
`spider` compares `host:port`, and it does not follow a link to an other
port.

For the proxy host: set `HTTP_PROXY=http://proxy.corp.example:3128` and
`NO_PROXY=.corp.example`. Run the crawl with `--tld` from
`http://www.corp.example/`, on a page that links to
`http://proxy.corp.example:2375/`.

## Fix

- Refuse a link whose scheme, host, or port differs from the start service,
  with the rule of `same_service` in `cli/src/guard/policy.rs`. A link to
  an other public site stays possible with `--tld`.
- Refuse a link to a proxy host, by its name or by its address, as the
  redirect policy does.
- Find the hook of `spider` that can drop a link before the request, for
  example a link filter or a callback. The callback of the collector
  (`with_on_should_crawl_callback_closure`) runs after the request, so it
  is too late.
- Add a CLI test with the fixture server: a page on the start host links to
  an other port of the start host, and the crawl does not request it.
