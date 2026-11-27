---
title: 'F0008: Control the crawl and reach a staging site'
alias: f0008
state: proposed
priority: high
complexity: medium
dependencies: [b0005, f0002]
acceptance: []
file_refs:
  - cli/src/options/args.rs
  - cli/src/main.rs
related: [f0007]
uid: 01a21f0e-67be-730d-b328-e93cc97b81d2
---

# F0008: Control the crawl and reach a staging site

**Status:** Proposed
**Priority:** P2
**Dependencies:** b0005, f0002

## Problem

The CLI parses `--limit`, `--depth`, `--blacklist-url`, and
`--accept-invalid-certs`, but it ignores them (b0005). Other controls do not
exist. A crawl of a large site with no limit can run for hours and put load
on the server.

The new site of a migration is usually on a staging host. That host often
needs Basic Auth, has a certificate that is not valid, or has no DNS entry
yet.

## Proposal

- Apply the four existing flags (b0005).
- Add crawl controls:
  - `--concurrency <N>`.
  - `--user-agent <TEXT>`, default `webdiff/<version>`.
  - Respect for `robots.txt`, on by default. `--ignore-robots` switches it
    off, for a site that you operate.
  - `--include <PATTERN>` and `--exclude <PATTERN>`, repeatable.
  - `--from-sitemap`, to start the crawl from the URLs in `sitemap.xml`.
- Add staging access:
  - `--basic-auth <USER:PASSWORD>`, or the project file (f0007).
  - `--header 'Name: value'` and `--cookie <TEXT>`, repeatable.
  - `--resolve <HOST:PORT:ADDRESS>`, as in curl, for a host with no DNS
    entry.
- Each control applies to one site, because site A and site B often need
  different settings. The CLI flags apply to both. The project file can set
  them for each site.

## Acceptance criteria

- [ ] Each flag has a test against the fixture server (f0002).
- [ ] A crawl with `--limit 10` sends no more than 10 page requests.
- [ ] `--resolve` reaches a fixture host name that has no DNS entry.
- [ ] Without `--ignore-robots`, the crawl requests no path that
      `robots.txt` disallows.
