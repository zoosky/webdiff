---
title: 'B0019: A link can send the crawl to an other port of the start host or to a proxy host'
uid: 01a22246-5a4b-742b-9eee-b2f23ae65c6b
alias: b0019
state: resolved
priority: p2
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
- **A name that is internal by its form**, through a proxy. With `--tld`,
  the root domain of a host with two labels is its first label. So
  `example.com` and `example.localhost` have the same root, `example`.
  Through a proxy, the proxy resolves the name, and the resolver of the
  guard does not see it. The code review of PR #22 found this gap.

The user decided that an other port of the same host is an other site
(b0011). The redirect policy refuses it, but a link does not go through
the redirect policy.

A source read on 2026-11-28 found two cases that are not gaps:

- `push_link` sets the scheme of each link to the scheme of the start page.
  So a link to `https://staging.corp/` from `http://staging.corp/` becomes
  `http://staging.corp/`. A CLI test confirmed it.
- When the start URL has a port, `spider` compares the host and the port.
  A CLI test confirmed it for `localhost`, also with `--tld`. But with
  `--tld`, a host with two labels still matches an other port: the root of
  `staging.corp:8080` is `staging`, as for `staging.corp`. The blacklist
  refuses these links for an internal start host.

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

- When the start host is internal, has no known address, or is a proxy
  host: each other port and each other scheme of it. For a public start
  host, an other port is a public site, as in the redirect policy.
- Each proxy name, except the start host.
- Each name that is internal by its form (`is_internal`), except the start
  host: a single label, a name that ends with `.localhost`, `.internal`, or
  `.local`, and `metadata.goog`.
- Each IP address other than the start host.

The `regex` crate has no look-ahead. So `other_than` lists the texts that
differ from a given text. Such a text is shorter or longer, or it has an
other character at the first position that differs.

`spider` uses an empty blacklist, with no error, when one pattern is not
valid. So `refuse_links` compiles the patterns first. When they are not
valid, the crawl does not start, and the error is its reason.

An automated security review of the PR found that a user name in a link
hid its host from the patterns, for example
`http://user@staging.corp:2375/`. `spider` compares only the host, so it
follows such a link. Each pattern now accepts a user name and a password
before the host. The `url` crate encodes `/`, `?`, `#`, and `@` in them,
so the first raw `@` ends them.

Tests:

- Unit tests of the patterns in `guard::links`, for each rule, for names
  with `-` and `_`, for IPv4 and IPv6 start hosts, for links with a user
  name, for internal names, and for a start host that is a proxy.
- Property tests: the pattern of `other_than` matches each port and each
  IPv4 address other than the given one, and only those.
- `spider_refuses_the_links_of_the_guard` in `crawl.rs` gives the patterns
  to `spider` and asks `Website::is_allowed_default`.
- `the_crawl_does_not_follow_a_link_of_the_blacklist` in `crawl.rs` crawls
  `http://127.0.0.1:PORT/` with `--tld`, on a page that links to
  `http://0.0.0.1:PORT/`. Both have the root domain `0.1:PORT` in
  `spider`. When `crawl` gives no blacklist, the crawl requests the link,
  and the test fails.
- The tests in `crawl.rs` give no proxy hosts, so they do not read the
  proxy settings of the machine.
- `cli/tests/links.rs` crawls an internal host on its own port with the
  blacklist. The crawl follows a link on its own port, and it does not
  request an other port.
- No test crawls from a start URL with no port, because a test cannot bind
  the default port.

When b0005 applies `--blacklist-url`, it must add the patterns of the user
to the patterns of the guard, not replace them. Then `refuse_links` also
checks the patterns of the user.
