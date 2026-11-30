---
title: Bugs
template: docs
model: tracker
menu:
  visible: true
  order: 10
uid: 01a21f0e-67d1-741c-937f-7f1ccf7186fc
---

Bugs to fix and bugs that were fixed.

## File a bug

1. Create the report with the next free identifier:

   ```bash
   accent new bug "Short title" --path specs/content/bugs --config specs/config.yaml
   ```

2. Write the sections: **Problem**, **Reproduction**, and **Fix**. Name the
   source location with `file:line`.
3. Set the `priority` field in the frontmatter to the level of the
   `**Priority:**` line: `**Priority:** P2` is `priority: p2`. The
   [home page](/) gives the P0 to P4 scale.
4. Run `accent validate --config specs/config.yaml`.

[b0000](b0000-bug-status) makes its tables from the frontmatter of the bug
reports, so do not edit them. When a PR fixes the bug, set
`state: resolved`, the `**Status:**` line, and `fixed_in`. b0000 then lists
the bug under **Closed**.
