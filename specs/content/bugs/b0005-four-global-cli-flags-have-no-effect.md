---
title: 'B0005: Four global CLI flags have no effect'
alias: b0005
state: resolved
priority: p2
fixed_in: 'PR #23'
affects: cli
file_refs:
  - cli/src/options/args.rs
  - cli/src/crawl.rs
  - fixture-server/src/tls.rs
  - cli/tests/flags.rs
  - cli/src/site.rs
  - cli/src/report.rs
related: [f0008]
uid: 01a21f0e-67d4-7484-addc-4b898a48d508
---

# B0005: Four global CLI flags have no effect

**Status:** Resolved (2026-11-28, PR #23)
**Priority:** P2. A user who sets `--limit` to protect a server still gets
a full crawl
**Affects:** the `webdiff` binary
**Date:** 2026-11-27
**Found by:** a code review of `main` at 0c8c620

## Problem

`Cli` (`cli/src/options/args.rs`) declares seven global flags.
`crawl::website` (`cli/src/crawl.rs:34`) applies only two of them: `--tld`
(line 37) and `--delay` (line 40). No code reads these four:

- `--limit`
- `--depth`
- `--blacklist-url`
- `--accept-invalid-certs`

clap parses them, and the program ignores them. The help does not say so.

The help text of `--verbose` said "Print page visited on standard output",
but the logs go to stderr. f0006 (PR #14) corrected it.

## Reproduction

Read `website` in `cli/src/crawl.rs:34-46`. The fields `cli.limit`,
`cli.depth`, `cli.blacklist_url`, and `cli.accept_invalid_certs` do not occur
in the CLI.

## Fix

- Apply each flag to the `spider` `Website`. f0008 defines the full set of
  crawl controls, so fix this bug as the first step of f0008.
- `crawl::crawl` gives `spider` a blacklist of the guard (b0019). Add the
  patterns of `--blacklist-url` to it. Do not replace it. `refuse_links`
  checks all the patterns, because `spider` ignores the whole blacklist
  when one pattern is not valid.
- Add a test for each flag against the fixture server of f0002. For example,
  `--limit 3` requests no more than three pages.

## Resolution

`crawl::prepare_with` applies the four flags to the `spider` `Website`:

| Flag | `spider` | Behavior |
|------|----------|----------|
| `--limit <N>` | `with_limit` | The crawl of each site requests at most N pages. N must be 1 or more, because 0 means no limit in `spider` |
| `--depth <N>` | `with_depth` | The crawl requests no URL with more than N path segments. 0 means no limit, and the default of `spider` is 25 |
| `--blacklist-url <REGEX>` | the blacklist of b0019 | One regular expression for each value, and the option is repeatable. A pattern that is not valid is a usage error |
| `--accept-invalid-certs` | `with_danger_accept_invalid_certs` | `configure_http_client_builder` reads the setting, so `prepare_with` sets it first |

Three points came from the tests:

- `--depth` of `spider` counts the path segments of a URL, not the links
  from the start page. `is_over_inner_depth_budget` in `spider` 2.54.2
  counts `/a/b/c.html` as 3. The help text, `cli/README.md`, and the
  changelog say so. A depth by links needs a design, and f0008 records it.
- The old help text of `--blacklist-url` said "comma separated". A regular
  expression can contain a comma, for example `{1,3}`. So each value is
  one expression. The flag had no effect before, so no user depends on
  the old form.
- `crawl::refuse_links` adds the patterns of the user to the patterns of
  the guard, and it compiles all of them before the crawl.

Tests (`cli/tests/flags.rs`), each against two fixture servers:

- `--limit 2`: each server receives at most 2 requests. `--limit 0` is a
  usage error.
- `--depth 2`: each server receives `/` and `/a/one.html`, but not
  `/a/b/two.html`. With no `--depth`, the crawl requests each page.
- `--blacklist-url /nothing/ -b /a/b/`: the crawl does not request
  `/a/b/two.html`. The pattern `(` is a usage error.
- An HTTPS site with a self-signed certificate: with no flag, the crawl
  fails, and the server receives no request. With
  `--accept-invalid-certs`, the crawl requests each page.
- Each of these tests fails when `prepare_with` or `refuse_links` does not
  apply its flag (checked).

For the HTTPS test, the fixture server has a new option,
`Options::tls`. It makes a self-signed certificate with `rcgen` at each
start, so no private key is in the repository.

The code review of PR #23 found these points, and the PR closes them:

- **A crawl that stops at `--limit` is partial.** The two crawls reach
  different pages, so a page on both sites can show as missing or new.
  The text report and stderr now say that the crawl stopped at the limit.
  The JSON report has `sites.*.limit_reached` and `options.limit`. The
  exit status still follows `--fail-on`. f0008 records the open question
  of the exit status.
- **`--blacklist-url` also applies to redirects.** The redirect policy of
  the guard refuses a redirect to a URL that matches a pattern.
- **A pattern that matches the start URL** is an error that names the
  pattern. `get_url_parsed` of `spider` has no path, so the check uses the
  start URL as the user gave it. A crawl that does not start gives its
  reason, with no advice about the URL (`Crawl::failure_message`).
- **The TLS fixture wrote `http://`** into `{{origin}}` and into the
  redirect targets. `AppState` now has the scheme. A task for each
  connection does the TLS handshake, so a client that sends nothing does
  not stop the other connections.
- **`--depth`:** the review said that the limit grows with the path of the
  start URL. A test showed that it does not: `spider` counts the segments
  of `domain_parsed`, which has no path. The crawl always requests the
  start URL, and the docs now say so.
- `--accept-invalid-certs` applies to both sites. The help text and
  `cli/README.md` say so. f0008 plans the options for one site.
- The value names of `--help` (`<N>`, `<REGEX>`, `<MS>`) match the README,
  and the new text has no phrasal verbs.
- The tests check the exit status and the messages. The test of
  `--limit 2` checks exactly two requests for each server.
