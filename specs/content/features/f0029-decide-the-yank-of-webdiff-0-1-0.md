---
title: 'F0029: Decide the yank of webdiff 0.1.0'
uid: 01a22e75-fc3a-7195-a99d-6b511572f796
alias: f0029
state: done
priority: p4
group: library_and_distribution
complexity: low
dependencies: [f0016]
acceptance: []
file_refs: []
related: [f0016]
---

# F0029: Decide the yank of webdiff 0.1.0

**Status:** Done (2026-12-01, PR #83)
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

Only the owner runs the yank. `cargo yank --undo --version 0.1.0 <crate>`
puts a yanked version back.

## Decision

On 2026-12-01, the owner yanked `webdiff` 0.1.0 and `webdiff_cli` 0.1.0.
Versions 0.2.0 and 0.3.0 stay available.

- A new project that asks for `0.1` gets no version. It must ask for `0.2`
  or a later version.
- A project with 0.1.0 in its `Cargo.lock` still builds.
- crates.io keeps the files of 0.1.0, and docs.rs keeps its docs.

The owner yanked the versions on the crates.io web page. The local token
of the owner has no `yank` scope, so `cargo yank` failed with
`403 Forbidden`. For a later yank, use the web page or a token with the
`yank` scope.

To check the state of each version:

```bash
for c in webdiff webdiff_cli; do
  curl -s -A crate-check "https://crates.io/api/v1/crates/$c/versions" \
    | jq -r --arg c "$c" '.versions[] | "\($c) \(.num) yanked=\(.yanked)"'
done
```

## Acceptance criteria

- [x] The decision of the owner is in this spec.
- [x] With a yank: crates.io shows 0.1.0 of each crate as yanked.
