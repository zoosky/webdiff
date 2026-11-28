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

The guard moved from `cli/src/crawl.rs` into `cli/src/guard.rs`. It has a
second part, `GuardedResolver`, the DNS resolver of the client:

- It wraps the DNS cache of `spider`
  (`spider::utils::dns_cache::shared_dns_cache`), so the crawl keeps the
  cache.
- For each host other than the start host, it refuses a lookup when an
  address of the answer is internal. It runs at each new connection, so it
  checks the address that the client connects to.
- The start host can be internal, as the user names it. The first answer
  sets its class, public or internal. When the class is public, the resolver
  refuses a later internal answer, so DNS rebinding of the start host does
  not pass. The code review of PR #19 found this case.
- The redirect policy reads the class. So an other port of a start name
  with an internal address is an other internal service. Example: a crawl of
  `http://staging.company.example:8080/`, where the name resolves to
  `10.0.0.5`, refuses a redirect to port 2375 of the name.
- The client calls the resolver only for a host name. The redirect policy
  checks an IP address in the URL, as before.

The user decided three points on 2026-11-28, after the code review of
PR #19:

- **Proxy:** the crawl uses the proxy of the environment or of the system,
  as before. The resolver lets the proxy hosts pass. It asks the proxy
  matcher of `hyper-util`, which reqwest uses too, for the proxy of an
  `http` URL and of an `https` URL. Through a proxy, the proxy resolves the
  names of the targets, so only the redirect policy applies. `cli/README.md`
  says so. An automated security review of the PR found that a page could
  then send the crawl to an other service on the proxy host. So the redirect
  policy refuses each redirect to a proxy host, on each port and scheme. A
  second review found two ways around that check, and the PR closes both:
  - Each comparison of hosts uses one normal form (`host_key`): lower case,
    no brackets around an IPv6 address, and no final dot. So
    `PROXY.corp.` is the proxy host `proxy.corp`.
  - The resolver records the addresses of each proxy name, and the policy
    refuses a redirect to one of these IP addresses too. A proxy with an IP
    address in its URL goes into the record at the start.
  - A third review found two more gaps, and the PR closes them too. The
    policy compared the raw host with the start host, but the resolver used
    `host_key`, so `staging.corp.` with a final dot passed the policy as an
    other host and the resolver as the start host. Both use `host_key` now
    (`same_host`). And the proxy addresses compare in all their forms: the
    address and the IPv4 address inside an IPv6 address (`ip_forms`, with
    the same `embedded_v4` as the internal check).
- **Scheme:** an other scheme of the start host is an other site, as an
  other port is. So the policy refuses a redirect from `http` to `https` on
  an internal start host. `same_service` compares the scheme too.
- **Related names:** only the exact start host can resolve to an internal
  address. `www.<start>` and the other names of the same domain cannot.

Tests:

- 6 unit tests of the resolver, with a fixed inner resolver, so no test
  needs DNS. They cover an internal answer, a mixed answer, a public answer,
  an internal start host, DNS rebinding of a public start host, a start
  host that stays internal, and a proxy host.
- Unit tests of the port rule and of the scheme rule for an internal start.
- `apply_installs_the_resolver_and_shares_the_class_with_the_policy` builds
  a client with `apply_with` and sends requests to a fixture server. A name
  that is not the start host fails, and a redirect to an other port of the
  start host fails. The test fails with no resolver, and with a policy that
  has its own record of the class.
- `a_start_host_name_that_resolves_to_loopback_is_crawled` crawls
  `http://localhost:<port>/` through the resolver.
- The benchmark uses IP addresses, so it does not use the resolver.
