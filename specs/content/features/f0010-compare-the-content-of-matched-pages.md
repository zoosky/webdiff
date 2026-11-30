---
title: 'F0010: Compare the content of matched pages'
alias: f0010
state: done
priority: p3
group: page_comparison
complexity: high
dependencies: [f0004]
acceptance: []
file_refs:
  - webdiff/src/content/
  - webdiff/src/html.rs
  - webdiff/src/site/content.rs
  - webdiff/src/site/html.rs
  - webdiff/src/site/templates/content.html.j2
  - cli/src/project/sections.rs
related: [f0009, f0012, f0014, f0015]
uid: 01a21f0e-67be-730d-b328-e93e670a5277
---

# F0010: Compare the content of matched pages

**Status:** Done (2026-11-29). Step 1 (the module `webdiff::content`, PR #42), step 2 (the site
check, PR #44), and step 3 (the CLI and the diff page, PR #45).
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

## Decisions

The user decided on 2026-11-29:

- **Extraction (option 1A).** The crawl reads the main text of each page in
  its callback, from the HTML that spider has already, as f0009 does for the
  metadata. It sends no extra request, and it keeps no HTML. The parser is
  `lol_html`, which f0009 uses already.
- **Score (option 2).** The score compares the words of the two texts. Every
  pair whose words differ is in the report, sorted by the score:
  - `changed`: the score is below the threshold (default 0.95).
  - `edited`: the score is at the threshold or above it, and below 1.

  The diff shows the lines, and it marks the changed words in a changed line.
- **Noise (option 3B).** The content check is on by default. `content` is
  not in the default `fail_on`. The report counts the pairs that used the
  `body` fallback, and it gives one notice for them.
- **Mojibake (option 4B).** A general check, not a list of known sequences.
  The report marks a page whose old page has the same problem.
- **Diff page.** The user also asked for a page that marks the diffs, for a
  visual inspection. It is the first part of the HTML report of f0014.

## Design

### The main text of a page

`content::Selectors` has the selectors of one site. Each site has its own,
because a redesign changes the markup.

- `main`: the selector of the content element. The default is `main`. When
  no element matches, the text comes from the whole document (the `body`
  fallback).
- `exclude`: the selectors of the elements to remove from the text, for
  example a cookie banner.
- The extraction always removes the text that a reader does not see as
  text of the page:
  - code: `script`, `style`, `noscript`, and `template`,
  - the title of the document: `title`,
  - the fallback text of embedded content: `video`, `audio`, `iframe`,
    `canvas`, and `object`,
  - the options of a menu: `select` and `datalist`,
  - the hidden elements: `[hidden]`.
- The `body` fallback also removes `header`, `nav`, `footer`, and `aside`.
  A redesign changes these parts first, and with them each page would be
  different.
- `Selectors::new(main)` and `Selectors::with_exclude(exclude)` check each
  selector. So a selector that is not valid is an error before the crawl,
  not a panic of the parser. The parser supports
  type, class, ID, and attribute selectors, `E F`, `E > F`, `:not`, and
  `:nth-child`. It does not support `+`, `~`, and `:has`.

`content::Text::extract(html, &selectors)` gives the text:

- One line for each block element: `p`, `h1` to `h6`, `li`, `td`, `th`,
  `div`, `br`, and the other block elements. So the line diff has real
  lines.
- The HTML entities are decoded as a browser decodes them (see Step 1).
  Each run of white space is one space, and empty lines are removed.
- A no-break space (U+00A0) stays, because it is the last byte of the
  mojibake of some letters. For example, `à` gives `Ã` and U+00A0.
- Each line of a `pre`, `textarea`, or `listing` element is a line of the
  text.
- `Text::source` tells whether the text came from the main selector or from
  the `body` fallback.
- The parse records each text chunk, and each start and end of a block
  element, at its byte position in the HTML. The parser calls no end tag
  handler for an element that closes implicitly, for example a `p` with no
  `</p>`. So the extraction uses no depth counter, which such an element
  would break.
- The text of a page is limited to 512 KiB. The limit cuts the line that
  passes it, and `Text::truncated` tells when the limit cut the text.
- The parse keeps at most 2 MiB of raw text for each page. It does not keep
  the text of a removed element, for example a large script.

### The comparison of a pair

`content::compare(&old, &new)` gives a `Comparison`:

- `score`: the similarity of the words of the two texts, from 0 to 1
  (the diff ratio of `similar`). Two texts with the same words have the score
  1, also when their lines differ. So a pair with other markup and the same
  text is not in the report.
- The comparison ignores the characters that a reader does not see: the
  soft hyphen, the zero width space, the word joiner, and U+FEFF.
- `diff`: the changed lines, in hunks with two lines of context. A changed
  line has spans, and each span tells whether its words changed. A removed
  line with no changed span has all its words in the new text, for example
  in a merged paragraph.
- A deadline limits the time of each diff. The diff has at most 200 lines
  for each pair, and `Diff::truncated` tells when the limit cut it.

### Mojibake

`Text::mojibake()` gives the mojibake of a text. It does the check of the
tool ftfy:

- A run of characters of Latin-1 or Windows-1252 that gives valid UTF-8 when
  it is encoded back to its bytes is mojibake. For example, "GrÃ¶ÃŸe" gives
  "Größe".
- Each U+FFFD (the replacement character) is a finding too.

Each finding has its line, the broken text, and the repaired text when the
check knows it. The check runs on each page of the new site, also on a new
page. A finding gives `fail_on: content` only when the old page of the pair
does not have mojibake.

### The site check and the report (step 2)

- The crawl reads the text with `Crawler::with_content(selectors)`, as it
  reads the metadata with `with_metadata()`.
- `site::Site` gets the selectors of its site. `site::Options` gets the
  threshold.
- `FailClass::Content` counts the `changed` pairs and the mojibake that the
  old page does not have.
- The JSON report gets `results.content`: the `changed` and `edited` pairs
  with their score and diff, the mojibake, and the count of the pairs with
  the `body` fallback. The text output lists the pairs with their score.

### The diff page (step 3)

- `site::Report::content_html()` gives one self-contained HTML page. It has
  inline CSS, and it makes no external request.
- For each pair, sorted by score: the two URLs, the score, and the diff.
  The page shows a removed word as struck-through text on a red background,
  and an added word as underlined text on a green background. A label tells
  each line as removed or added, so the page does not use color only.
- A section lists the mojibake, with the broken text marked.
- The template is MiniJinja 3, embedded with `include_str!`. It reads the
  data of the JSON report and computes nothing, as f0003 defines. f0014
  then adds the other sections of the HTML report.
- The CLI writes the page with `--content-diff <FILE>`, or with the key
  `site.content_diff` of the project file.

### Options of the CLI and the project file (step 3)

- `sites.old.content` and `sites.new.content`: `main_selector` and
  `exclude`, for each site.
- `content.threshold`: the threshold of `changed`, from 0 to 1.
- `fail_on` accepts `content`.

### Steps

1. The module `webdiff::content`, behind the new Cargo feature `content`
   (on by default): the extraction, the comparison, and the mojibake check,
   with unit tests and property tests.
2. The site check: the crawl, `FailClass::Content`, the JSON report, the
   text output, and the fixtures.
3. The CLI: the options, the project file, the diff page, and the docs.

## Step 1: the module webdiff::content (PR #42)

The module `webdiff::content` has the extraction, the comparison, and the
mojibake check, behind the feature `content`, on by default. `webdiff site`
does not use it yet.

- `Selectors`, `Text`, `Source`, `compare`, `Comparison`, `Diff`, `Hunk`,
  `DiffLine`, `LineKind`, `Span`, `Mojibake`, and `MojibakeKind`. A selector
  that is not valid is `Error::Selector`.
- The new crate `similar` 3 gives the diff and the score. It has no
  dependencies with the features that webdiff uses.
- The decode of the HTML entities and the collapse of white space moved
  from `seo` to the crate-private module `html`, because `seo` and
  `content` both use them. The decode now follows the HTML standard:
  - A legacy entity needs no semicolon, for example `&copy 2020`. In an
    attribute, it stays as it is before a letter, a digit, or `=`. So the
    URL `?a=1&copy=2` keeps its parameter.
  - A numeric reference needs no semicolon. A reference from 0x80 to 0x9F
    gives the character of Windows-1252, for example `&#146;` gives `’`.
  - The reference 0, a surrogate, or a value above 0x10FFFF gives U+FFFD.
- The mojibake check has two rules against false findings:
  - Each repaired character must be of a usual class: a Latin, Greek, or
    Cyrillic letter, a symbol, punctuation, a CJK or Hangul character, or
    an emoji. German "Straß“" gives the bytes of an NKo character, so it
    is no finding.
  - A repaired text of one CJK or Hangul character is no finding. "café…”"
    gives the bytes of one CJK character.
- The quality gate lints the library with the feature `content` alone, and
  builds its docs with it.

## Step 2: the site check (PR #44)

`webdiff site` compares the main text of each matched page pair, and finds
the mojibake of the new site. The CLI has no option for it yet: step 3 adds
the options, the class `content` of `--fail-on`, and the diff page.

- `Crawler::with_content(selectors)` reads the text of each HTML page with a
  2xx status into `Crawl::content`, as `with_metadata` reads the metadata.
- `Check::with_selectors(old, new)` gives the selectors of each site, and
  `Check::with_content_threshold` the threshold. A threshold outside 0 to 1
  is `Error::Threshold`, before a request. Builder methods keep the feature
  `content` additive: `Site` and `Options` get no field that only exists
  with the feature, so a struct literal of them still compiles.
- The comparison of the texts runs in `spawn_blocking`, not on a thread of
  the async runtime. The report keeps no text of a page, only the results.
- The crawl reads the HTML of each page one time, for the metadata and for
  the text.
- `site::content::Results` has the `changed` and `edited` pairs, the
  mojibake, and the counts `compared` and `fallback`. `Report::content`
  gives them.
- `FailClass::Content` counts the `changed` pairs and the pages with
  mojibake that their old pages do not have. A page counts when one of its
  broken texts is not on an old page, also when the old page has other
  mojibake.
- When no element matches the main selector for some pairs, the check gives
  the notice `Notice::ContentFallback`.
- The JSON report has `summary.content` and `results.content`. The text
  output has `content` lines, and the count `Content: N` in its last line.
- The fixtures have two new differences: a removed paragraph in
  `/about.html`, and other markup with the same text in `/de/products/`.

The fixture comparison gives 6 `changed` pairs and the mojibake of
`/faq.html`. The pair of `/de/produkte/` and `/de/products/` has the score
1, so it is no result.

## Step 3: the CLI and the diff page (PR #45)

- `--fail-on content` gives exit status 1 for a `changed` pair, or for a
  page with mojibake that its old page does not have.
- `--content-diff <FILE>`, or `site.content_diff` of the project file,
  writes the content diff page. A path of the project file must stay in its
  directory, as `site.output` must.
- The project file has `sites.old.content` and `sites.new.content`, with
  `main_selector` and `exclude`, and `content.threshold`. A selector that is
  not valid, and a threshold outside 0 to 1, are errors with their position
  in the file.
- The fallback notice of the CLI names `main_selector` of the project file.
- The page is `site::Report::content_html`, behind the new Cargo feature
  `html` (on by default). The feature also turns on `crawl`, `seo`, and
  `content`, so `content` alone needs no template engine. f0014 can add the
  other sections of the HTML report to it.
- The template is MiniJinja 3 (`minijinja` with the features `serde` and
  `builtins`), embedded with `include_str!`. It reads the JSON report and
  computes nothing. An undefined value is an error, and a test renders the
  page of the fixture sites.

The page of the fixture sites shows the fixture differences:

- "Friday." is marked as removed, and "Saturday." as added.
- The removed paragraph of `/about.html` is struck through.
- "Ã¶ÃŸ" is marked in its line of `/faq.html`.

The page has no script, style sheet, image, or other resource.

The code review of PR #45 gave these changes:

- The start URLs of the page are text, not links. A start URL with
  credentials shows `***` in place of its password, and a link would send
  it.
- Each section of the page has at most 500 pairs (`site::MAX_PAGE_PAIRS`).
  The page takes its numbers from the library, not from the template.
- `--content-diff` and `--output` cannot name the same file, and a path
  that is a directory is an error before the crawl.
- An `exclude` selector that is not valid is an error at its own line.
- The notices and the crawled sites of `site/mod.rs`, and the content
  readers of the project file, moved into their own modules (rule 10).

## Out of scope

- Unicode normalization (NFC). Two texts with the same characters in other
  forms show as different. No crate for it is in the tree of the library.
- The text of attributes, for example `alt` and `title`.
- A detection of the main content without a selector, for example the
  method of Readability. It can choose other parts of the old and the new
  template, and give false diffs.

## Acceptance criteria

- [x] The fixture pair with a removed paragraph is reported, with the diff of
      that paragraph.
- [x] A pair with different markup and the same text has the score 1.
- [x] A fixture page with mojibake is reported.
- [x] The content diff page marks the removed and added words, and it opens
      with no network access.
