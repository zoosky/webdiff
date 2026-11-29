---
title: 'B0015: A regex mapping rule with an invalid group reference gives a wrong expected URL'
uid: 01a221e8-9a63-7590-bcea-3a279ec0e756
alias: b0015
state: resolved
priority: p2
fixed_in: 'PR #21'
affects: webdiff library, webdiff site
file_refs:
  - webdiff/src/inventory/mapping.rs
related: [f0004]
---

# B0015: A regex mapping rule with an invalid group reference gives a wrong expected URL

**Status:** Resolved (2026-11-28, PR #21)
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
that does not exist with an empty string, and it gives no error. The first
three rules of this table parse, and each gives a wrong path. The last row
shows the correct form:

| Rule | Path | Result | Expected by the user |
|------|------|--------|----------------------|
| `^/a/(.*)$=/b/$2` | `/a/x` | `/b/` | an error: the pattern has 1 group |
| `^/a/(.*)$=/b/$1x` | `/a/x` | `/b/` | an error that says to write `${1}x`. The `regex` crate reads `$1x` as the group named `1x` |
| `^/a/(?<id>.*)$=/b/$idd` | `/a/x` | `/b/` | an error: the group `idd` does not exist |
| `^/a/(.*)$=/b/${1}x` | `/a/x` | `/b/xx` | correct |

The wrong expected URL is not on the new site. So each page under the rule
shows as missing, and its real page shows as new. Nothing tells the user that
the rule is the cause.

## Reproduction

```rust
use webdiff::inventory::MapRule;

let rule: MapRule = r"^/a/(.*)$=/b/$1x".parse().unwrap(); // no error
assert_eq!(rule.apply("/a/x").as_deref(), Some("/b/"));
```

## Fix

- In `MapRule::from_str`, read each reference of TO with the rules of the
  `regex` crate (1.13.2). A run on 2026-11-28 confirmed these rules:
  - `$N`, `$name`, `${N}`, and `${name}` are references. A name has
    letters, digits, and `_`, so `$1_x` is the group `1_x`.
  - `$$` is a literal `$`.
  - A `$` with no name after it stays literal: `/b/$-x` and `/b/x$`.
  - An unclosed `${1x` stays literal. `${}` gives an empty string.
- Refuse a rule with a reference to a group that the pattern does not have
  (`Regex::captures_len`, `Regex::capture_names`), and a rule with `${}`.
  Use a new `RuleError` variant.
- Refuse a reference that the `regex` crate reads with more letters than
  the user probably means, for example `$1x`. The error says to write
  `${1}x`.
- Unit tests for each row of the table above and for each rule of the
  first bullet, and a CLI test of the error.

## Resolution

`MapRule::from_str` checks each group reference of TO, with the rules of
the `regex` crate:

- `pieces` reads TO as `Regex::replace` reads it, with the rules of the
  first bullet of the fix. A property test compares its result with
  `Regex::replace` for random replacement texts. A check of the test: when
  the name rule leaves out `_`, the test fails with the minimal input `$_`.
- `check_references` refuses a reference to a group that the regular
  expression does not have, with `RuleError::UnknownGroup`. This includes
  `${}` and a braced name that does not exist, for example `${1x}`.
- When a reference with no braces starts with the name of a group, the
  error is `RuleError::UnclearReference`. It gives the form with braces:
  `$1x` gives `${1}x`, and `$idd` with the group `id` gives `${id}d`.

The table of the problem gives these results now:

| Rule | Result |
|------|--------|
| `^/a/(.*)$=/b/$2` | `UnknownGroup`: the expression has no group `$2` |
| `^/a/(.*)$=/b/$1x` | `UnclearReference`: write `${1}x` |
| `^/a/(?<id>.*)$=/b/$idd` | `UnclearReference`: write `${id}d` |
| `^/a/(.*)$=/b/${1}x` | `/a/x` becomes `/b/xx` |

The code review of PR #21 found a panic, and four smaller points:

- A braced name with a letter outside ASCII that names no group panicked,
  for example `${grösse}`. The search for a near group sliced the name
  inside a letter. The search now runs only for a name with no braces,
  which has only ASCII bytes.
- `$größe` is the group `gr` and the text `öße`, because a name with no
  braces has only ASCII letters. When the longer name is a group, the
  error now says to write `${größe}`.
- For `$10` with one group, the error says that the group does not exist,
  and gives `${1}0` for the group 1 and the text `0`.
- The property tests did not find the panic. They now build the texts from
  tokens, and a third test builds references with letters outside ASCII.
  With the old search, two of them fail, with the minimal inputs `aö` and
  `${größe}`. The test of the groups now checks both ways: a rule parses
  when, and only when, each reference names a group.
- `cli/README.md` says that the rules for `$` apply to a regular
  expression rule only. A prefix rule uses TO as it is.

Tests:

- Unit tests for each row of the table, for each rule of the parser, for
  letters outside ASCII, and for the error messages.
- Three property tests: the pieces expand as `Regex::replace` does, a
  reference with any name gives no panic, and a rule parses when, and only
  when, each reference names a group.
- `a_rule_with_a_group_that_does_not_exist_is_a_usage_error` in
  `cli/tests/site.rs` checks the exit status 2 and the message.

`cli/README.md` describes the rules for `$` in TO.
