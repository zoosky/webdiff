---
title: 'B0014: The redirect guard does not check the resolved address of a host name'
uid: 01a221d8-a386-702e-8b8d-a32a7ea217f1
alias: b0014
state: resolved
fixed_in: 'PR #19'
affects: cli
file_refs:
  - cli/src/guard.rs
  - cli/src/crawl.rs
related: [b0011, f0008]
---

# B0014: The redirect guard does not check the resolved address of a host name

**Status:** Resolved (2026-11-28, PR #19)
**Priority:** P2. A site can send the crawl to an internal service
through a host name
**Affects:** `webdiff site` and `webdiff page`
**Date:** 2026-11-28
**Found by:** an automated security review of the b0011 fix (PR #17)

## Problem

The redirect policy of the crawl (`redirect_decision` in
`cli/src/crawl.rs`) refuses a redirect to an internal address of an other
host. It checks only the host of the URL: an IP literal, `localhost`, or a
cloud metadata name. A host name that resolves to an internal address
passes. For example, `internal.attacker.example` can resolve to
`169.254.169.254`. A site that the crawl visits can redirect to that name,
and the crawl then sends a request to the metadata service of the machine.
DNS rebinding gives the same result: the name resolves to a public address
for the check, and to an internal address for the connection.

The guard of `spider` has the same limit, so the gap existed before b0011.
The fix of b0011 opens no new path: the only new case that it allows is a
redirect on the host of the crawl.

The risk is a request, not a leak of content: the report holds the URLs and
the status codes, not the bodies. A CI job on a cloud machine is the main
case, because the metadata service answers there.

## Reproduction

Read `redirect_decision` in `cli/src/crawl.rs`. For a redirect to
`http://internal.attacker.example/` in a crawl of an other host, the
decision is `Follow`, whatever address the name resolves to. No code of the
policy resolves the name.

## Fix

- Check the address at connect time, not the host string: a custom DNS
  resolver for the client (`reqwest::dns::Resolve`). It refuses an internal
  address for each host other than the host of the crawl. This also stops
  DNS rebinding, because the check and the connection use the same address.
- The builder of `spider` sets its own resolver (a shared DNS cache). The
  new resolver replaces it, or wraps it, so measure the effect on the crawl
  time with the benchmark (f0019).
- f0008 can add an option for a crawl that must reach other internal hosts,
  for example a staging site that redirects to an internal login host.

## Resolution

The guard moved from `cli/src/crawl.rs` into `cli/src/guard.rs`, and it has
a second part:

- `GuardedResolver` is the DNS resolver of the client. It wraps the DNS
  cache of `spider` (`spider::utils::dns_cache::shared_dns_cache`), so the
  crawl keeps the cache. For each host other than the start host, it refuses
  the lookup when an address of the answer is internal. The check runs at
  each new connection, so the address that it checks is the address that
  the client connects to. This stops DNS rebinding.
- The start host can be internal, as the user names it. The resolver
  records when its name resolves to an internal address. Then the redirect
  policy treats an other port of that name as an other internal service,
  with the rule of b0011 that an other port is an other site. Example: a
  crawl of `http://staging.company.example:8080/`, where the name resolves
  to `10.0.0.5`, refuses a redirect to port 2375 of the same name.
- The client calls the resolver only for a host name. The redirect policy
  checks an IP address in the URL, as before.
- Tests:
  - 3 unit tests of the resolver, with a fixed inner resolver, so no test
    needs DNS: an internal answer, a mixed answer, a public answer, and an
    internal start host.
  - 1 unit test of the port rule for a start name with an internal address.
  - `a_start_host_name_that_resolves_to_loopback_is_crawled` crawls
    `http://localhost:<port>/` through the resolver. With a resolver that
    refuses the start host too, the test fails.
- The benchmark uses IP addresses, so it does not use the resolver.
