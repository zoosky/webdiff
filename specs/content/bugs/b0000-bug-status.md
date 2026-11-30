---
title: 'B0000: Bug Status'
alias: b0000
model: tracker
---

Status tracker for all webdiff bug reports. `open` and `in_progress` bugs are
under **Open**. `done`, `resolved`, `superseded`, and `historical` bugs are
under **Closed**. Update this page in the same PR that changes a bug report.

## Open

| ID | Title | Affects |
|----|-------|---------|

## Closed

When a PR resolves a bug, move its row here and add the `fixed_in` value.

| ID | Title | Fixed In |
|----|-------|----------|
| [b0001](b0001-clippy-fails-with-two-lints-in-the-webdiff-crate.md) | Clippy fails with two lints in the webdiff crate | [PR #6](https://github.com/zoosky/webdiff/pull/6) |
| [b0002](b0002-the-cache-feature-does-not-compile.md) | The cache feature does not compile | [PR #6](https://github.com/zoosky/webdiff/pull/6) |
| [b0004](b0004-rust-version-1-85-is-lower-than-the-dependencies-need.md) | rust-version 1.85 is lower than the dependencies need | [PR #6](https://github.com/zoosky/webdiff/pull/6) |
| [b0006](b0006-webdiff-website-creates-an-empty-directory-and-discards-the-scrape.md) | webdiff website creates an empty directory and discards the scrape | [PR #10](https://github.com/zoosky/webdiff/pull/10) |
| [b0012](b0012-a-fast-crawl-loses-pages-and-the-comparison-is-wrong.md) | A fast crawl loses pages, and the comparison is wrong | [PR #12](https://github.com/zoosky/webdiff/pull/12) |
| [b0013](b0013-a-crawl-opens-a-new-tcp-connection-for-almost-each-request.md) | A crawl opens a new TCP connection for almost each request | [PR #12](https://github.com/zoosky/webdiff/pull/12) |
| [b0003](b0003-webdiff-page-panics-because-two-options-use-the-short-flag-u.md) | webdiff page panics because two options use the short flag -u | [PR #16](https://github.com/zoosky/webdiff/pull/16) |
| [b0007](b0007-the-cli-exits-with-status-0-after-an-error.md) | The CLI exits with status 0 after an error | [PR #16](https://github.com/zoosky/webdiff/pull/16) |
| [b0011](b0011-spider-refuses-each-redirect-on-a-loopback-or-private-host.md) | spider refuses each redirect on a loopback or private host | [PR #17](https://github.com/zoosky/webdiff/pull/17) |
| [b0014](b0014-the-redirect-guard-does-not-check-the-resolved-address-of-a-host-name.md) | The redirect guard does not check the resolved address of a host name | [PR #19](https://github.com/zoosky/webdiff/pull/19) |
| [b0015](b0015-a-regex-mapping-rule-with-an-invalid-group-reference-gives-a-wrong-expected-url.md) | A regex mapping rule with an invalid group reference gives a wrong expected URL | [PR #21](https://github.com/zoosky/webdiff/pull/21) |
| [b0019](b0019-a-link-can-send-the-crawl-to-an-other-port-of-the-start-host-or-to-a-proxy-host.md) | A link can send the crawl to an other port of the start host or to a proxy host | [PR #22](https://github.com/zoosky/webdiff/pull/22) |
| [b0005](b0005-four-global-cli-flags-have-no-effect.md) | Four global CLI flags have no effect | [PR #23](https://github.com/zoosky/webdiff/pull/23) |
| [b0008](b0008-a-failed-request-in-fetch-page-html-raw-looks-like-200-ok.md) | A failed request in fetch_page_html_raw looks like 200 OK | [PR #24](https://github.com/zoosky/webdiff/pull/24) |
| [b0009](b0009-fetch-page-html-raw-reports-a-redirect-that-did-not-happen.md) | fetch_page_html_raw reports a redirect that did not happen | [PR #24](https://github.com/zoosky/webdiff/pull/24) |
| [b0010](b0010-fetch-page-html-raw-loses-the-final-url-of-an-error-status.md) | fetch_page_html_raw loses the final URL of an error status | [PR #24](https://github.com/zoosky/webdiff/pull/24) |
| [b0021](b0021-a-crawl-sends-no-basic-auth-after-the-start-url.md) | A crawl sends no Basic Auth after the start URL | [PR #28](https://github.com/zoosky/webdiff/pull/28) |
| [b0016](b0016-the-examples-do-not-do-what-examples-readme-md-describes.md) | The examples do not do what examples/README.md describes | [PR #39](https://github.com/zoosky/webdiff/pull/39) |
| [b0017](b0017-typos-in-the-help-texts-and-dead-metadata-in-the-manifests.md) | Typos in the help texts and dead metadata in the manifests | [PR #41](https://github.com/zoosky/webdiff/pull/41) |
| [b0018](b0018-cargo-test-warns-about-unused-dependencies-of-webdiff-bench.md) | cargo test warns about unused dependencies of webdiff-bench | [PR #43](https://github.com/zoosky/webdiff/pull/43) |
| [b0022](b0022-the-library-warns-about-an-unused-serde-with-only-the-seo-feature.md) | The library warns about an unused serde with only the seo feature | [PR #46](https://github.com/zoosky/webdiff/pull/46) |
| [b0023](b0023-the-sitemap-run-of-from-sitemap-reads-the-start-url-before-its-redirect.md) | The sitemap run of from_sitemap reads the start URL before its redirect | [PR #51](https://github.com/zoosky/webdiff/pull/51) |
| [b0020](b0020-a-crawl-with-a-concurrency-limit-below-4-loses-pages.md) | A crawl with a concurrency limit below 4 loses pages | [PR #62](https://github.com/zoosky/webdiff/pull/62) |
| [b0025](b0025-two-crawl-notices-say-1-urls.md) | Two crawl notices say 1 URLs | [PR #67](https://github.com/zoosky/webdiff/pull/67) |
| [b0024](b0024-webdiff-page-requires-an-unused-url2-and-prints-a-debug-list.md) | webdiff page requires an unused --url2 and prints a debug list | [PR #68](https://github.com/zoosky/webdiff/pull/68) |
