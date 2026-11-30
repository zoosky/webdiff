---
title: 'F0027: Generate the tracker tables from the frontmatter of the specs'
uid: 01a22e32-563a-773b-a186-a1b7faa0a69e
alias: f0027
state: done
priority: p3
group: foundation
complexity: low
dependencies: []
acceptance: []
file_refs:
  - specs/themes/devdocs/shortcodes/spec-table.yaml
  - specs/themes/devdocs/shortcodes/spec-table.html.jinja
  - specs/themes/devdocs/shortcodes/spec-summary.yaml
  - specs/themes/devdocs/shortcodes/spec-summary.html.jinja
  - specs/themes/devdocs/theme.yaml
  - specs/models/feature.yaml
  - specs/content/features/f0000-feature-status.md
  - specs/content/bugs/b0000-bug-status.md
  - specs/content/input/README.md
related: []
---

# F0027: Generate the tracker tables from the frontmatter of the specs

**Status:** Done (2026-11-30, PR #69)
**Priority:** P3
**Dependencies:** none

## Problem

The tables of `f0000-feature-status.md` and `b0000-bug-status.md` were
written by hand. Each PR that changed a spec also changed a row, a progress
line, or the summary of a tracker. So two PRs that ran at the same time
changed the same lines, and the second PR had a merge conflict. A hand
table can also show a state that is not the state of the spec.

The frontmatter of each spec already has the data: `state`, `priority`,
`affects`, and `fixed_in`. Only the group of a feature was not in the
frontmatter.

## Proposal

- Add a `group` field to the feature model, and to each feature spec. The
  values are the groups of f0000: `foundation`, `migration_check`,
  `page_comparison`, `visual_and_regression`, and
  `library_and_distribution`. The default is `unassigned`, which f0000
  shows in its own section.
- Add two components to the devdocs theme. They read `all_pages`, as the
  `recent-posts` component of Accent CMS does:
  - `spec-table` draws a table of the specs of one model, filtered by
    `states` and `group`, with an optional `Progress: a/b done` line.
  - `spec-summary` draws the summary of f0000: the count of the features in
    each state, for each group.
- Replace the hand tables of b0000, f0000, and the Input index with the
  components.
- A theme that declares a component must implement the canonical
  components, or `accent validate` fails. Copy them from the starter theme
  of Accent CMS.

## Acceptance criteria

- [x] b0000 lists the open bugs and the closed bugs from their frontmatter.
      A bug with `state: resolved` shows under **Closed** with no edit of
      b0000, and its `fixed_in` links to the PR.
- [x] f0000 lists the features of each group, the progress line of each
      group, and the summary, from the frontmatter.
- [x] `accent new feature` writes `group: unassigned`, and f0000 lists the
      new spec under **Unassigned**, not in a group.
- [x] The Input index lists the input files from their frontmatter.
- [x] The Status cells and the progress lines keep the badges and the
      meters of `tracker-tables.js`.
- [x] `accent validate` reports 0 errors and 0 warnings with the pinned
      release v0.29.0 and with 0.30.0-rc.1.
- [x] AGENTS.md and the section pages of the features and the bugs no
      longer tell the author to edit a tracker table.
