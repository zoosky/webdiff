---
title: 'F0000: Feature Status Overview'
alias: f0000
model: tracker
---

Status tracker for all webdiff feature specifications, organized by group.
The counts above come from the `state` field of each spec, so they are
always current. The tables below are written by hand: update them in the
same PR that changes a spec.

**Legend:**

- Done -- the feature is shipped
- In Progress -- work has started
- Open -- accepted, but work has not started
- Proposed -- under consideration, not yet accepted
- Superseded -- replaced by another spec

---

## Foundation

CI, tests, and a clean library: the base for every other feature.

| Feature | Title | Status | Priority |
|---------|-------|--------|----------|
| [f0001](f0001-run-the-quality-gate-in-ci.md) | Run the quality gate in CI | Done | P2 |
| [f0002](f0002-test-against-a-local-fixture-site.md) | Test against a local fixture site | Done | P2 |
| [f0003](f0003-remove-dead-code-and-unused-dependencies.md) | Remove dead code and unused dependencies | Done | P2 |
| [f0018](f0018-upgrade-the-project-to-rust-1-100.md) | Upgrade the project to Rust 1.100 | Done | P1 |

**Progress: 4/4 done**

---

## Migration check

The smallest useful product: compare two sites, verify redirects, report to people and CI.

| Feature | Title | Status | Priority |
|---------|-------|--------|----------|
| [f0004](f0004-compare-the-page-inventory-of-two-sites.md) | Compare the page inventory of two sites | Done | P1 |
| [f0005](f0005-verify-the-redirects-of-the-old-urls.md) | Verify the redirects of the old URLs | Done | P2 |
| [f0006](f0006-write-a-json-report-and-set-the-exit-code.md) | Write a JSON report and set the exit code | Done | P1 |
| [f0007](f0007-describe-a-migration-check-in-a-project-file.md) | Describe a migration check in a project file | Done | P2 |
| [f0008](f0008-control-the-crawl-and-reach-a-staging-site.md) | Control the crawl and reach a staging site | Done | P2 |
| [f0021](f0021-write-a-driller-plan-from-the-urls-of-a-check.md) | Write a driller plan from the URLs of a check | Done | P3 |
| [f0022](f0022-mark-the-pages-that-robots-txt-disallows-in-the-report.md) | Mark the pages that robots.txt disallows in the report | Done | P3 |

**Progress: 7/7 done**

---

## Page comparison

Checks on each matched page pair.

| Feature | Title | Status | Priority |
|---------|-------|--------|----------|
| [f0009](f0009-compare-the-seo-metadata-of-matched-pages.md) | Compare the SEO metadata of matched pages | Done | P2 |
| [f0010](f0010-compare-the-content-of-matched-pages.md) | Compare the content of matched pages | Done | P3 |
| [f0011](f0011-check-the-links-and-assets-of-the-new-site.md) | Check the links and assets of the new site | Done | P3 |
| [f0023](f0023-compare-robots-txt-and-the-sitemaps-of-two-sites.md) | Compare robots.txt and the sitemaps of two sites | Done | P2 |
| [f0020](f0020-compare-two-pages-with-webdiff-page.md) | Compare two pages with webdiff page | In Progress | P4 |
| [f0024](f0024-parse-each-page-one-time-and-compare-the-page-pairs-in-parallel.md) | Parse each page one time and compare the page pairs in parallel | Done | P3 |

**Progress: 5/6 done**

---

## Visual and regression

Screenshots, saved baselines, and a report for people.

| Feature | Title | Status | Priority |
|---------|-------|--------|----------|
| [f0012](f0012-compare-screenshots-of-matched-pages.md) | Compare screenshots of matched pages | Done | P3 |
| [f0013](f0013-save-a-crawl-as-a-baseline.md) | Save a crawl as a baseline | Done | P3 |
| [f0014](f0014-write-an-html-report.md) | Write an HTML report | Done | P3 |
| [f0026](f0026-screenshots-in-the-project-file-and-of-a-live-old-site.md) | Screenshots in the project file and of a live old site | Proposed | P4 |

**Progress: 3/4 done**

---

## Library and distribution

A public API, releases, user documentation, and the performance record across releases.

| Feature | Title | Status | Priority |
|---------|-------|--------|----------|
| [f0015](f0015-define-the-public-library-api.md) | Define the public library API | Done | P2 |
| [f0016](f0016-release-binaries-and-publish-to-crates-io.md) | Release binaries and publish to crates.io | Done | P3 |
| [f0017](f0017-write-the-user-documentation.md) | Write the user documentation | Done | P3 |
| [f0019](f0019-benchmark-the-cli-and-the-library-across-releases.md) | Benchmark the CLI and the library across releases | Done | P2 |
| [f0025](f0025-build-the-linux-binaries-with-no-openssl.md) | Build the Linux binaries with no OpenSSL | Done | P3 |
| [f0028](f0028-measure-the-speed-of-the-static-musl-binary.md) | Measure the speed of the static musl binary | Proposed | P4 |
| [f0029](f0029-decide-the-yank-of-webdiff-0-1-0.md) | Decide the yank of webdiff 0.1.0 | Proposed | P4 |

**Progress: 5/7 done**

---

## Summary

| Group | Done | In Progress | Open or Proposed |
|-------|------|-------------|------------------|
| Foundation | 4 | 0 | 0 |
| Migration check | 7 | 0 | 0 |
| Page comparison | 5 | 1 | 0 |
| Visual and regression | 3 | 0 | 1 |
| Library and distribution | 5 | 0 | 2 |
| **Total** | **24** | **1** | **3** |
