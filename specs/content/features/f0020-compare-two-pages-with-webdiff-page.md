---
title: 'F0020: Compare two pages with webdiff page'
uid: 01a221ce-0edf-7042-b9ae-36e6ec9fdb05
alias: f0020
state: done
priority: p4
group: page_comparison
complexity: medium
dependencies: [f0006]
acceptance: []
file_refs:
  - webdiff/src/page/
  - cli/src/page.rs
  - cli/src/listing.rs
  - cli/src/options/sub_command.rs
  - cli/tests/page.rs
related: [f0009, f0010, b0003, b0007]
---

# F0020: Compare two pages with webdiff page

**Status:** Done. Step 1 is PR #73, step 2 is PR #74, and step 3 is PR #75.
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

## Decisions

The user decided on 2026-11-30:

- **The listing of a site.** The listing of `webdiff page` (b0024) moves
  to a new command `webdiff crawl <URL>`, one URL on each line, for
  scripts. `webdiff page` only compares.
- **The checks.** The HTTP status, the final URL after the redirects, the
  SEO metadata of f0009, the text of f0010 with its score, and with
  `--screenshots` the screenshots of f0012.
- **The output.** A text summary by default, the JSON report with
  `--format json`, the HTML report with `--format html`, and the word diff
  page of the text with `--content-diff FILE`, as `webdiff site` has.
- **The arguments.** `webdiff page <A> <B>`, with two positional URLs.
  `--url1` and `--url2` are gone: the version is 0.x, so a breaking change
  of the CLI is allowed, and the changelog says so.

## Steps

1. `webdiff crawl <URL>` with the listing, and `webdiff page <A> <B>` with
   the status, the final URL, the SEO metadata, and the text, in the text
   summary and the JSON report. A difference gives exit status 1.
2. The HTML report and `--content-diff FILE`.
3. `--screenshots`.

## Step 1: the comparison, and webdiff crawl

PR #73.

- `webdiff::page` (`webdiff/src/page/`, features `crawl` and `seo`):
  `PageCheck::new(old, new)` fetches the two start URLs at the same time,
  with no crawl. Each page gets the access of its `Site`: the headers, the
  cookies, the credentials of its URL, `resolve`, and the guard of the
  crawl (`crawl::sitemap::client`). The client follows the redirects.
- A body that is not UTF-8 is decoded with `auto_encoder` of spider, as
  the crawl decodes it.
- The metadata and the text are compared only when both pages give a
  2xx status and HTML (a `Content-Type` with `html`, as `is_html` of the
  crawl). `utils::PageResponse` has the `content_type` for this.
- The differences:
  - `status`: the two final statuses differ.
  - `redirect`: only one of the two pages redirects.
  - `content_type`: both pages give a 2xx status, and only one is HTML.
  - `seo`: `seo::compare`, with a mapping of the old URLs: the old page
    itself maps to the new page, so a canonical link to itself is no
    difference. An other URL of the old origin goes through `UrlMapper`
    with the `--map` rules and the `map` of the project file.
  - `content` (feature `content`): `content::compare` of the main texts,
    with the selectors and the threshold (default 0.95) of the project
    file. A text above the threshold but not the same gives a line, and is
    no difference.
- `PageReport::text` and `PageReport::to_json` give the report. The JSON
  report has one entry for each difference, with its `kind`. A `content`
  entry has the diff in the form of the JSON report of `webdiff site`
  (`site::json::content::content_diff`). The text of an SEO difference is
  the same as in `webdiff site` (`site::seo::describe`).
- The CLI: `webdiff page <OLD> <NEW> [--map RULE]... [--format
  text|json] [--output FILE]`. The old page gets the settings of
  `sites.old`, its `basic_auth`, `--old-header`, and `--old-cookie`. A
  difference gives exit status 1. When neither page gives a 2xx status,
  the result is written, and the exit status is 2.
- `webdiff page` does not read `robots.txt`, so the project file gives no
  notice for `ignore_robots`. A failed request gives its cause.
- `webdiff crawl <URL>` has the listing of b0024 (`cli/src/listing.rs`).
  The tests of the listing moved to `cli/tests/listing.rs`.
- The gate also lints and documents the library with `crawl,seo`: a test
  module of b0025 did not compile with no `content` and no `visual`, and
  four doc links needed `content`.

## Step 2: the HTML report and the content diff page

PR #74.

- `PageReport::to_html` and `PageReport::content_html` (`page/html.rs`,
  feature `html`). The templates are in `page/templates/`. The
  environment of the site pages (`site::html::render`) has them, so all
  pages share the style.
- The diff table moved from `_content.html.j2` into the partial
  `_diff.html.j2`, which the site pages and the page pages include.
- The JSON report has the object `content`: the score, the threshold,
  `changed`, the source of each text, `truncated`, and the diff. The diff
  is also there for a text that differs only a little, so the content
  diff page can show it. The `content` entry of `differences` has only
  the score and the threshold.
- `page/json.rs` has the JSON form, so `page/report.rs` stays small.
- The CLI: `--format html` and `--content-diff FILE`. `--output` and
  `--content-diff` must name two files.

## Step 3: the screenshots

PR #75.

- `PageCheck::with_screenshots` takes the `VisualCheck` of `webdiff site`.
  `page/visual.rs` (feature `visual`) launches one Chrome for each page,
  with the access of its site (`site::snapshot::browser_options`). The
  two browsers run at the same time.
- The results are `VisualResults`, with one pair for each width. A width
  that comes again counts once. The images of a pair have a slug of the
  old path, a hash of both URLs, and the width in their name
  (`snapshot::pair_name`), so several comparisons can share a directory.
- A changed width is a difference. A failed screenshot gives a width with
  no comparison and a line on stderr, and is no difference.
- A visual threshold that is not from 0 to 1 is an error before a
  request, as for `webdiff site`.
- The JSON report has `visual: null` when the screenshots were asked for,
  but a page is not a 2xx HTML page.
- The screenshots are taken only when both pages give a 2xx status and
  HTML.
- The text summary, the JSON report (`visual`, and a `visual` entry for
  each changed width), and the HTML report (the section "Screenshots")
  show the results. They use the text and the JSON form of the site check.
- The CLI: `--screenshots`, `--widths`, `--hide`, `--visual-threshold`,
  `--visual-diff DIR`, `--chrome`, and `--no-chrome-sandbox`. The image
  writer of `webdiff site` takes the results, not the site report.

## Acceptance criteria

The fixture sites have more differences on these pages than when the spec
was written (see `fixture-server/sites/README.md`):

- [x] `webdiff page` on `/about.html` of site-a and site-b reports the
      changed title, the changed description, and the changed text (the
      removed paragraph), and no other difference (`cli/tests/page.rs`).
- [x] `webdiff page` on `/contact.html` reports the changed paragraph and
      the missing description.
- [x] `webdiff page` on `/team.html` reports the status 200 and 404.
- [x] Two equal pages give exit status 0, and the JSON report has no entry.
- [x] `webdiff crawl <URL>` lists the pages of a site, as `webdiff page`
      did after b0024 (`cli/tests/listing.rs`).
- [x] The HTML report and `--content-diff` show the differences (step 2,
      `cli/tests/page.rs`).
- [x] `--screenshots` reports a changed look of the page (step 3,
      `cli/tests/screenshots.rs`).
