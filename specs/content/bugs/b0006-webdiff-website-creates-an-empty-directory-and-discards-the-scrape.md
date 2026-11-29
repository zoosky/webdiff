---
title: 'B0006: webdiff website creates an empty directory and discards the scrape'
alias: b0006
state: resolved
priority: p2
fixed_in: 'PR #10'
affects: cli
file_refs:
  - cli/src/main.rs
  - cli/src/options/sub_command.rs
related: [b0003, b0007, f0004]
uid: 01a21f0e-67d4-7484-addc-4b8adc6bf2c1
---

# B0006: webdiff website creates an empty directory and discards the scrape

**Status:** Resolved (2026-11-28, PR #10). f0004 removes the `website` command
**Priority:** P2. The command does no useful work and leaves a directory
behind
**Affects:** the `webdiff website` command
**Date:** 2026-11-27
**Found by:** a manual run against a closed port on loopback, on `main` at
0c8c620

## Problem

The `website` command (`cli/src/main.rs:66-82`) does these things:

1. It prints "Comparing website: A and B", but it ignores `--domain2`.
2. It creates a directory with the value of `--domain1` as its path
   (`main.rs:73`). For `http://127.0.0.1:9`, `create_dir_all` creates the
   nested directories `http:/127.0.0.1:9` in the current directory. Nothing
   writes into them. The code drops the error of `create_dir_all` with
   `let _ =`.
3. It calls `website.scrape()` (`main.rs:81`) and discards the result.

The help texts of the two options ("stdout all pages links crawled" and
"stdout all pages html crawled") do not describe what they do.

## Reproduction

```bash
cd "$(mktemp -d)"
webdiff website --domain1 http://127.0.0.1:9 --domain2 http://127.0.0.1:9
echo $?
find .
```

Result: exit status 0, and `find` lists `./http:` and `./http:/127.0.0.1:9`.

## Fix

f0004 replaces this command with the site inventory comparison. Until then:

- Remove the directory creation.
- Make the command fail with "not implemented yet" and exit status 2, so it
  does not look like a successful comparison.

## Resolution

f0004 removes the `website` command. The `site` command compares the page
inventory of the two sites, and it creates no directory.
