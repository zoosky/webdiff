---
title: 'B0017: Typos in the help texts and dead metadata in the manifests'
uid: 01a221e8-9a75-70a7-85ce-6239b2e1719f
alias: b0017
state: resolved
priority: p3
affects: cli, webdiff crate, webdiff_examples
fixed_in: 'PR #41'
file_refs:
  - cli/src/options/args.rs
  - webdiff/Cargo.toml
  - examples/Cargo.toml
  - cli/tests/page.rs
related: [b0005, f0016]
---

# B0017: Typos in the help texts and dead metadata in the manifests

**Status:** Resolved (2026-11-29, PR #41)
**Priority:** P3. The typos show in `webdiff --help` and on crates.io
**Affects:** the help of `webdiff`, and the manifests of `webdiff` and
`webdiff_examples`
**Date:** 2026-11-28
**Found by:** the project review of 2026-11-28
(`specs/content/input/2026-11-28-project-review.md`), checked on `main` at
90a43ec

## Problem

- Typos in the help texts of `cli/src/options/args.rs`: "milli seconds"
  (line 21, `--delay`), "Comma seperated" (line 27, `--blacklist-url`), and
  "certficates" (line 33, `--accept-invalid-certs`).
- The keyword `url_ckecker` in `webdiff/Cargo.toml:10` and
  `examples/Cargo.toml:10`. crates.io shows the keywords of `webdiff`.
- The `[badges]` table with `maintenance = { status = "as-is" }` in
  `webdiff/Cargo.toml:17` and `examples/Cargo.toml:18`. The Cargo reference
  (<https://doc.rust-lang.org/cargo/reference/manifest.html>) says:
  "crates.io previously displayed badges next to a crate on its website, but
  that functionality has been removed. Packages should place badges in its
  README file". The README has the badges since f0018.

The help texts of `--limit` and `--depth` describe a behavior that does not
exist. b0005 records that these flags have no effect.

## Reproduction

```bash
webdiff --help | grep -E "milli seconds|seperated|certficates"
grep -n "url_ckecker\|\[badges\]" webdiff/Cargo.toml examples/Cargo.toml
```

## Fix

- Correct the three typos. When the fix of b0005 writes new help texts for
  these flags, keep them.
- Replace `url_ckecker` with a real keyword, for example `migration` or
  `website-diff`. A crates.io keyword has at most 20 characters, of letters,
  digits, `_`, `-`, and `+`.
- Remove the two `[badges]` tables. `examples` has `publish = false`, so its
  metadata is not on crates.io at all.

## Resolution

- The fix of b0005 (PR #23) wrote new help texts for `--exclude` and
  `--accept-invalid-certs`, so "seperated" and "certficates" were gone.
  PR #41 corrects the help of `--delay`: "The wait between two requests of
  a crawl, in milliseconds".
- PR #41 also replaces the help of `--tld`, "Allow all tlds for domain.".
  The option does not crawl the other top-level domains of the start host.
  spider 2.54.2 follows a link to each host with the same root domain: the
  last two labels of the host. So `www.example.com` gives each host that
  ends in `.example.com`, and `www.example.co.uk` gives each host that ends
  in `.co.uk`. The help, `crawl::Options::tld`, `cli/README.md`, the project
  template, and the message of `NotStarted::CredentialsWithTld` say so now.
- The keywords of `webdiff` are `crawler`, `website`, `migration`, `seo`,
  and `redirect`. crates.io permits at most five. The category
  `command-line-utilities` is gone: the library has no command.
- The two `[badges]` tables are gone. The examples crate has
  `publish = false`, so it has no keywords, no categories, and no
  documentation link now.
- `cli/tests/page.rs` checks that `webdiff --help` has none of the typos.
