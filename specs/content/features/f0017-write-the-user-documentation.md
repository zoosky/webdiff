---
title: 'F0017: Write the user documentation'
alias: f0017
state: done
priority: p3
group: library_and_distribution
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

**Status:** Done (2026-11-30, PR #66)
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

## Result

The features after this spec documented most of their parts in the
READMEs, so this spec closes the gaps:

- **The usage guide is `cli/README.md`, not a `docs/` directory.**
  `cli/README.md` has a section for each command, the JSON report, and each
  key of the project file. crates.io shows it as the page of the crate
  `webdiff_cli`, and `README.md` links each of its sections. A copy in
  `docs/` would need the same update in two places.
- `README.md`: a list of what webdiff checks, the installation, a quick
  start in three steps, and a section for each command with a link to its
  section in `cli/README.md`. It also has sections on the visual check
  (f0012) and the library, and a link to `CONTRIBUTING.md`.
- `CONTRIBUTING.md`: a new text in place of the template. It tells how to
  report a bug, with a site on the fixture server in place of jsfiddle. It
  also tells how to propose a feature, how the specs track the work, how
  to send a change through the quality gate, and the writing rules.
  AGENTS.md has the full rules.
- `cli/README.md`: a section for `webdiff page`, the only command with no
  section.
- A script compared each key that the reader of the project file accepts
  with `cli/README.md`: each one is there.

## Acceptance criteria

- [x] A new user can run a first comparison with only the README: the
      quick start and the section on `webdiff site`.
- [x] `CONTRIBUTING.md` has no placeholder and no emoji.
- [x] Each command and each key of the project file has documentation in
      `cli/README.md`.
