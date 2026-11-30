---
title: 'F0021: Write a driller plan from the URLs of a check'
uid: 01a223fd-6095-705f-9eed-cf2bdd582d36
alias: f0021
state: done
priority: p3
group: migration_check
complexity: low
dependencies: [f0007]
acceptance: []
file_refs:
  - webdiff/src/plan.rs
  - cli/src/plan.rs
  - cli/tests/plan.rs
related: [f0004, f0005]
---

# F0021: Write a driller plan from the URLs of a check

**Status:** Done (PR #52)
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

## Decisions

The user decided on 2026-11-30:

- The command is `webdiff plan [URL] [--output FILE] [--iterations N]
  [--users N]`. With no URL, it crawls `sites.new` of the project file.
- The URLs come from a crawl of the new site: each page with a 2xx status,
  in the order of the crawl.
- For Basic Auth, each request gets the header
  `Authorization: 'Basic {{ WEBDIFF_BASIC_AUTH }}'`. The user sets the
  Base64 form of `user:password` in that variable. With the credentials in
  `base`, driller 0.14.3 prints the password in its output, so the header
  is the safer form.

## Implementation

- `webdiff::plan::Plan` (`webdiff/src/plan.rs`) writes the YAML of driller.
  It keeps the pages on the origin of the site, each one time, with the
  path and the query. Each value is a single-quoted YAML string. A `{` or a
  `}` of a path is percent-encoded, so driller does not read a template.
- `webdiff plan` (`cli/src/plan.rs`) crawls the new site with the crawl
  options of the site. The `base` is the origin where the crawl landed.
- driller refuses a `concurrency` higher than its `iterations`. So
  `--users` alone gives one iteration for each user, and `--users` higher
  than `--iterations` is an error with exit status 2.
- Some settings of the crawl cannot go into the plan, and a message on
  stderr names each one that the crawl used: the headers and the cookies,
  the addresses of `--resolve` (driller asks DNS), `--accept-invalid-certs`
  (run driller with `--no-check-certificate`), and `--user-agent`.
- A crawl that stopped at `--limit` gives a message that the plan is
  partial. `--old-header` and `--old-cookie` are errors, as for `page`.
- The module has the Cargo feature `plan`, on by default. It has no
  dependency.

## Acceptance criteria

- [x] driller accepts the written plan, and runs it against a fixture site.
      `cli/tests/plan.rs` runs driller against the staging fixture site
      with Basic Auth, when driller is on the `PATH`. CI has no driller, so
      there the test only prints that it skips driller.
- [x] The plan has one request for each page of the crawl, in the order of
      the crawl.
- [x] No secret of the project file is in the plan.
