---
title: 'F0006: Write a JSON report and set the exit code'
alias: f0006
state: done
priority: p1
group: migration_check
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs:
  - cli/src/main.rs
  - cli/src/site.rs
  - cli/src/report.rs
  - cli/src/options/sub_command.rs
  - cli/tests/report.rs
  - cli/tests/data/site-report.json
related: [b0007, f0014, f0015]
uid: 01a21f0e-67bd-7074-9437-b4586edab97b
---

# F0006: Write a JSON report and set the exit code

**Status:** Done (2026-11-28, PR #14)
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

- [x] The JSON report of the fixture comparison matches a committed golden
      file.
- [x] Each exit code has a CLI test.
- [x] With `--format json`, stdout contains only the JSON document, also with
      `--verbose`.

## Result

Delivered in PR #14 on 2026-11-28, for the `site` command (f0004). f0005 and the
later checks add their results to the same report.

- `webdiff site` has three new options:
  - `--format text|json`. `text` is the default.
  - `--output <FILE>` writes the result into a file, in either format, and
    nothing to stdout.
  - `--fail-on <CLASSES>`: `missing`, `new`, or both, separated by commas.
    The default is `missing`. `none` gives exit status 0 for each complete
    comparison. Do not use it with an other class.
- Exit status: 0, 1 when a class of `--fail-on` has an entry, and 2 for a
  failed run. With 1, a line on stderr names the classes and their counts.
- The JSON report (`cli/src/report.rs`) has the schema version 1:
  `tool`, `command`, `sites`, `options`, `summary`, `fail_on`, `failed`, and
  `results` with `matched`, `missing`, and `new`. `cli/README.md` describes
  each field. The report hides passwords, as the text output does.
- The report type is in the CLI. f0015 moves it into the library with the
  other public types.
- The text output lists the first 20 entries of each class, and a line
  with the number of the other entries.
- The `page` command and a run without a subcommand still exit with status
  0 after an error. b0007 records these cases, and b0003 blocks a test of
  `page`.
- Tests:
  - 8 tests in `cli/tests/report.rs`: the golden file, JSON only on stdout
    with `--verbose`, `--output`, a missing output directory, a repeated
    class, and the exit statuses 0, 1, and 2.
  - The list limit in `cli/tests/large_site.rs`. The golden file test
  replaces the random origins of the fixture servers and the version.
  `WEBDIFF_UPDATE_GOLDEN=1` writes the golden file again.
