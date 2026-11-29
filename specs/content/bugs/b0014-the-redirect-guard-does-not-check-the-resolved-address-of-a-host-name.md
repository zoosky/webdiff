---
title: 'B0014: The redirect guard does not check the resolved address of a host name'
uid: 01a221d8-a386-702e-8b8d-a32a7ea217f1
alias: b0014
state: resolved
priority: p2
fixed_in: 'PR #19'
affects: cli
file_refs:
  - cli/src/guard/mod.rs
  - cli/src/guard/policy.rs
  - cli/src/guard/resolver.rs
  - cli/src/guard/address.rs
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

The guard moved from `cli/src/crawl.rs` into the module `cli/src/guard/`:

- `policy.rs` has the redirect policy of b0011.
- `resolver.rs` has `GuardedResolver`, the DNS resolver of the client.
- `mod.rs` has `apply`, which adds both to the client, and `Guard::learn`.
- `address.rs` has the address checks.

The resolver and the policy share one record (`Learned`).

### The resolver

- It wraps the DNS cache of `spider`
  (`spider::utils::dns_cache::shared_dns_cache`), so the crawl keeps the
  cache.
- For each host other than the start host and the proxy hosts, it refuses
  a lookup when an address of the answer is internal. It runs at each new
  connection, so it checks the address that the client connects to.
- The start host can be internal, as the user names it. The first answer
  records its internal addresses. A later answer keeps its public addresses
  and only these internal addresses. So DNS rebinding of the start host
  cannot reach an other internal address.
- The client calls the resolver only for a host name. The redirect policy
  checks an IP address in the URL, as before.

### The policy

- An other port or scheme of an internal start host is an other internal
  service. Example: a crawl of `http://staging.company.example:8080/`
  refuses a redirect to port 2375 of the name, when the name resolves to
  `10.0.0.5`.
- It refuses a redirect to a proxy host, by its name or by its address.
- It compares each host in one normal form (`host_key`): lower case, no
  brackets around an IPv6 address, and no final dot. The resolver uses the
  same form.
- It compares an IP address in all its forms (`ip_forms`). An IPv6 address
  can hold an IPv4 address, for example `::ffff:203.0.113.5`.

### Before the crawl

The client resolves a name only when it connects to it. Through a proxy, it
never resolves the start host. It resolves a proxy only when a request uses
that proxy. So `Guard::learn` resolves the start host and each proxy name
before the crawl starts. When a lookup fails, the policy does not have the
facts for a decision. Then it refuses:

- A redirect to an other port or scheme of the start host, when the start
  host has no answer.
- A redirect to an IP address, when a proxy name has no answer.

### Decisions of the user

The user decided three points on 2026-11-28, after the first code review of
PR #19:

- **Proxy:** the crawl uses the proxy of the environment or of the system,
  as before. The resolver lets the proxy hosts pass. It asks the proxy
  matcher of `hyper-util` for the proxy of an `http` URL and of an `https`
  URL. reqwest uses the same matcher. Through a proxy, the proxy resolves
  the names of the targets, so only the redirect policy applies.
  `cli/README.md` says so.
- **Scheme:** an other scheme of the start host is an other site, as an
  other port is. So the policy refuses a redirect from `http` to `https` on
  an internal start host. `same_service` compares the scheme too.
- **Related names:** only the exact start host can resolve to an internal
  address. `www.<start>` and the other names of the same domain cannot.

### Reviews

- The first code review found the DNS rebinding of a public start host. It
  also found the open points of the proxy, the scheme, and the related
  names.
- Three automated security reviews found these ways around the proxy rule:
  - A redirect to an other port of the proxy host.
  - An other form of the name of the proxy host, or its IP address.
  - An IPv4 address inside an IPv6 address.
- They also found that the policy and the resolver compared the start host
  in different forms.
- The second code review found three more gaps:
  - Through a proxy, the client never resolved the start host. So an other
    port of an internal start host passed. `Guard::learn` closes this gap.
  - The record of the proxy addresses was empty until a request used the
    proxy. `Guard::learn` closes this gap too.
  - A first answer with a public and an internal address allowed each later
    internal address. Now only the internal addresses of the first answer
    are allowed.
- The second code review also found two gaps in the links that the crawl
  follows. They existed before this PR, and b0019 records them.

### Tests

- Unit tests of the resolver, with a fixed inner resolver, so no test needs
  DNS. They cover an internal answer, a public answer, an internal start
  host, DNS rebinding of a public start host, a mixed first answer, an
  empty answer, and a proxy host.
- Unit tests of the policy: the port rule, the scheme rule, the proxy rules,
  a start host with no answer, and a proxy with no answer.
- `learn_resolves_the_start_host_and_the_proxy_names_before_the_crawl`
  checks the record after `Guard::learn`.
- `apply_installs_the_resolver_and_shares_the_record_with_the_policy` builds
  a client with `apply_with`, and sends requests to a fixture server. It
  does not call `learn`. A name that is not the start host fails. A redirect
  to an other port of the start host fails as an other internal service.
  That reason needs the record of the lookup of the client.
- `a_start_host_name_that_resolves_to_loopback_is_crawled` crawls
  `http://localhost:<port>/` through the resolver.
- No CLI test resolves an other name to an internal address, because the
  tests have no DNS server. The unit test above covers the client that
  `apply` builds.
- The benchmark uses IP addresses, so it does not use the resolver.
