---
title: 'F0007: Describe a migration check in a project file'
alias: f0007
state: proposed
priority: high
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs: []
related: [f0008, f0006]
uid: 01a21f0e-67be-730d-b328-e93bf1f3c2af
---

# F0007: Describe a migration check in a project file

**Status:** Proposed
**Priority:** P2
**Dependencies:** f0004

## Problem

A migration check has many inputs: two sites, mapping rules, include and
exclude patterns, crawl limits, credentials for staging, and thresholds. On
the command line, these inputs are long and difficult to repeat. A team must
be able to commit the check next to the migration plan, and run it the same
way each time.

## Proposal

- webdiff reads a project file: `webdiff.toml` in the current directory by
  default, or the file that `--config <PATH>` names. TOML, because Rust users
  know it from Cargo.
- The file has these sections:
  - `[sites.old]` and `[sites.new]`: the base URL, credentials, and headers.
  - `[[map]]`: the mapping rules of f0004, in order.
  - `[crawl]`: limits, delay, concurrency, include, and exclude (f0008).
  - `[checks]`: the checks to run, and their thresholds (f0006).
- A secret comes from an environment variable, for example
  `${WEBDIFF_NEW_PASSWORD}`. Never write a secret into the file.
- A CLI flag overrides the same value from the file.
- `webdiff init` writes a commented example file.

Example:

```toml
[sites.old]
url = "https://www.old.example"

[sites.new]
url = "https://staging.new.example"
basic_auth = { user = "review", password = "${WEBDIFF_NEW_PASSWORD}" }

[[map]]
prefix = "/de/produkte/"
to = "/de/products/"

[crawl]
limit = 5000
delay_ms = 100
exclude = ["/search", "/cart"]

[checks]
fail_on = ["missing", "broken"]
```

## Acceptance criteria

- [ ] `webdiff site --config webdiff.toml` runs the same check as the
      equivalent command line. A test compares both reports.
- [ ] An unknown key is an error that names the key and its line.
- [ ] A secret placeholder with no environment variable is an error that
      names the variable.
- [ ] `webdiff init` writes a file that `webdiff site --config` accepts.
