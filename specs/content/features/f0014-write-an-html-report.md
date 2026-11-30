---
title: 'F0014: Write an HTML report'
alias: f0014
state: done
priority: p3
group: visual_and_regression
complexity: medium
dependencies: [f0006]
acceptance: []
file_refs:
  - webdiff/src/site/html.rs
  - webdiff/src/site/templates/report.html.j2
  - webdiff/src/site/templates/_style.html.j2
  - webdiff/src/site/templates/_content.html.j2
  - cli/src/options/sub_command.rs
related: [f0009, f0010, f0012, f0003]
uid: 01a21f0e-67c1-7776-a8de-5025554a57cf
---

# F0014: Write an HTML report

**Status:** Done (2026-11-30, PR #49)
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

## Result

- `webdiff site --format html` writes the report, to stdout or to the file
  of `--output`. The project file accepts `site.format: html`. The command
  `site` has its own format type (`text`, `json`, `html`), so `webdiff
  redirects` does not show `html`, which it does not have.
- The library gives the report with `site::Report::to_html`, behind the
  feature `html`. The template `report.html.j2` and the content diff page
  share two partials with `include`: the CSS (`_style.html.j2`) and the
  content sections (`_content.html.j2`). `minijinja` gets its feature
  `multi_template` for `include`.
- The templates compute nothing. The Rust side gives the facts of each
  page: the count, the label, and the status of each result class, the
  totals of each table, and the redirect of each start URL.
- Each table shows at most 1,000 rows (`site::MAX_TABLE_ROWS`). Each
  content section shows at most 500 page pairs. A note names the total,
  and the JSON report lists all of them.
- The filter is a check box for each result class. CSS with `:has()` hides
  the sections of a class when its box is clear, so it needs no script.
- The start URLs are text, not links, as on the content diff page.
- The screenshot diffs of f0012 are not in the report, because f0012 is
  not done. It can add a section to `report.html.j2`.

Checks:

- A test renders the report of the fixture sites. It has a section and a
  filter for each class, the known results, the failed status, and no
  script, style sheet, image, frame, or other resource.
- A CLI test writes the report with `--format html --output`, with exit
  status 1 for the missing page.
- The Lighthouse audit of Chrome DevTools, on the report of the fixture sites:
  accessibility 100, with the axe rules. Its two other findings are not
  about the report:
  - The meta description is for search engines.
  - The console error is the request of the browser for `favicon.ico`.
- In the browser, a clear box of the SEO results hides both SEO sections,
  and a clear box of the content results hides the content sections. The
  page has no script.

## Changes from the code review (PR #49)

- The heading of the SEO field `title` had the same ID as the heading of
  the SEO section. The fields have the prefix `seo-field-` now. A test
  checks that each ID of the report is unique.
- The mojibake section and the pages of an SEO problem have limits too:
  at most 200 pages with mojibake, 5 findings for each page, and 20 pages
  for each SEO problem. A note names the rest. The content diff page has
  the same limits.
- Each class of the summary has a status text: `fails`, `passes`, or `no
  effect`.
- The header gives the pages on other hosts, a singular for one page, the
  count of compared pairs, the threshold, and the fallback note.
- The filter hides sections only on a screen, so a printed report has all
  sections.
- `Report::content_html` and `Report::to_html` moved into `site/html.rs`,
  so `site/mod.rs` has about 500 lines (rule 10).

## Acceptance criteria

- [x] The report of the fixture comparison opens in a browser with no network
      access.
- [x] Each result class of the JSON report is in the HTML report.
- [x] An automated accessibility check (for example axe) finds no serious
      problem in the report.
