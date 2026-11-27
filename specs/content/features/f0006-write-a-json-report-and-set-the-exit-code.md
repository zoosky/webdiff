---
title: 'F0006: Write a JSON report and set the exit code'
alias: f0006
state: proposed
priority: critical
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs:
  - cli/src/main.rs
related: [b0007, f0014, f0015]
uid: 01a21f0e-67bd-7074-9437-b4586edab97b
---

# F0006: Write a JSON report and set the exit code

**Status:** Proposed
**Priority:** P1. Without it, CI cannot use webdiff
**Dependencies:** f0004

## Problem

webdiff prints Rust debug output (`format!("{:?}", links)`). This format is
not stable and not machine-readable. The CLI also exits with status 0 after
an error (b0007). So a CI pipeline cannot parse the result, and it cannot
fail the build when it finds a difference.

## Proposal

- Each check (f0004, f0005, and later f0009 to f0012) writes its results
  into one report structure that `serde` can serialize.
- `--format json` writes the report as JSON to stdout, or to the file that
  `--output <FILE>` names. The JSON has a `schema_version` field. The docs
  describe the schema.
- The default output is a short console summary: the count of each result
  class, and the first entries of each class that is not `ok`.
- Exit codes:

  | Code | Meaning |
  |------|---------|
  | 0 | No result over the thresholds |
  | 1 | One or more results over the thresholds |
  | 2 | The run failed: invalid input, or a site that cannot be reached |

- `--fail-on missing,broken` names the result classes that give exit code 1.
- Logs go to stderr only, so stdout stays valid JSON.

## Acceptance criteria

- [ ] The JSON report of the fixture comparison matches a committed golden
      file.
- [ ] Each exit code has a CLI test.
- [ ] With `--format json`, stdout contains only the JSON document, also with
      `--verbose`.
