---
title: 'B0007: The CLI exits with status 0 after an error'
alias: b0007
state: open
affects: cli
file_refs:
  - cli/src/main.rs
related: [f0006, b0006]
uid: 01a21f0e-67d5-7393-960a-c0dcb50aa1c3
---

# B0007: The CLI exits with status 0 after an error

**Status:** Open
**Priority:** P2. A script or a CI job sees success when the run failed
**Affects:** the `webdiff` binary
**Date:** 2026-11-27
**Found by:** a manual run of `webdiff` with no arguments, on `main` at
0c8c620

## Problem

`main` in `cli/src/main.rs` returns `()`. Each error path prints a message
and returns normally, so the exit status is 0:

- With no subcommand, `main` prints "No command provided." and returns
  (`main.rs:83-85`).
- When `Website::build()` fails, `configure_website` prints "Failed to build
  website" and returns `None` (`main.rs:26`). The caller then returns
  (`main.rs:51`, `main.rs:78`).

Also, `main.rs:64` calls `.unwrap()` on the write to stdout. A closed pipe
makes the program panic with exit status 101, not end cleanly.

## Reproduction

```bash
webdiff
echo $?
```

Result: "No command provided." and `0`.

## Fix

- Return `std::process::ExitCode` from `main`. Use exit status 2 for usage
  errors and failed runs, as f0006 defines.
- Make the subcommand required, or set `arg_required_else_help`, so clap
  prints the help when the subcommand is missing.
- Treat a broken pipe on stdout as a normal end.
- Add a CLI test for each error path.
