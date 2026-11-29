---
title: 'B0008: A failed request in fetch_page_html_raw looks like 200 OK'
alias: b0008
state: resolved
priority: p2
fixed_in: 'PR #24'
affects: webdiff library
file_refs:
  - webdiff/src/utils/mod.rs
related: [f0015, b0001]
uid: 01a21f0e-67d5-7393-960a-c0dd0736becf
---

# B0008: A failed request in fetch_page_html_raw looks like 200 OK

**Status:** Resolved (2026-11-28, PR #24)
**Priority:** P2. For a tool that checks whether pages exist, a page that
cannot be reached must never look like a success
**Affects:** the public function `webdiff::utils::fetch_page_html_raw`
**Date:** 2026-11-27
**Found by:** a code review and a call against a closed port on loopback,
on `main` at 0c8c620

## Problem

`fetch_page_html_raw` (`webdiff/src/utils/mod.rs:21`) returns a
`PageResponse` for every outcome, and never an error:

- When the request fails (DNS, connection, TLS, timeout), the function logs
  a message and returns `PageResponse::default()` (`mod.rs:55-58`). The
  default `status_code` is `StatusCode::default()`, which is `200 OK` in the
  `http` crate (http 1.5.0, `src/status.rs:230`). So the caller receives a
  successful status with no content.
- When a chunk of the body stream fails, the `if let` at `mod.rs:39` drops
  the error. The caller receives a truncated body with the success status.
- The log message says "error parsing html text". It does not describe a
  network error, and it does not include the cause. It also prints a
  literal `{}`: `log("- error parsing html text {}", target_url)` passes
  the placeholder as a fixed message, so the log line reads
  `- error parsing html text {} - http://127.0.0.1:9/`.
- `PageResponse::error_for_status` is documented as "The message of the
  response error if any", but no code sets it. It is `None` after a 500
  and after a failed request too.

## Reproduction

Call the function against a port with no server. The program needs
`tokio` with the `macros` and `rt` features as its own dependency:

```rust
use webdiff::{Client, utils::fetch_page_html_raw};

#[tokio::main]
async fn main() {
    let r = fetch_page_html_raw("http://127.0.0.1:9/", &Client::new()).await;
    println!("status={} content_is_none={}", r.status_code, r.content.is_none());
}
```

Result: `status=200 OK content_is_none=true`.

## Fix

- Return `Result<PageResponse, webdiff::Error>`. f0015 defines the error
  type, but this fix can come first with a small local error enum.
- Return a stream error as an error, not as a truncated success.
- Add a test against a closed port and against a server that closes the
  connection in the middle of the body (f0002).

## Resolution

`fetch_page_html_raw` returns `Result<PageResponse, FetchError>`.
`FetchError` is a local enum with `thiserror`, as the fix allows. f0015
can move it into one `webdiff::Error`. It is `#[non_exhaustive]`, so a new
variant, for example for a timeout, does not break a `match`:

- `Url`: the URL is not a valid absolute URL.
- `NotHttp`: the URL is valid, but it is not an `http` or `https` URL with
  a host, for example `ftp://example.com/`.
- `Request`: the request failed before a response, for example a closed
  connection.
- `Body`: the body could not be read, for example because the server
  closed the connection, or because the compressed body was not valid.

Each message has the URL with its password hidden (`***`), as the CLI
does. An automated security review found that a search in the text missed
the lenient forms that the URL parser accepts, for example
`http:\\u:p@host/` and `http:u:p@host/`. So a URL that parses gets the
password of the parser. A second review found that a search in a text
that does not parse misses more forms, for example a tab. So that text
now keeps only the part after its last `@`. The message does not repeat the cause: the cause is in
`Error::source`, so a report of the chain shows it once.

An error status, for example 404, is not an error: the result has the
status. The fetch reads and discards up to 64 KiB of the body of an error
status, so the connection goes back to the pool.

The fix also removes three items from the public API:

- `PageResponse::error_for_status`, which no code set.
- `Default` of `PageResponse`. Its status was `200 OK`, the cause of this
  bug.
- `utils::log`, with the message `{}` that it never replaced. The fetch
  now returns its errors, so the function has no caller. The `log`
  dependency of the library goes too.

Tests (`webdiff/tests/fetch.rs`, against the fixture server):

- `a_failed_request_is_an_error_with_no_password`: a server that closes
  each connection gives `FetchError::Request`, and the message has
  `ci:***@`. A port that a test frees is not safe in parallel tests,
  because an other test can take it.
- `a_body_that_stops_in_the_middle_is_an_error`: `/truncated.html` of
  site-b gives `FetchError::Body`.
- `a_url_that_is_not_valid_is_an_error` and
  `a_url_with_an_other_scheme_is_an_error`.
- `the_connection_stays_open_after_an_error_status`: three fetches of a
  404 with a body of 48 KiB use one connection. With no read of the body,
  they use three. For this test, a status rule of the fixture route table
  can name a file for its body (`body = "_404.html"`).

The code review of PR #24 found the password in the messages, the cause
that the messages repeated, the other schemes, and the connections after
an error status.
