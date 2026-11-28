---
title: 'B0019: A link can send the crawl to an other port of the start host or to a proxy host'
uid: 01a22246-5a4b-742b-9eee-b2f23ae65c6b
alias: b0019
state: resolved
affects: cli
fixed_in: 'PR #22'
file_refs:
  - cli/src/guard/links.rs
  - cli/src/guard/mod.rs
  - cli/src/crawl.rs
related: [b0011, b0014]
---

# B0019: A link can send the crawl to an other port of the start host or to a proxy host

**Status:** Resolved (2026-11-28, PR #22)
**Priority:** P2. A site can send the crawl to an internal service on the
start host or on a proxy host, with a link
**Affects:** `webdiff site` and `webdiff page`
**Date:** 2026-11-28
**Found by:** the second code review of PR #19 (b0014)

## Problem

The guard of the crawl (`cli/src/guard/`) checks redirects and the
addresses of host names. It does not check the links that the crawl
follows. `spider` decides which links to follow (`validate_link` and
`push_link` in `spider/src/page.rs`, 2.54.2), and three gaps remain:

- **An other port of the start host.** `spider` compares the host of a
  link with the host of the start URL. When the start URL has no port, the
  host has no port, so a link to each port of the start host passes. The
  resolver lets the start host pass on each port, because it does not see
  ports.
- **A proxy host.** The resolver lets each proxy name pass, because the
  client resolves it to connect to the proxy. With `--tld`, `spider`
  follows a link to an other host of the same root domain. When that host
  is a proxy host in `NO_PROXY`, the request goes direct, and no check
  applies.
- **An IP address.** With `--tld`, the root domain is the last two labels
  of the host, also for an IP address. So a crawl of `10.20.169.254`
  follows a link to `169.254.169.254`, the cloud metadata service. The
  resolver does not check an IP address.

The user decided that an other port of the same host is an other site
(b0011). The redirect policy refuses it, but a link does not go through
the redirect policy.

A source read on 2026-11-28 found two cases that are not gaps:

- `push_link` sets the scheme of each link to the scheme of the start page.
  So a link to `https://staging.corp/` from `http://staging.corp/` becomes
  `http://staging.corp/`. A CLI test confirmed it.
- When the start URL has a port, `spider` compares the host and the port.
  A CLI test confirmed that a link to an other port is not followed, also
  with `--tld`.

## Reproduction

1. Start an internal site on `http://staging.corp/` (port 80), with a page
   that links to `http://staging.corp:2375/containers/json`.
2. Run `webdiff site http://staging.corp/ http://new.example/`.
3. The crawl requests `http://staging.corp:2375/containers/json`, for
   example the Docker API of the host.

For the proxy host: set `HTTP_PROXY=http://proxy.corp.example:3128` and
`NO_PROXY=.corp.example`. Run the crawl with `--tld` from
`http://www.corp.example/`, on a page that links to
`http://proxy.corp.example:2375/`.

## Fix

- Refuse the links with the rules of the redirect policy, before `spider`
  requests them.
- Find the hook of `spider` that can drop a link before the request. The
  callback of the collector (`with_on_should_crawl_callback_closure`) runs
  after the request, so it is too late.

## Resolution

`spider` has no callback that can drop a link before the request. The
hooks that the fix used:

- The blacklist of `spider` (`with_blacklist_url`) is a set of regular
  expressions with the feature `regex` of `spider`. With no `regex`, it
  compares exact URLs. `cli/Cargo.toml` turns the feature on. The feature
  also changes the robots.txt parser of `spider`, but webdiff does not read
  robots.txt.
- Two other hooks do not work. A tower layer of the reqwest connector does
  not see the destination: the type `Unnameable` keeps its URI private. A
  request middleware needs the feature `cache_request` of `spider`, which
  adds an HTTP cache.

`cli/src/guard/links.rs` makes the patterns. `crawl::crawl` gives them to
`spider` after `Guard::learn`, because some depend on the class of the
start host:

- When the start host is internal, or has no known address: each other
  port and each other scheme of the start host. For a public start host,
  an other port is a public site, as in the redirect policy.
- Each proxy name, except the start host.
- Each IP address other than the start host.

The `regex` crate has no look-ahead. So `other_than` lists the texts that
differ from a port or an IP address: shorter, longer, or with an other
character at the first position that differs.

An automated security review of the PR found that a user name in a link
hid its host from the patterns, for example
`http://user@staging.corp:2375/`. `spider` compares only the host, so it
follows such a link. Each pattern now accepts a user name and a password
before the host. The `url` crate encodes `/`, `?`, `#`, and `@` in them,
so the first raw `@` ends them.

Tests:

- Unit tests of the patterns in `guard::links`, for each rule, for names
  with `-` and `_`, for IPv4 and IPv6 start hosts, and for links with a
  user name.
- Property tests: the pattern of `other_than` matches each port and each
  IPv4 address other than the given one, and only those.
- `spider_refuses_the_links_of_the_guard` in `crawl.rs` gives the patterns
  to `spider` and asks `Website::is_allowed_default`. The test fails when
  the crawl gives no blacklist.
- `cli/tests/links.rs` crawls an internal host on its own port with the
  blacklist. The crawl follows a link on its own port, and it does not
  request an other port.
- No test crawls from a start URL with no port, because a test cannot bind
  the default port.

When b0005 applies `--blacklist-url`, it must add the patterns of the user
to the patterns of the guard, not replace them.
