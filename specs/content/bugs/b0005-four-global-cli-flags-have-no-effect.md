---
title: 'B0005: Four global CLI flags have no effect'
alias: b0005
state: open
affects: cli
file_refs:
  - cli/src/options/args.rs
  - cli/src/main.rs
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
`configure_website` (`cli/src/main.rs:14`) applies only two of them:
`--tld` (line 17) and `--delay` (line 20). No code reads these four:

- `--limit`
- `--depth`
- `--blacklist-url`
- `--accept-invalid-certs`

clap parses them, and the program ignores them. The help does not say so.

The help of `--verbose` says "Print page visited on standard output". The
flag turns on `info` logs through `env_logger`, which writes to stderr.

## Reproduction

Read `configure_website` in `cli/src/main.rs:14-30`. The fields `cli.limit`,
`cli.depth`, `cli.blacklist_url`, and `cli.accept_invalid_certs` do not occur
in the file.

## Fix

- Apply each flag to the `spider` `Website`. f0008 defines the full set of
  crawl controls, so fix this bug as the first step of f0008.
- Correct the help text of `--verbose`.
- Add a test for each flag against the fixture server of f0002. For example,
  `--limit 3` requests no more than three pages.
