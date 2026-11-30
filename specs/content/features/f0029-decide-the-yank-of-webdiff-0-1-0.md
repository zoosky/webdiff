---
title: 'F0029: Decide the yank of webdiff 0.1.0'
uid: 01a22e75-fc3a-7195-a99d-6b511572f796
alias: f0029
state: proposed
priority: p4
group: library_and_distribution
complexity: low
dependencies: [f0016]
acceptance: []
file_refs: []
related: [f0016]
---

# F0029: Decide the yank of webdiff 0.1.0

**Status:** Proposed
**Priority:** P4
**Dependencies:** f0016

## Problem

crates.io has `webdiff` 0.1.0 and `webdiff_cli` 0.1.0 of 2024-06-29. Their
metadata names the old author, and their `repository` link was not public
then. Since 0.2.0 (f0016), each crate has a current version. A new project
that asks for `0.1` still gets the old version.

f0016 left the yank of 0.1.0 to the owner. This spec tracks that decision.

## Proposal

The owner decides one of these:

- Yank `webdiff` 0.1.0 and `webdiff_cli` 0.1.0: `cargo yank --version
  0.1.0 webdiff`, and the same for `webdiff_cli`. A yank stops a new
  project from selecting the version, but it does not delete the files. A
  project with 0.1.0 in its `Cargo.lock` still builds.
- Keep 0.1.0, and record the decision here.

A yank is final for the users of the old version, so only the owner runs
it.

## Acceptance criteria

- [ ] The decision of the owner is in this spec.
- [ ] With a yank: crates.io shows 0.1.0 of each crate as yanked.
