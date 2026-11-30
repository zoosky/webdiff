---
title: 'F0026: Screenshots in the project file and of a live old site'
uid: 01a22e0c-3ea9-711b-924d-f60e5997d869
alias: f0026
state: proposed
priority: p4
group: visual_and_regression
complexity: medium
dependencies: [f0012, f0007]
acceptance: []
file_refs:
  - cli/src/options/screenshots.rs
  - cli/src/project/sections.rs
  - webdiff/src/site/visual.rs
related: [f0012, f0013, f0007]
---

# F0026: Screenshots in the project file and of a live old site

**Status:** Proposed
**Priority:** P4
**Dependencies:** f0012, f0007

## Problem

f0012 takes the screenshots of a snapshot (`webdiff snapshot
--screenshots`) and compares the new site with them (`webdiff site
snapshot:DIR NEW --screenshots`). Two parts are not there yet:

- The project file (f0007) has no keys for the screenshots. Each run needs
  the flags `--screenshots`, `--widths`, `--hide`, `--screenshot-limit`,
  `--visual-threshold`, and `--visual-diff` on the command line. The hidden
  selectors of a site, for example its cookie banner, belong to the site,
  as its content selectors do.
- The visual check needs a snapshot of the old site. A comparison of two
  live sites, for example a staging site against the production site
  before a release, cannot compare their screenshots.

## Proposal

- A `screenshots` section of the project file, with `widths`, `hide`,
  `limit`, `threshold`, `diff`, and `chrome`, as the flags. The flags of the
  command line override it. `hide` can also be a key of each site, as
  `content` is.
- `webdiff site OLD NEW --screenshots` with two live sites: a screenshot of
  each matched pair on both sites, with the same widths and hidden elements,
  and the comparison of f0012. Each site gets the guard of Chrome with its
  own access.
- Decide with the user if a redesign check (old against new, where each page
  changes) needs an other output than the share of different pixels.

## Acceptance criteria

- [ ] A project file with a `screenshots` section takes the screenshots of
      `webdiff snapshot` with no flag, and a flag overrides a key.
- [ ] `webdiff site OLD NEW --screenshots` with two live fixture sites marks
      only the changed pair as visually changed.
- [ ] Each site gets its own access in Chrome, and the guard of Chrome.
