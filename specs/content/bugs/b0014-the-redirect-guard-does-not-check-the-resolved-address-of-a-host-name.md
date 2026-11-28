---
title: 'B0014: The redirect guard does not check the resolved address of a host name'
uid: 01a221d8-a386-702e-8b8d-a32a7ea217f1
alias: b0014
state: open
affects: cli
file_refs:
  - cli/src/crawl.rs
related: [b0011, f0008]
---

# B0014: The redirect guard does not check the resolved address of a host name

**Status:** Open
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
