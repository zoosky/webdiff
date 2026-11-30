---
title: 'F0012: Compare screenshots of matched pages'
alias: f0012
state: in_progress
priority: p3
complexity: high
dependencies: [f0004]
acceptance: []
file_refs:
  - cli/src/options/sub_command.rs
  - webdiff/src/visual/
  - webdiff/tests/visual.rs
related: [f0013, f0014]
uid: 01a21f0e-67c0-72d2-9f51-79f74fbe1fe6
---

# F0012: Compare screenshots of matched pages

**Status:** In Progress. Step 1 (the library module `webdiff::visual`) is done (PR #61).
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

## Decisions

The user decided on 2026-11-30:

- **Browser.** An own CDP client opens only the matched pages, after the
  HTTP crawl. The crawl stays fast and as it is. The client is
  [chromiumoxide](https://crates.io/crates/chromiumoxide) 0.9: it has far
  more users than `chromey`, the CDP client of `spider`, and its MSRV is
  1.85. The `chrome` feature of `spider` would render the whole crawl in
  Chrome, and change its HTML.
- **Scope.** The baseline first: the screenshots of a snapshot (f0013)
  against the new site. Old against new live comes later.
- **CI.** The tests with Chrome run in CI, with the Chrome of the GitHub
  runner. On a machine with no Chrome they skip; in CI they fail.

## Step 1: the library module

- `webdiff::visual` (`webdiff/src/visual/`), with the feature `visual`, off
  by default.
- `Browser::launch(Options)` starts a headless Chrome with an own profile
  directory, so two browsers do not share one. `Browser::screenshot(url,
  width)` takes a full-page PNG at the viewport width:
  - It sets the device metrics to the width, and the extra headers of
    `Options::headers`, for example the `Authorization` of a staging site.
  - It waits for the fonts, and until the page loads no new resource for
    250 ms (at most 10 s): the network is idle.
  - It hides the elements of `Options::hide` with `visibility: hidden`, so
    they keep their place, and it stops each animation and transition.
- `compare(old, new, tolerance)` compares two PNG screenshots pixel by
  pixel. A pixel differs when a color channel differs by more than the
  tolerance (`DEFAULT_TOLERANCE`, 24 of 255). A pixel of only one image
  differs too. The `Diff` has the share of different pixels, and a diff
  image: the new screenshot in light gray, each different pixel in red.
- Chrome loads each resource of a page with no guard of the crawl. The docs
  say so.
- The `test` job of the gate runs the visual tests with the feature, and
  the doc tests of the module. The feature loops of `clippy`, the check, and
  `doc` have `visual`.

## Next steps

1. `webdiff snapshot --screenshots` saves the screenshots of each page in
   the snapshot, and `webdiff site snapshot:DIR NEW --screenshots` compares
   the new site with them, with the diff images in a directory.
2. Old against new live, for the matched pairs.

## Acceptance criteria

- [x] Two fixture pages that differ in one element give a diff image that
      marks only that element (`webdiff/tests/visual.rs`, with Chrome).
- [x] Hidden selectors do not count as differences.
- [x] The default build compiles and runs on a machine with no Chrome: the
      feature `visual` is off by default.
