---
title: 'B0024: webdiff page requires an unused --url2 and prints a debug list'
uid: 01a22df1-a1eb-709b-877a-19bc7f5ee927
alias: b0024
state: resolved
priority: p3
affects: the CLI command webdiff page
fixed_in: 'PR #68'
file_refs:
  - cli/src/page.rs
  - cli/src/options/sub_command.rs
related: [f0020, b0003]
---

# B0024: webdiff page requires an unused --url2 and prints a debug list

**Status:** Resolved (2026-11-30, PR #68)
**Priority:** P3. The command is a stub until f0020. A workaround exists:
give any URL as `--url2`, and read the list as text.
**Affects:** the CLI command `webdiff page` (`webdiff_cli` 0.2.0)
**Date:** 2026-11-30
**Found by:** a trial of the release 0.2.0 (the Homebrew binary) on the
fixture sites

## Problem

`webdiff page` crawls the site of `--url1` and prints the URLs of its
pages. The help says that the command does not use `--url2` yet
(`cli/src/options/sub_command.rs:10`). Three things do not agree with that
help:

1. **`--url2` is required.** The field is `url2: Url`, not an `Option`
   (`cli/src/options/sub_command.rs:19`). With no `--url2`, clap stops the
   command with exit status 2.
2. **The output is a debug list.** `cli/src/page.rs:33` writes
   `format!("{urls:?}")`: one line with brackets, quotes, and commas. A
   shell script cannot read it line by line. The other commands write one
   result on each line.
3. **The list has URLs that are not pages.** `Crawl::pages` has one entry
   for each URL that the crawl requested (`webdiff/src/crawl/outcome.rs:24`).
   The pages of a site are only the responses with a 2xx status
   (`webdiff/src/inventory/pages.rs:49`). So the list also has a 404 and a
   redirect.

Also, the status line on stderr says "Comparing pages: A and B"
(`cli/src/page.rs:24`), but the command compares nothing.

## Reproduction

Serve the fixture sites, then run the command without and with `--url2`:

```bash
cargo run -p webdiff-fixture-server -- --site site-a --port 9121 &
cargo run -p webdiff-fixture-server -- --site site-b --port 9122 &

webdiff page --url1 http://127.0.0.1:9122/
# error: the following required arguments were not provided: --url2 <URL2>

webdiff page --url1 http://127.0.0.1:9122/ --url2 http://127.0.0.1:9121/
```

The second command prints one line with 10 URLs:

```text
["http://127.0.0.1:9122/", "http://127.0.0.1:9122/blog/", ..., "http://127.0.0.1:9122/news/2023.html", "http://127.0.0.1:9122/old-contact.html"]
```

`/news/2023.html` gives HTTP 404, and `/old-contact.html` redirects to
`/contact.html`. `webdiff site` on the same site counts 8 pages.

## Fix

f0020 replaces the command: two positional URLs, no crawl, and a report.
Until then, a small fix makes the stub agree with its help:

- Make `--url2` optional, and keep the note "not used yet" in its help.
- Write one URL on each line, with no quotes.
- Print only the pages with a 2xx status (`CrawledPage::is_success`), as
  `webdiff site` counts them.
- Change the status line to "Crawling A".
- Add a CLI test for each point.

If f0020 is done first, it removes the stub. Then set `state: superseded`.

## Resolution

- `--url2` is optional (`Option<Url>`), and its help says that the
  command does not use it yet (f0020).
- `cli/src/page.rs` prints one URL on each line, sorted, with no quotes.
- The list has the pages as `webdiff site` counts them: the URLs with a
  2xx status on the origin where the crawl landed (`Inventory`), at their
  final location, each one time after the normal form of the URL. On
  `site-b`, it lists 8 pages, with no `/news/2023.html` (HTTP 404) and no
  `/old-contact.html` (a redirect).
- The status line on stderr says "webdiff: the crawl starts at URL.", and
  a given `--url2` gives a note that the command does not use it yet.
- The review of PR #68 found that a crawl with each 2xx page on an other
  origin gave an empty list with exit status 0. Now it gives exit status
  2, as `webdiff site` does. A stop at `--limit` gives a note that the list
  is partial.
- A unit test checks the list with a redirect, a 404, and an other host. A
  CLI test runs the command with no `--url2` on `site-b`, checks each
  point, and compares the number of lines with the count of `webdiff
  site`.
