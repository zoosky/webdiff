---
title: webdiff specs
template: docs
# The tracker model gives the home page the counts of all features and bugs.
# The devdocs theme shows them as its Live counts overview.
model: tracker
menu:
  visible: false
  order: 1
---

Feature specs and bug reports for webdiff, the website migration and redesign
verification tool. Each spec is a work item: it records the problem, the
proposal, and the acceptance criteria.

- [Features](/features) -- proposed and accepted work, tracked in
  [f0000](/features/f0000-feature-status).
- [Bugs](/bugs) -- defects to fix and defects that were fixed, tracked in
  [b0000](/bugs/b0000-bug-status).

## Priorities

Features and bugs carry a priority from P0 to P4, in the `priority` field of
their frontmatter. The section navigation shows it as a pill at the start of
each row.

- **P0**: security, data loss, or a release blocker.
- **P1**: a major function broken with no workaround, or all of CI blocked.
- **P2**: important, but a workaround exists.
- **P3**: minor, an edge case, or developer-only.
- **P4**: a nice-to-have.
