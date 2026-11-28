---
title: 'F0021: Write a driller plan from the URLs of a check'
uid: 01a223fd-6095-705f-9eed-cf2bdd582d36
alias: f0021
state: proposed
priority: low
complexity: low
dependencies: [f0007]
acceptance: []
file_refs: []
related: [f0004, f0005]
---

# F0021: Write a driller plan from the URLs of a check

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0007 (the project file)

## Problem

A migration also needs a load test of the new site before the cutover.
[driller](https://github.com/zoosky/driller) runs a load test from a YAML
plan: a `base` URL, a `concurrency`, and a list of requests. A crawl of
webdiff and the project file already know the URLs of the site, but a
person must copy them into a plan by hand.

The user asked for this feature on 2026-11-28, when they chose YAML for
the project file (f0007): "it would then also be easy to write load test
scripts from that input with zoosky/driller".

## Proposal

- A command writes a driller plan (`benchmark.yml`) from a URL list: the
  pages of a crawl, or the URLs of the `redirects` source of the project
  file.
- The `base` of the plan is the new site of the project file. Each URL
  becomes one request with its path and query.
- The plan has the defaults of driller for `concurrency` and `iterations`.
  Options can set them.
- A credential of the project file (`basic_auth`) does not go into the
  plan. The plan names the environment variable instead, if driller can
  read one.

## Acceptance criteria

- [ ] driller accepts the written plan, and runs it against a fixture site.
- [ ] The plan has one request for each page of the crawl, in the order of
      the crawl.
- [ ] No secret of the project file is in the plan.
