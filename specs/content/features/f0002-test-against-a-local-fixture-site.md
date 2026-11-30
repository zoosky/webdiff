---
title: 'F0002: Test against a local fixture site'
alias: f0002
state: done
priority: p2
group: foundation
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

**Status:** Done (2026-11-28, PR #8)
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
   let old = FixtureServer::start("site-a").expect("start site-a");
   let new = FixtureServer::start("site-b").expect("start site-b");
   // old.url() is "http://127.0.0.1:<port>"
   ```

   The API is synchronous. Each server runs its own tokio runtime on its
   own thread, so a synchronous CLI test and an async library test use it
   the same way.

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
   path = "/slow.html"
   ms = 400

   [[truncate]]
   path = "/truncated.html"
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

- [x] `fixture-server/` is a workspace crate with a library and a binary.
      Its doc comment names the driller origin and the commit.
- [x] `cargo test --workspace` starts the fixture servers and needs no
      network access outside loopback.
- [x] Two tests run in parallel, each with its own fixture servers, with no
      port conflict.
- [x] The route table produces each behavior (redirect, status, delay,
      truncate, Basic Auth), and a test of the fixture server checks each
      one.
- [x] A test reads the request log of a server.
- [x] At least one library test and one CLI test use the fixture sites.
- [x] `fixture-server/sites/README.md` lists each known difference.
- [x] The quality gate passes for the new crate, including clippy with
      `-D warnings`.

## Result

Delivered in PR #8 on 2026-11-28.

### What the PR adds

- `fixture-server/`, the workspace crate `webdiff-fixture-server`:
  - `src/lib.rs`: `FixtureServer`, `Options`, `RecordedRequest`, and
    `Error`. The crate doc comment names the driller origin (commit
    edbb680).
  - `src/app.rs`: the router, the request log, Basic Auth, the site
    handler, and the session routes of driller.
  - `src/routes.rs`: the parser and the checks of `_routes.toml`.
  - `src/files.rs`: path resolution, content types, and `{{origin}}`.
  - `src/main.rs`: the binary for manual runs.
  - `sites/`: `site-a`, `site-b`, `staging`, and `README.md` with each
    known difference and each route of site-b.
- `webdiff/tests/fetch.rs`: 3 tests of `fetch_page_html_raw` against the
  fixture sites (content, the final URL after a redirect, a 404).
- `cli/tests/website.rs`: 1 test that runs the `webdiff` binary and checks
  in the request log that the crawl followed the links of site-a.
- New dependencies: `axum` 0.8 and `toml` 1. The other dependencies of the
  crate (`tokio`, `serde`, `thiserror`, `base64`, `clap`, `tokio-stream`,
  `reqwest`, `tempfile`) were already in `Cargo.lock`.

### Tests

- `webdiff-fixture-server`: 12 unit tests, 16 integration tests over HTTP
  on loopback, and 1 doctest. They cover each rule kind of the route table,
  Basic Auth, the request log (also for a refused request), the session
  routes, an unknown site, an invalid route table, and the stop at drop.
- `servers_started_in_parallel_receive_different_ports` starts 8 servers
  on 8 threads. cargo also runs the tests of each binary in parallel, each
  test with its own servers.
- `ci.sh --parallel`: 7 of 7 jobs pass, including `msrv` (Rust 1.88.0) and
  `doc` with `-D warnings`.

### Changes from the plan

1. The API is synchronous (see above), not `async`.
2. A third site, `staging`, has the Basic Auth. Basic Auth on site-b would
   protect every test of site-b.
3. The server replaces `{{origin}}` in `.html`, `.xml`, and `.txt` files and
   in redirect targets with its own origin, from the `Host` header. The port
   is random, so a fixture file cannot contain its own absolute URL
   otherwise.
4. The link to the old host uses the fixed name `old.example`, because the
   port of the site-a server is random.
5. The JSON replies of driller to `GET /` and `DELETE /` are removed too,
   because `/` serves the index page of a site.
6. The delay rule of site-b is 400 ms, not 3000 ms, so the tests stay fast.
7. The CLI test uses `CARGO_BIN_EXE_webdiff`, which cargo sets for the
   integration tests of a package with a binary. `assert_cmd` is not
   necessary.
8. The CLI test uses `webdiff website`, because `webdiff page` panics in a
   debug build (b0003). It checks only that the crawl reached site-a, not
   the behavior of b0006, and it runs in a temporary directory because of
   b0006.
9. A truncated response waits 50 ms between its first bytes and the
   failure of its body. hyper buffers the first chunk, and a body that fails
   at once closes the connection before the headers go out.
