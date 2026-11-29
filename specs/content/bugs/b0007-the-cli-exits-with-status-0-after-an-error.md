---
title: 'B0007: The CLI exits with status 0 after an error'
alias: b0007
state: resolved
priority: p2
fixed_in: 'PR #16'
affects: cli
file_refs:
  - cli/src/main.rs
related: [f0006, b0006]
uid: 01a21f0e-67d5-7393-960a-c0dcb50aa1c3
---

# B0007: The CLI exits with status 0 after an error

**Status:** Resolved (2026-11-28, PR #16)
**Priority:** P2. A script or a CI job sees success when the run failed
**Affects:** the `webdiff` binary
**Date:** 2026-11-27
**Found by:** a manual run of `webdiff` with no arguments, on `main` at
0c8c620

## Problem

`main` in `cli/src/main.rs` returns `std::process::ExitCode`. The `site`
command (f0004) exits with status 2 after an error. The other error paths
print a message and return `ExitCode::SUCCESS`, so the exit status is 0:

- With no subcommand, `main` prints "No command provided." and returns
  (`main.rs:79`).
- When `Website::build()` fails for `webdiff page`, `main` prints the
  message of `crawl::website` and returns (`main.rs:30-34`).

Also, `main.rs:47` calls `.unwrap()` on the write to stdout. A closed pipe
makes the program panic with exit status 101, not end cleanly.

## Reproduction

```bash
webdiff
echo $?
```

Result: "No command provided." and `0`.

## Fix

- Return exit status 2 for usage errors and failed runs, as f0006 defines
  and as the `site` command does.
- Make the subcommand required, or set `arg_required_else_help`, so clap
  prints the help when the subcommand is missing.
- Treat a broken pipe on stdout as a normal end.
- Add a CLI test for each error path.

## Resolution

- The field `Cli::command` is a required subcommand, with
  `arg_required_else_help`. A run with no arguments prints the help on
  stderr. A run with options but no subcommand gives a usage error. Both
  exit with status 2.
- `webdiff page` moved to `cli/src/page.rs`. It returns an error, and
  `main` exits with status 2, in these cases:
  - The crawl cannot start.
  - The crawl finds no page with a 2xx status, for example on a closed
    port. The first version of the PR missed this case, and the code
    review found it.
  - stdout cannot be written. A closed stdout is not an error.
- `webdiff site` has the exit statuses of f0006 since PR #14.
- `cli/tests/page.rs` tests each error path: no arguments, an option with
  no subcommand, a URL that cannot be parsed, a site that cannot be
  reached, a closed stdout, and a full stdout (`/dev/full`, on Linux only).
  With the old `.unwrap()`, the closed stdout test fails with exit status
  101.
