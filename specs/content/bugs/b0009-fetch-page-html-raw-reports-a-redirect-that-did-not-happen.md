---
title: 'B0009: fetch_page_html_raw reports a redirect that did not happen'
uid: 01a21f6f-3ed7-7244-bf49-6519e3145809
alias: b0009
state: open
affects: webdiff library
file_refs:
  - webdiff/src/utils/mod.rs
related: [b0008, b0010, f0005, f0015]
---

# B0009: fetch_page_html_raw reports a redirect that did not happen

**Status:** Open
**Priority:** P2. A redirect check (f0005) would report a redirect for each
URL that is not in the normalized form
**Affects:** the public function `webdiff::utils::fetch_page_html_raw`
**Date:** 2026-11-28
**Found by:** `/code-review` of PR #9, then a run against the fixture
server

## Problem

`fetch_page_html_raw` (`webdiff/src/utils/mod.rs:21`) sets `final_url` when
`target_url != u` (`mod.rs:28`). `target_url` is the string that the caller
gave. `u` is the URL of the response, which reqwest normalizes. So any input
that is not in the normalized form gives a `final_url`, with no redirect:

- A URL with no path, such as `http://127.0.0.1:8080`. reqwest adds `/`.
- A host with upper-case letters, such as `http://Example.com/`.
- An explicit default port, such as `http://example.com:80/`.

## Reproduction

Fetch the root of the fixture site with no trailing slash:

```rust
let site = FixtureServer::start("site-a").expect("start site-a");
let page = fetch_page_html_raw(&site.url(), &Client::new()).await;
```

Result: the request log of the server shows one request (`["/"]`), so no
redirect occurred. But `page.final_url` is
`Some("http://127.0.0.1:<port>/")`.

## Fix

- Parse `target_url` with `reqwest::Url::parse`, and compare the parsed URL
  with `res.url()`. Or compare with the URL of the request that reqwest
  sent.
- Add a test against the fixture server for each of the three inputs
  above.
