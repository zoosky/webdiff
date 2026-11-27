---
title: 'F0014: Write an HTML report'
alias: f0014
state: proposed
priority: medium
complexity: medium
dependencies: [f0006]
acceptance: []
file_refs: []
related: [f0009, f0010, f0012, f0003]
uid: 01a21f0e-67c1-7776-a8de-5025554a57cf
---

# F0014: Write an HTML report

**Status:** Proposed
**Priority:** P3
**Dependencies:** f0006

## Problem

The JSON report (f0006) is for tools. Project managers, editors, and SEO
staff need a report that they can read and send without other tools.

## Proposal

- `--format html --output report.html` writes one self-contained HTML file.
  It has inline CSS and makes no external request. Images are embedded, or
  they are in a directory next to the file.
- Content:
  - A summary with the count of each result class.
  - One table for each check, with a filter for each result class.
  - The text diffs (f0010).
  - The screenshot diffs (f0012), side by side.
- The template uses MiniJinja 3. Add `minijinja = "3"` in this PR, unless
  an earlier report template added it. f0003 removes the unused
  `minijinja` 2 and defines the rules for report templates.
- Do not use purple hues. Give each status a text label, not only a color.

## Acceptance criteria

- [ ] The report of the fixture comparison opens in a browser with no network
      access.
- [ ] Each result class of the JSON report is in the HTML report.
- [ ] An automated accessibility check (for example axe) finds no serious
      problem in the report.
