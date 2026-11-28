---
title: 'B0015: A regex mapping rule with an invalid group reference gives a wrong expected URL'
uid: 01a221e8-9a63-7590-bcea-3a279ec0e756
alias: b0015
state: open
affects: webdiff library, webdiff site
file_refs:
  - webdiff/src/inventory/mapping.rs
related: [f0004]
---

# B0015: A regex mapping rule with an invalid group reference gives a wrong expected URL

**Status:** Open
**Priority:** P2. A typo in a rule gives a wrong comparison, with no error
**Affects:** `MapRule` of `webdiff::inventory`, and `webdiff site --map`
**Date:** 2026-11-28
**Found by:** the project review of 2026-11-28
(`specs/content/input/2026-11-28-project-review.md`), checked on `main` at
90a43ec

## Problem

`MapRule::from_str` (`webdiff/src/inventory/mapping.rs:144`) checks the
regular expression of FROM, but it does not check the group references in
TO. `Regex::replace` of the `regex` crate replaces a reference to a group
that does not exist with an empty string, and it gives no error. So these
rules parse, and each gives a wrong path:

| Rule | Path | Result | Expected by the user |
|------|------|--------|----------------------|
| `^/a/(.*)$=/b/$2` | `/a/x` | `/b/` | an error: the pattern has 1 group |
| `^/a/(.*)$=/b/$1x` | `/a/x` | `/b/` | `/b/xx`. The `regex` crate reads `$1x` as the group named `1x` |
| `^/a/(?<id>.*)$=/b/$idd` | `/a/x` | `/b/` | an error: the group `idd` does not exist |
| `^/a/(.*)$=/b/${1}x` | `/a/x` | `/b/xx` | correct |

The wrong expected URL is not on the new site, so each page under the rule
shows as missing, and its real page shows as new. Nothing tells the user that
the rule is the cause.

## Reproduction

```rust
use webdiff::inventory::MapRule;

let rule: MapRule = r"^/a/(.*)$=/b/$1x".parse().unwrap(); // no error
assert_eq!(rule.apply("/a/x").as_deref(), Some("/b/"));
```

## Fix

- In `MapRule::from_str`, read each reference of TO (`$N`, `$name`,
  `${N}`, `${name}`; `$$` is a literal `$`). Refuse a rule with a reference
  to a group that the pattern does not have (`Regex::captures_len`,
  `Regex::capture_names`), with a new `RuleError` variant.
- Refuse a reference that the `regex` crate reads with more letters than
  the user probably means, for example `$1x`. The error says to write
  `${1}x`.
- Unit tests for each row of the table above, and a CLI test of the error.
