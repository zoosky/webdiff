---
title: 'B0009: fetch_page_html_raw reports a redirect that did not happen'
uid: 01a21f6f-3ed7-7244-bf49-6519e3145809
alias: b0009
state: resolved
priority: p2
fixed_in: 'PR #24'
affects: webdiff library
file_refs:
  - webdiff/src/utils/mod.rs
  - webdiff/tests/fetch.rs
related: [b0008, b0010, f0005, f0015]
---

# B0009: fetch_page_html_raw reports a redirect that did not happen

**Status:** Resolved (2026-11-28, PR #24)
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

## Resolution

`fetch_page_html_raw` parses `target_url` with `Url::parse`, requests the
parsed URL, and compares it with `Response::url`. Both URLs are in the
normal form of the URL parser, so the three inputs give no `final_url`.

Tests:

- `an_other_form_of_the_url_is_no_redirect` (`webdiff/tests/fetch.rs`):
  the root of site-a with no `/` path, and `http://LocalHost:PORT/`. The
  server receives one request for each, and `final_url` is `None`.
- The unit test `an_other_form_of_the_same_url_is_no_redirect` covers the
  explicit default ports `:80` and `:443`, because a test cannot bind a
  default port.

The code review of PR #24 found one more case. reqwest removes the user
name and the password from the URL of the request, and sends them as
Basic Auth. So a URL with credentials, for example of a staging site,
always gave a `final_url`. The comparison now removes them from the
requested URL first. Test: `a_user_name_and_a_password_in_the_url_are_no_redirect`,
against the `staging` fixture site with Basic Auth.
