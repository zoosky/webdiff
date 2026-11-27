---
title: 'F0012: Compare screenshots of matched pages'
alias: f0012
state: proposed
priority: medium
complexity: high
dependencies: [f0004]
acceptance: []
file_refs:
  - cli/src/options/sub_command.rs
related: [f0013, f0014]
uid: 01a21f0e-67c0-72d2-9f51-79f74fbe1fe6
---

# F0012: Compare screenshots of matched pages

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0004

## Problem

A redesign verification often needs the visual result, not only the HTML.
For example, a layout breaks at one viewport width, an image does not load,
or a font is missing. The help of the `page` command says "compare two pages
html markup or visual diff", but no visual comparison exists.

## Proposal

- Render each page in a headless Chrome. Choose between the `chrome`
  feature of `spider` and a CDP client such as `chromiumoxide`, and record
  the reason here.
- Take a full-page screenshot at each configured viewport width. The
  default widths are 375, 768, and 1280 px.
- Before the screenshot, wait for network idle. Hide the configured
  selectors, for example cookie banners and carousels.
- Compare each pair pixel by pixel, with a tolerance for anti-aliasing.
  Report the share of different pixels, and write a diff image that marks
  the differences.
- In a redesign, a comparison of A against B shows a difference on every
  page. So the main use is a regression check: B against a saved baseline
  of B (f0013).
- Put this check behind a Cargo feature, `visual`, so that the default build
  needs no Chrome.

## Acceptance criteria

- [ ] Two fixture pages that differ in one element give a diff image that
      marks only that element.
- [ ] Hidden selectors do not count as differences.
- [ ] The default build compiles and runs on a machine with no Chrome.
