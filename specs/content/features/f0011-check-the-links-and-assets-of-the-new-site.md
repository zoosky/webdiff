---
title: 'F0011: Check the links and assets of the new site'
alias: f0011
state: proposed
priority: medium
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs: []
related: [f0008]
uid: 01a21f0e-67c0-72d2-9f51-79f6d45eb2db
---

# F0011: Check the links and assets of the new site

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0004

## Problem

A new site often has links to the old host, to the staging host, or to pages
that do not exist. Assets (images, scripts, style sheets, PDF files) can be
missing, or an `https://` page can load them over `http://`.

## Proposal

- During the crawl of B, record each link and each asset URL, with the page
  where it occurs.
- Give each problem one result:

  | Result | Meaning |
  |--------|---------|
  | `broken` | 4xx or 5xx, or no response |
  | `to_old_host` | A link to the host of site A |
  | `to_staging` | A link to a configured staging host |
  | `mixed_content` | An `http://` asset on an `https://` page |
  | `redirected` | An internal link that goes through a redirect |

- Check external links only with `--check-external`, and with a lower rate
  limit, because these requests go to third parties.

## Acceptance criteria

- [ ] Each result class occurs in the fixture site B and is reported. Each
      result names its source page.
- [ ] Without `--check-external`, webdiff sends no request to an external
      host.
