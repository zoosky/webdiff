---
title: 'B0005: Four global CLI flags have no effect'
alias: b0005
state: open
affects: cli
file_refs:
  - cli/src/options/args.rs
  - cli/src/crawl.rs
related: [f0008]
uid: 01a21f0e-67d4-7484-addc-4b898a48d508
---

# B0005: Four global CLI flags have no effect

**Status:** Open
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
