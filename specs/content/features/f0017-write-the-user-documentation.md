---
title: 'F0017: Write the user documentation'
alias: f0017
state: proposed
priority: p3
complexity: low
dependencies: [f0004, f0006]
acceptance: []
file_refs:
  - README.md
  - CONTRIBUTING.md
  - webdiff/README.md
  - cli/README.md
related: [f0016, f0007]
uid: 01a21f0e-67c1-7776-a8de-50288e6e9197
---

# F0017: Write the user documentation

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0004, f0006

## Problem

- `README.md` has two sentences.
- `webdiff/README.md` says only "Use `webdiff` as library."
- `CONTRIBUTING.md` has template placeholders
  (`{{> githubAccount }}/{{ name }}`), emojis, and a reference to
  jsfiddle.net, which does not apply to a Rust CLI.
- The `example` example printed "Hello, world!". f0015 and b0016 removed it,
  and added the library examples `crawl` and `site`.

## Proposal

- `README.md`: what webdiff checks, the installation, a five-minute quick
  start that compares two sites, an example of the console summary, and
  links to the other documents.
- A usage guide in `docs/` for each command and for the project file
  (f0007).
- `CONTRIBUTING.md`: replace the placeholders, and remove the emojis and the
  jsfiddle text. Refer to AGENTS.md for the quality gate and to `specs/` for
  the work items.
- Replace `examples/example.rs` with a real library example (f0015). Done:
  f0015 added `examples/site.rs`.
- Write in ASD-STE100 Simplified Technical English, as AGENTS.md requires.

## Acceptance criteria

- [ ] A new user can run a first comparison with only the README.
- [ ] `CONTRIBUTING.md` has no placeholder and no emoji.
- [ ] Each command and each key of the project file has documentation.
