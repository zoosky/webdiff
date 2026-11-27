---
title: 'F0013: Save a crawl as a baseline'
alias: f0013
state: proposed
priority: medium
complexity: medium
dependencies: [f0004, f0006]
acceptance: []
file_refs: []
related: [f0005, f0012]
uid: 01a21f0e-67c1-7776-a8de-5024c45ef2ee
---

# F0013: Save a crawl as a baseline

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0004, f0006

## Problem

Today each run needs two live sites. Two cases need a saved state:

1. After the cutover, the old site is gone. The team still needs to compare
   against it, for example to verify the redirects (f0005).
2. A regression check during a redesign compares the site with an earlier
   state of itself.

## Proposal

- `webdiff snapshot <SITE> --output <DIR>` saves a crawl. For each URL, it
  saves the status, the redirect target, the metadata (f0009), the main text
  (f0010), and the screenshots (f0012) when that feature is on.
- A snapshot is a directory. It has a `manifest.json` (webdiff version, date,
  crawl settings, `schema_version`) and one file for each page. So a diff
  tool and git can show the changes between two snapshots.
- Each comparison accepts a snapshot in place of a live site:
  `webdiff site snapshot:./old-2026-11-27 https://www.new.example`.
- webdiff reads a snapshot with an older `schema_version`, or rejects it with
  a message that names the two versions.

## Acceptance criteria

- [ ] A comparison of a snapshot against the live fixture site gives the same
      report as the comparison of the two live sites.
- [ ] Two snapshots of the same fixture content are identical, byte for byte,
      except for the date in the manifest.
