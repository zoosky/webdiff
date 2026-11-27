---
title: 'B0000: Bug Status'
alias: b0000
model: tracker
---

Status tracker for all webdiff bug reports. `open` and `in_progress` bugs are
under **Open**. `done`, `resolved`, `superseded`, and `historical` bugs are
under **Closed**. Update this page in the same PR that changes a bug report.

## Open

| ID | Title | Affects |
|----|-------|---------|
| [b0001](b0001-clippy-fails-with-two-lints-in-the-webdiff-crate.md) | (P2) Clippy fails with two lints in the webdiff crate | webdiff crate, every clippy lane of the quality gate |
| [b0002](b0002-the-cache-feature-does-not-compile.md) | (P3) The cache feature does not compile | webdiff crate with `--features cache` or `--all-features` |
| [b0003](b0003-webdiff-page-panics-because-two-options-use-the-short-flag-u.md) | (P2) webdiff page panics because two options use the short flag -u | cli, debug builds |
| [b0004](b0004-rust-version-1-85-is-lower-than-the-dependencies-need.md) | (P2) rust-version 1.85 is lower than the dependencies need | All crates |
| [b0005](b0005-four-global-cli-flags-have-no-effect.md) | (P2) Four global CLI flags have no effect | cli |
| [b0006](b0006-webdiff-website-creates-an-empty-directory-and-discards-the-scrape.md) | (P2) webdiff website creates an empty directory and discards the scrape | cli |
| [b0007](b0007-the-cli-exits-with-status-0-after-an-error.md) | (P2) The CLI exits with status 0 after an error | cli |
| [b0008](b0008-a-failed-request-in-fetch-page-html-raw-looks-like-200-ok.md) | (P2) A failed request in fetch_page_html_raw looks like 200 OK | webdiff library |

## Closed

No bug is closed yet. When a PR resolves a bug, move its row here and add
the `fixed_in` value.

| ID | Title | Fixed In |
|----|-------|----------|
