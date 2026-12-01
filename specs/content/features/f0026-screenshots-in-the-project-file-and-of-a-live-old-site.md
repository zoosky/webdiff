---
title: 'F0026: Screenshots in the project file and of a live old site'
uid: 01a22e0c-3ea9-711b-924d-f60e5997d869
alias: f0026
state: done
priority: p4
group: visual_and_regression
complexity: medium
dependencies: [f0012, f0007]
acceptance: []
file_refs:
  - cli/src/options/screenshots.rs
  - cli/src/project/screenshots.rs
  - cli/src/project/sections.rs
  - webdiff/src/site/visual/
related: [f0012, f0013, f0007]
---

# F0026: Screenshots in the project file and of a live old site

**Status:** Done. Step 1 is PR #78, and step 2 is PR #79.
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

## Decisions

The user decided on 2026-12-01:

- **The output of two live sites.** The visual check of two live sites
  reports the share of different pixels, as f0012 does. A pair above the
  threshold is changed, with the old, the new, and the diff image. This
  suits a staging site against the production site. An output for a
  redesign, where each page changes, can come later in its own spec.

## Steps

1. `webdiff site OLD NEW --screenshots` with two live sites. The project
   file section needs it. A `screenshots` section activates the visual
   check of `webdiff site`, and that check needed a snapshot of the old
   site.
2. The `screenshots` section of the project file, and `hide` of each site.

## Step 1: two live sites

PR #78.

- `VisualCheck` has the field `limit` (default 100, as for a snapshot): the
  most page pairs with screenshots of a live old site.
- With a live old site, `site::visual::prepare` starts two browsers, each
  with the access of its site (`snapshot::browser_options`), with the
  widths and the hidden elements of `VisualCheck::options`. The pace is the
  stricter pace of the two sites.
- `site::visual::run` takes the first `limit` matched pairs, sorted by the
  old URL, whose two pages give a 2xx status and HTML. It takes the old
  screenshot live, then the new one, and compares them as f0012 does.
- The CLI: `webdiff site` has `--widths`, `--hide`, and `--screenshot-limit`
  for a live old site. With a snapshot, the widths and the hidden elements
  come from the snapshot, so these flags are an error.

## Step 2: the project file

PR #79.

- The `screenshots` section of the file (`cli/src/project/screenshots.rs`)
  has `widths`, `hide`, `limit`, `threshold_percent`, and `diff` (a
  directory in the directory of the file). Each site has
  `screenshots.hide`. A `screenshots:` line with each key in a comment is
  no section.
- The section activates the screenshots of `webdiff snapshot`, `webdiff
  site`, and `webdiff page`, and a notice on stderr says so. Chrome runs
  the scripts of the pages, and a project file can come from an other
  person.
- The flags have no clap default now. `resolve` of each flag struct adds
  the values of the file, and `settings` adds the defaults. A flag overrides its key,
  `--hide` replaces each `hide` of the file, and `--no-screenshots`
  overrides the section. A flag of the screenshots with no screenshots is
  an error, as `requires` of clap was.
- The `hide` of the section and of each site join, and they apply to the
  screenshots of both sites: in `webdiff snapshot`, with two live sites,
  and in `webdiff page`. So each flow hides the same elements.
- With a snapshot of the old site, `webdiff site` takes no widths, hidden
  elements, or limit from the file. When only the file activates the
  check, it gives no check, with a notice, when the new site is a snapshot
  or the old snapshot has no screenshots. So the offline comparison of two
  snapshots (f0013) still works.
- `Project::check_output_dir` checks `diff`: it removes a final `/` or `.`,
  the deepest part that exists must be inside the directory of the file,
  and the directory cannot be a symbolic link. Its parents can be new.
- The `site` arm of `cli/src/main.rs` moved to `cli/src/site/dispatch.rs`,
  with the arguments in `SiteCommand` (500-line rule).
- **Changes of the proposal:**
  - The section has no `chrome` key. A project file can come from an
    other person, and the key would let it run any program. `--chrome`
    stays a flag of the command line.
  - The key of the threshold is `threshold_percent`, not `threshold`.
    `content.threshold` is a share from 0 to 1, and the same name with an
    other unit would give a threshold 100 times too small. The JSON report
    has the same name for the same value.

## Acceptance criteria

- [x] A project file with a `screenshots` section takes the screenshots of
      `webdiff snapshot` with no flag, and a flag overrides a key (step 2,
      `cli/tests/screenshots.rs`).
- [x] `webdiff site OLD NEW --screenshots` with two live fixture sites marks
      only the changed pair as visually changed (step 1,
      `cli/tests/screenshots.rs`).
- [x] Each site gets its own access in Chrome, and the guard of Chrome
      (step 1: `snapshot::browser_options` for each site).
