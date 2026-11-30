---
title: 'F0013: Save a crawl as a baseline'
alias: f0013
state: done
priority: p3
group: visual_and_regression
complexity: medium
dependencies: [f0004, f0006]
acceptance: []
file_refs:
  - webdiff/src/site/snapshot/
  - cli/src/snapshot.rs
  - cli/tests/snapshot.rs
  - webdiff/tests/snapshot.rs
related: [f0005, f0012]
uid: 01a21f0e-67c1-7776-a8de-5024c45ef2ee
---

# F0013: Save a crawl as a baseline

**Status:** Done. Step 1 (`webdiff snapshot`, and `snapshot:DIR` in `webdiff site`) is in PR #59, and step 2 (`webdiff redirects --from snapshot:DIR`) is in PR #60.
**Priority:** P3
**Dependencies:** f0004, f0006

## Problem

Today each run needs two live sites. Two cases need a saved state:

1. After the cutover, the old site is gone. The team still needs to compare
   against it, for example to verify the redirects (f0005).
2. A regression check during a redesign compares the site with an earlier
   state of itself.

## Proposal

- `webdiff snapshot <SITE> --output <DIR>` saves a crawl. For each URL, it
  saves the status, the redirect target, the metadata (f0009), the main text
  (f0010), and the screenshots (f0012) when that feature is on.
- A snapshot is a directory. It has a `manifest.json` (webdiff version, date,
  crawl settings, `schema_version`) and one file for each page. So a diff
  tool and git can show the changes between two snapshots.
- Each comparison accepts a snapshot in place of a live site:
  `webdiff site snapshot:./old-2026-11-27 https://www.new.example`.
- webdiff reads a snapshot with an older `schema_version`, or rejects it with
  a message that names the two versions.

## Decisions

The user decided on 2026-11-30:

- **Order.** f0013 comes before f0012, because the regression check of
  f0012 compares with a snapshot, and f0013 needs no Chrome.
- **Page files.** The name of a page file is a slug of its path and a hash
  of its URL, for example `pages/de-produkte_9e2b5f4a3c1d7e60.json`: readable, the
  same for one URL, and safe on a file system that ignores case.
- **Steps.** Two pull requests:
  1. `webdiff snapshot`, and `snapshot:DIR` as the old or the new site of
     `webdiff site`.
  2. `webdiff redirects --from snapshot:DIR`, and the read of an older
     schema version.

## Step 1: the snapshot and the site comparison

- `webdiff::site::snapshot::Snapshot` (`webdiff/src/site/snapshot/`):
  - `Snapshot::take(site).run()` crawls the site as `Check::run` does, with
    the SEO metadata, the main text, and the links and assets of each page,
    and reads `robots.txt` and the sitemap.
  - `write` writes `manifest.json`, one file for each requested URL in
    `pages/`, `robots.txt`, and `sitemap.json`. The pages are sorted. The
    hash of a file name is the 64-bit FNV-1a, the same in each version of
    Rust, and a name that comes again (with no regard to case) gets a
    number.
  - The files go into a new directory next to the target first, which
    takes its place only at the end. So an error leaves an old snapshot as
    it was. `check_output` accepts a new or empty directory, or a snapshot
    with only its own entries and a `manifest.json` of webdiff. The CLI
    calls it before the crawl.
  - A symbolic link is an error, on a write and on a read: a snapshot can
    come from an other person. Each file is created new, so a write never
    follows a link.
  - `read` reads the schema version first, and refuses an other version. A
    file name of the manifest must be a plain name, so a manifest cannot
    name a file outside the snapshot.
  - A snapshot keeps no credentials: each URL has no user name and no
    password, and the headers and the cookies are not in it.
- `Check::with_old_snapshot` and `Check::with_new_snapshot` take a site from
  a snapshot. The check then neither crawls that site nor reads its files.
  With a snapshot of the new site, the link check sends no request.
- `site::files::Files` keeps the `robots.txt` file as it was read, so a
  snapshot can save it.
- The CLI: `webdiff snapshot [URL] --output DIR [--site old|new]`, and
  `snapshot:DIR` as OLD or NEW of `webdiff site`. A line on stderr names
  each snapshot and its time.
  - `--header` and `--cookie` are for the saved site, also with `--site
    old`. Both kinds of flags together, or `--old-header` and
    `--old-cookie` with `--site new`, are errors.
  - The path of `snapshot:DIR` stays as the user wrote it: the parser
    percent-encodes it, so `#`, `?`, and `%` are no URL syntax.
  - A snapshot side gets no settings and no notices of the project file.

## Step 2: the redirect check

- `redirects::Source::Snapshot` (`Source::of("snapshot:DIR")`, with the
  feature `seo`) gives the old URLs of a snapshot: `Snapshot::found_pages`,
  the locations of its pages with a 2xx status on its origin, in the order
  of their URLs. The check sends no request to the old site.
- `webdiff redirects --from snapshot:DIR`, and `redirects.from:
  snapshot:DIR` in the project file. The path of the file has the limits of
  an output path, and it is relative to the directory of the file.
- The results equal those of the live old site, in an other order: the
  report keeps the order of its source, the crawl order of a live site, and
  the URL order of a snapshot.
- `--exclude` and `--include` of the old site apply to the URLs of a
  snapshot, as to a crawl. The read runs in `spawn_blocking`. A source that
  starts with `snapshot:` is a snapshot in each build; with no feature
  `seo`, its read is an error.
- A project file cannot reach a snapshot outside its directory: the real
  path of the directory (`Project::check_inside`) must stay in it, also with
  a trailing `/`, which makes `lstat` follow a link. A link in place of
  `pages` is an error of the read.
- The CLI prints a line with the snapshot and its time
  (`Snapshot::info`), and gives a snapshot source no settings and no
  notices of `sites.old`.
- The proposal also asks for the read of an older `schema_version`, or a
  message that names the two versions. Only the version 1 exists, and
  `Snapshot::read` refuses an other version with such a message (step 1).

## Acceptance criteria

- [x] A comparison of a snapshot against the live fixture site gives the same
      report as the comparison of the two live sites (`webdiff/tests/snapshot.rs`
      and `cli/tests/snapshot.rs`: the JSON report, and the text report).
- [x] Two snapshots of the same fixture content are identical, byte for byte,
      except for the date in the manifest.
