---
title: 'F0010: Compare the content of matched pages'
alias: f0010
state: proposed
priority: medium
complexity: high
dependencies: [f0004]
acceptance: []
file_refs: []
related: [f0009, f0012, f0014]
uid: 01a21f0e-67be-730d-b328-e93e670a5277
---

# F0010: Compare the content of matched pages

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0004

## Problem

A page can exist on the new site and still have different content. For
example, the content migration lost a paragraph, a table is empty, or an
encoding error broke the special characters.

A comparison of the full HTML does not help. In a redesign, the template
changes all the markup, so every page is different.

## Proposal

- Extract the main content of each page:
  1. Select the content element with a CSS selector for each site
     (`main_selector`), because a redesign changes the markup. The default
     is `main`, then `body`.
  2. Remove `script`, `style`, and the elements that match the configured
     exclude selectors (navigation, header, footer).
  3. Normalize the whitespace.
- Compare the text of each `matched` pair with a line diff, for example with
  the `similar` crate. Calculate a similarity score from 0 to 1.
- Report a pair as `changed` when the score is below the threshold (default
  0.95). The report includes the diff of each `changed` pair.
- Report mojibake, for example `Ã¤` in place of `ä`, for each page on B that
  has it.

## Acceptance criteria

- [ ] The fixture pair with a removed paragraph is reported, with the diff of
      that paragraph.
- [ ] A pair with different markup and the same text has the score 1.
- [ ] A fixture page with mojibake is reported.
