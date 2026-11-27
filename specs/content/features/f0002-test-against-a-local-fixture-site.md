---
title: 'F0002: Test against a local fixture site'
alias: f0002
state: proposed
priority: high
complexity: medium
dependencies: []
acceptance: []
file_refs:
  - fixture-server/
  - Cargo.toml
  - webdiff/tests/
  - cli/tests/
related: [f0001, f0004, f0005, f0008, b0008]
uid: 01a21f0e-67bb-7743-a8f5-ae736a09911a
---

# F0002: Test against a local fixture site

**Status:** Proposed
**Priority:** P2
**Dependencies:** none
**Basis:** the axum fixture server of driller,
`driller-workbench/driller/example/server/` (commit edbb680, release
0.14.3). The owner of webdiff owns this code and permits the copy

## Problem

The workspace has no tests. `cargo test --workspace` passes with 0 tests.

A crawler is difficult to test against public sites. Their content changes,
they can be down, and each test run sends real traffic to a third party.
AGENTS.md does not allow tests that depend on a public website.

## Proposal

### Start from the driller fixture server

driller has a fixture server for its example plans. It is a small axum
binary (`src/main.rs`, 221 lines) with these parts:

- It serves the files under a responses directory, with a guard against
  path traversal (`..` segments). A missing file gives 404.
- It waits a configurable delay before each static response (`--delay-ms`,
  or `DELAY_MS`).
- It has a cookie session: `GET /login` with valid credentials sets
  `sid=<id>`, and `GET /counter` answers 403 without a valid session.
- It is deterministic. It has no random behavior, so test output is stable.
- It needs only cargo: axum 0.8, tokio, clap, and serde_json.

Copy it into a new workspace crate, `fixture-server/` (package
`webdiff-fixture-server`, `publish = false`, MIT like webdiff). Record the
origin and the commit in its crate doc comment.

Remove the parts that only driller needs:

- `POST /api/users` and `POST /api/transactions`.
- The JSON fixtures under `responses/api/`.
- The `mise.toml` tasks.

### Extend it for webdiff

1. **A library and a binary.** The library starts a server for one test:
   it binds `127.0.0.1` on port 0, so each test receives a free port and
   tests can run in parallel. The server stops when the handle is dropped.

   ```rust
   let old = FixtureServer::start("site-a").await;
   let new = FixtureServer::start("site-b").await;
   // old.url() is "http://127.0.0.1:<port>"
   ```

   The binary stays for manual runs, for example
   `cargo run -p webdiff-fixture-server -- --site site-b --port 9000`. It
   binds `127.0.0.1` by default, not `0.0.0.0` as the driller server does.
2. **HTML sites.** Set the content type from the file extension (`.html`,
   `.css`, `.js`, `.png`, `.xml`, `.txt`, `.json`). The driller server
   always sends `application/json`. A request for a directory path serves
   its `index.html`.
3. **Two fixture sites with known differences**, under
   `fixture-server/sites/`:
   - `site-a`, the old site.
   - `site-b`, the new site, with a moved path, a missing page, a new page, a
     changed title, a changed paragraph, a broken link, a link to the old
     host, and mojibake on one page.
   - Both sites have a `robots.txt` and a `sitemap.xml`.
4. **A route table for each site** (`_routes.toml`). It defines the
   behaviors that static files cannot give:

   ```toml
   [[redirect]]
   from = "/de/produkte/"
   to = "/de/products/"
   status = 301

   [[status]]
   path = "/error"
   code = 500

   [[delay]]
   path = "/slow"
   ms = 3000

   [[truncate]]
   path = "/truncated"
   after_bytes = 100

   [basic_auth]
   user = "review"
   password = "fixture"
   ```

   - `redirect`: 301, 302, 307, or 308. The table can also define a chain
     and a loop, for f0005.
   - `status`: any code, for example 410 or 500.
   - `delay`: a delay for one path, in addition to the global delay.
   - `truncate`: close the connection after the given number of body bytes,
     for b0008.
   - `basic_auth`: protect the whole site, as a staging site does (f0008).
5. **A request log.** The handle records each request: the method, the
   path, and the headers. Tests use it to make assertions such as "the
   crawl sent no more than 10 requests" (f0008), "the crawl respected
   `robots.txt`", or "the user agent is `webdiff/<version>`".
6. **Keep the cookie session**, for the cookie access of f0008.

### Use it in the tests

- `webdiff` and `cli` add `webdiff-fixture-server` as a dev-dependency.
- CLI tests run the `webdiff` binary against the fixture servers (for
  example with `assert_cmd`), and check stdout and the exit status.
- `fixture-server/sites/README.md` lists each known difference between
  `site-a` and `site-b`, so the checks of f0004 and later can assert each
  one.

### Later, when f0008 needs it

An HTTPS listener with a self-signed certificate, to test
`--accept-invalid-certs`. It adds a TLS dependency, so add it only with
f0008.

## Acceptance criteria

- [ ] `fixture-server/` is a workspace crate with a library and a binary.
      Its doc comment names the driller origin and the commit.
- [ ] `cargo test --workspace` starts the fixture servers and needs no
      network access outside loopback.
- [ ] Two tests run in parallel, each with its own fixture servers, with no
      port conflict.
- [ ] The route table produces each behavior (redirect, status, delay,
      truncate, Basic Auth), and a test of the fixture server checks each
      one.
- [ ] A test reads the request log of a server.
- [ ] At least one library test and one CLI test use the fixture sites.
- [ ] `fixture-server/sites/README.md` lists each known difference.
- [ ] The quality gate passes for the new crate, including clippy with
      `-D warnings`.
