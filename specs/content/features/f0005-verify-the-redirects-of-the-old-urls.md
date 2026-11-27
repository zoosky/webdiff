---
title: 'F0005: Verify the redirects of the old URLs'
alias: f0005
state: proposed
priority: high
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs: []
related: [f0006, f0013]
uid: 01a21f0e-67bd-7074-9437-b457c4a57341
---

# F0005: Verify the redirects of the old URLs

**Status:** Proposed
**Priority:** P2
**Dependencies:** f0004 (the URL mapping)

## Problem

After a cutover, the old URLs must reach the new pages, because search
engines, bookmarks, and other sites use the old URLs. These errors occur
frequently:

- There is no redirect, and the old URL returns 404.
- The redirect goes to the home page, not to the matching page.
- The redirect is temporary (302 or 307), but it must be permanent (301 or
  308).
- The redirect chain is long, or it is a loop.

## Proposal

- Input:
  - The URL list of site A: a crawl, a `sitemap.xml`, a snapshot (f0013), or
    a text file with one URL on each line.
  - The host that serves the old URLs after the cutover. This is the new
    site or a staging host.
- For each old URL, follow the redirect chain one step at a time, for a
  maximum of 10 steps. Record each step.
- Give each URL one result:

  | Result | Meaning |
  |--------|---------|
  | `ok` | The chain ends at the expected URL (f0004 mapping) with 2xx |
  | `wrong_target` | The chain ends at a different URL |
  | `not_permanent` | A step uses 302 or 307 |
  | `chain_too_long` | The chain has more steps than the limit (default 2) |
  | `broken` | The chain ends with 4xx or 5xx, or with no response |
  | `loop` | The chain returns to a URL that it visited |

- Command: `webdiff redirects --from <SOURCE> --host <HOST> [--map <RULE>]...`.

## Acceptance criteria

- [ ] The redirect routes of the fixture server (f0002) produce each of the
      six results, and tests check them.
- [ ] The URL list can come from a crawl, a `sitemap.xml`, or a text file.
- [ ] For each result that is not `ok`, the report shows the full chain, with
      each URL and its status.
