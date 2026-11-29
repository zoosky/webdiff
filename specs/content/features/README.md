---
title: Feature Specifications
template: docs
model: tracker
menu:
  visible: true
  order: 4
uid: 01a21f0e-67b5-72f9-854e-78573631d02e
---

Feature specifications that serve as work items for implementation. Each
feature is a self-contained task that can be worked on independently,
respecting dependencies.

## File a feature

1. Create the spec with the next free identifier. `accent new` picks it:

   ```bash
   accent new feature "Short title" --path specs/content/features --config specs/config.yaml
   ```

2. Write the sections: **Problem**, **Proposal**, and **Acceptance
   criteria**. Add **Out of scope** when the boundary is not obvious.
3. Add a row to [f0000](f0000-feature-status) under the correct group.
4. Run `accent validate --config specs/config.yaml`.

## Spec header

Each spec starts with these lines under its title:

```markdown
**Status:** Proposed
**Priority:** P2
**Dependencies:** f0001, b0003 (or: none)
```

Keep the `**Status:**` line and the `state` field in the frontmatter the same.
When a PR completes a feature, set both to Done, check off the acceptance
criteria, and update f0000 in the same PR.

Also keep the `**Priority:**` line and the `priority` field the same:
`**Priority:** P2` is `priority: p2`. The [home page](/) gives the P0 to P4
scale. The section navigation shows the level as a pill on each row.
