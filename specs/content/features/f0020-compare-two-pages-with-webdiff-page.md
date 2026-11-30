---
title: 'F0020: Compare two pages with webdiff page'
uid: 01a221ce-0edf-7042-b9ae-36e6ec9fdb05
alias: f0020
state: proposed
priority: p4
group: page_comparison
complexity: medium
dependencies: [f0006]
acceptance: []
file_refs:
  - cli/src/page.rs
  - cli/src/options/sub_command.rs
related: [f0009, f0010, b0003, b0007]
---

# F0020: Compare two pages with webdiff page

**Status:** Proposed
**Priority:** P4
**Dependencies:** f0006 (the report and the exit status)

## Problem

`webdiff page --url1 <A> --url2 <B>` crawls the site of A and prints the
URLs of its pages. It does not use B, and it compares nothing. The first
help text said "compare two pages html markup or visual diff", so a user
expected a comparison. Since PR #16, the help text says what the command
does.

The comparison of the matched pages of two sites (f0009 and f0010) also
needs a comparison of two single pages. `page` can give that check as a
command of its own, for one page pair at a time.

## Proposal

- `webdiff page <A> <B>` fetches the two pages, with no crawl of the
  sites. Positional arguments replace `--url1` and `--url2`.
- It compares the status, the final URL after the redirects, the title,
  the meta description, the canonical link, and the visible text, with the
  checks of f0009 and f0010.
- It writes a text summary or the JSON report of f0006, with an entry for
  each difference. A difference gives exit status 1.

## Acceptance criteria

- [ ] `webdiff page` on `/about.html` of site-a and site-b reports the
      changed title, and no other difference.
- [ ] `webdiff page` on `/contact.html` reports the changed paragraph.
- [ ] Two equal pages give exit status 0, and the JSON report has no entry.
