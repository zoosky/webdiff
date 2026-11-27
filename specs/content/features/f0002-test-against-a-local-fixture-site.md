---
title: 'F0002: Test against a local fixture site'
alias: f0002
state: proposed
priority: high
complexity: medium
dependencies: []
acceptance: []
file_refs:
  - webdiff/tests/
  - cli/tests/
related: [f0001, f0004]
uid: 01a21f0e-67bb-7743-a8f5-ae736a09911a
---

# F0002: Test against a local fixture site

**Status:** Proposed
**Priority:** P2
**Dependencies:** none

## Problem

The workspace has no tests. `cargo test --workspace` passes with 0 tests.

A crawler is difficult to test against public sites. Their content changes,
they can be down, and each test run sends real traffic to a third party.
AGENTS.md does not allow tests that depend on a public website.

## Proposal

- Add a test support module that starts an HTTP server on `127.0.0.1` with a
  random port. It serves a fixture site from `tests/fixtures/<name>/`.
- Add two fixtures with known differences:
  - `site-a`, the old site.
  - `site-b`, the new site, with a missing page, a new page, a changed
    title, a changed paragraph, a broken link, and a page that returns 500.
- The server also serves routes from a small table: redirects (301, 302,
  308, a chain, a loop) and a slow response.
- Choose one implementation and record the reason here: a dev-dependency
  such as `wiremock` or `httpmock`, or a minimal `axum` or `hyper` server.
- Add CLI tests that run the `webdiff` binary against the fixture server
  (for example with `assert_cmd`). They check stdout and the exit status.

## Acceptance criteria

- [ ] `cargo test --workspace` starts the fixture server and needs no network
      access outside loopback.
- [ ] At least one library test and one CLI test use the fixture sites.
- [ ] `tests/fixtures/README.md` lists each known difference, so the checks of
      f0004 and later can assert them.
