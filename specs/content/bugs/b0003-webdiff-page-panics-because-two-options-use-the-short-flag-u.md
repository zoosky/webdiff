---
title: 'B0003: webdiff page panics because two options use the short flag -u'
alias: b0003
state: resolved
priority: p2
fixed_in: 'PR #16'
affects: cli, debug builds
file_refs:
  - cli/src/options/sub_command.rs
related: [b0006, f0004]
uid: 01a21f0e-67d3-7267-b714-fcafd971bce1
---

# B0003: webdiff page panics because two options use the short flag -u

**Status:** Resolved (2026-11-28, PR #16)
**Priority:** P2. The `page` command cannot run in a debug build, not even
with `--help`
**Affects:** the `webdiff` binary, debug builds
**Date:** 2026-11-27
**Found by:** a manual run of `cargo run -p cli -- page --help` on `main` at
0c8c620

## Problem

In `Commands::Page` (`cli/src/options/sub_command.rs`), `url1` and `url2`
both have `#[clap(short, long)]`. clap makes the short flag from the first
letter of the field name, so both options get `-u`.

In a debug build, clap checks the command definition at startup and panics:

```text
Command page: Short option names must be unique for each argument, but '-u'
is in use by both 'url1' and 'url2'
```

No test checks the command definition, so the defect was not found.

## Reproduction

```bash
cargo run -p cli -- page --help
echo $?
```

Result: the panic above and exit status 101.

## Fix

- f0004 replaces the two options with the positional arguments `<OLD>` and
  `<NEW>`, which removes the conflict. Until then, remove `short` from
  `url2`.
- Add a unit test that calls `Cli::command().debug_assert()`. This test
  finds each conflict of this kind in every subcommand.

## Resolution

- `--url2` has no short flag. `-u` stays the short flag of `--url1`.
- The unit test `the_command_line_definition_is_valid` in
  `cli/src/options/args.rs` calls `Cli::command().debug_assert()`. With the
  short flag back on `--url2`, the test fails with the panic text above.
- `cli/tests/page.rs` tests `webdiff page --help` and a crawl of site-a.
