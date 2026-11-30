---
title: 'F0024: Parse each page one time and compare the page pairs in parallel'
uid: 01a22977-3250-71b4-8d68-88b530553a1d
alias: f0024
state: done
priority: p3
group: page_comparison
complexity: low
dependencies: [f0010]
acceptance: []
file_refs:
  - webdiff/src/crawl/page.rs
  - webdiff/src/html.rs
  - webdiff/src/seo/mod.rs
  - webdiff/src/content/extract.rs
  - webdiff/src/site/content.rs
related: [f0009, f0010]
---

# F0024: Parse each page one time and compare the page pairs in parallel

**Status:** Done (2026-11-29, PR #48)
**Priority:** P3. A site comparison gets faster, and nothing else changes
**Dependencies:** f0010

## Problem

The code reviews of f0010 (PR #44) found two costs of the content check:

- The crawl parsed the HTML of each page two times: one time for the SEO
  metadata (f0009), and one time for the main text (f0010).
- `Check::run` compared the text of the page pairs one after the other, on
  one thread. A pair can take up to about two seconds, so a large site with
  many changed pages took long.

## Proposal

- One parse of each page gives the metadata and the main text: the crawl
  gives the handlers of both parsers to one run of `lol_html`.
- The comparison of the page pairs runs on as many threads as the machine
  has. The results stay the same for each number of threads.

## Result

- `seo::MetadataParser` and `content::TextParser` (both crate-private) give
  the handlers of their parse, and read the result after it.
  `Metadata::parse` and `Text::extract` run their parser alone, as before.
- `html::rewrite` runs one parse with the handlers of one parser or more.
  The new module `crawl::page` gives the crawl one parse for each page.
- `site::content` compares the pairs with `parallel_map`: scoped threads of
  the standard library, with no new dependency. Each thread takes the next
  pair from a shared counter, so a slow pair does not delay a whole share
  of the pairs. The outcomes stay in the order of the pairs. The check for
  mojibake of the new pages uses it too.
- Tests:
  - One parse gives the same metadata and text as the two parses, on four
    pages.
  - The results are the same on 1, 2, 4, 7, and 64 threads.
  - `parallel_map` keeps the order, and a panic of an item is a panic of
    the map.

## Changes from the code review (PR #48)

- The score has no time limit now. Before, the diff of the score stopped
  after one second and gave a lower score. A pair on a slow core could
  then change from `edited` to `changed`, and with it the exit status of
  `--fail-on content`. More threads made this more likely.
  - Up to 10,000 words of the two texts together
    (`content::MAX_EXACT_WORDS`), the score comes from a minimal diff of
    the words, with no time limit.
  - Above that, the score counts the words that the two texts have in
    common, in any order: two times the words in common, by the words of
    both texts.
  - Only the diff of the lines, which the report shows, keeps its time
    limit.
- `parallel_map` starts its threads with `std::thread::Builder`. When the
  system gives no new thread, the threads that started do the work, and
  the current thread always works too. Before, a refused thread was a
  panic of the check.
- When an item panics, the other threads take no more items.
- `Check::with_content_threads` gives the number of threads, for a program
  that runs other work at the same time.
- The merge of the outcomes matches each `Class` again, so a new class is
  a compile error, not an `edited` pair.

## Measurements

A release build on the machine of the developer (28 threads), with
temporary timing tests that are not in the repository:

| Work | Before | After |
|------|--------|-------|
| The parse of one page of 36 KB, metadata and text | about 590 µs | about 555 µs |
| The comparison of 2,000 changed page pairs of 60 lines | 154 ms | 51 ms |

- The one parse saves about 6 percent: the tokenizer share of the metadata
  parse. The metadata parse alone takes about 53 µs.
- The text extraction takes about 540 µs, 90 percent of the parse. A
  faster hash of the chunk positions saved only 3.5 percent, so the change
  does not have it. A profile of the text extraction is the next step.
- The comparison is 3 times faster. The merge of the results stays on one
  thread.

## Out of scope

- A faster text extraction. See the measurements.
- A benchmark of the content check in `webdiff-bench`. The generated sites
  of the benchmark have almost no changed text, so they do not show the
  comparison.
