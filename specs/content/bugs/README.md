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
3. Add a row to [b0000](b0000-bug-status) under **Open**.
4. Run `accent validate --config specs/config.yaml`.

When a PR fixes the bug, set `state: resolved` and the `**Status:**` line,
fill in `fixed_in`, and move the row to **Closed** in the same PR.
