---
title: 'F0005: Verify the redirects of the old URLs'
alias: f0005
state: done
priority: p2
group: migration_check
complexity: medium
dependencies: [f0004]
acceptance: []
file_refs:
  - webdiff/src/redirects.rs
  - cli/src/redirects/mod.rs
  - cli/src/redirects/source.rs
  - cli/src/redirects/report.rs
related: [f0006, f0013]
uid: 01a21f0e-67bd-7074-9437-b457c4a57341
---

# F0005: Verify the redirects of the old URLs

**Status:** Done (2026-11-28, PR #25)
**Priority:** P2
**Dependencies:** f0004 (the URL mapping)

## Problem

After a cutover, the old URLs must reach the new pages, because search
engines, bookmarks, and other sites use the old URLs. These errors occur
frequently:

- There is no redirect, and the old URL returns 404.
- The redirect goes to the home page, not to the matching page.
- The redirect is temporary (302 or 307), but it must be permanent (301 or
  308).
- The redirect chain is long, or it is a loop.

## Proposal

- Input:
  - The URL list of site A: a crawl, a `sitemap.xml`, a snapshot (f0013), or
    a text file with one URL on each line.
  - The host that serves the old URLs after the cutover. This is the new
    site or a staging host.
- For each old URL, follow the redirect chain one step at a time, for a
  maximum of 10 steps. Record each step.
- Give each URL one result:

  | Result | Meaning |
  |--------|---------|
  | `ok` | The chain ends at the expected URL (f0004 mapping) with 2xx |
  | `wrong_target` | The chain ends at a different URL |
  | `not_permanent` | A step uses 302 or 307 |
  | `chain_too_long` | The chain has more steps than the limit (default 2) |
  | `broken` | The chain ends with 4xx or 5xx, or with no response |
  | `loop` | The chain returns to a URL that it visited |

- Command: `webdiff redirects --from <SOURCE> --host <HOST> [--map <RULE>]...`.

## Design

The user decided four points on 2026-11-28:

- **The source:** `--from` names the URL list by its form. An `http` or
  `https` URL that ends with `.xml` is a sitemap. An other `http` or
  `https` URL is the start URL of a crawl. A path is a text file with one
  URL on each line.
- **The host and the target:** `--host <ORIGIN>` receives the path and the
  query of each old URL. `--target <ORIGIN>` is where the chain must end:
  the old URL, with the mapping rules (`--map`), on that origin. The
  default target is the host. So a check before the cutover sends the old
  paths to a staging host, and a check after the cutover sends them to the
  old domain, with the new domain as the target.
- **One result for each URL**, the worst that applies: `loop`, `broken`,
  `chain_too_long`, `wrong_target`, `not_permanent`, then `ok`. The report
  shows the full chain, so the other problems stay visible.
- **The output** is the same as for `webdiff site`: a text report, or
  `--format json` with a schema version, and `--output <FILE>`. The exit
  status is 1 when a result of `--fail-on` occurs. The default is each
  result other than `ok`. The exit status is 2 for an error.

The implementation follows these rules:

- The library has the check (`webdiff::redirects`), and the CLI reads the
  source, runs the checks, and writes the report (f0015).
- A step is permanent with 301 or 308. Each other redirect status (300,
  302, 303, 307) is `not_permanent`.
- The library calls a hook before each step. The CLI gives the decision of
  the guard of the crawl (b0011, b0014), so a chain cannot reach an
  internal service. A refused step is `broken`, with the reason.
- `--max-redirects <N>` (default 2) is the limit of `chain_too_long`. The
  check stops after 10 steps.

## Acceptance criteria

- [x] The redirect routes of the fixture server (f0002) produce each of the
      six results, and tests check them
      (`the_redirect_routes_give_each_outcome` in
      `webdiff/tests/redirects.rs`, `a_url_file_gives_each_result` in
      `cli/tests/redirects.rs`).
- [x] The URL list can come from a crawl, a `sitemap.xml`, or a text file
      (`a_crawl_gives_the_pages_of_the_old_site`,
      `a_sitemap_gives_its_urls`, `a_url_file_gives_each_result`).
- [x] For each result that is not `ok`, the report shows the full chain, with
      each URL and its status (the text report and `results[].steps` of the
      JSON report).

## Resolution

- `webdiff::redirects::check` follows one chain, one step at a time, with
  a client that does not follow redirects. It calls a hook before each
  step, and it gives the chain one `Outcome`. It gives no error: a request
  with no response is `broken`.
- `webdiff redirects` (`cli/src/redirects/`) reads the source, checks 16
  chains at the same time, in their order, and writes the report. Its hook
  is `Guard::check_redirect`: the decision of the redirect policy of the
  crawl, with `--host` as the start.
- A snapshot (f0013) is not a source yet, because f0013 does not exist.
- site-b has a new route, `/discontinued.html`, a 301 to the home page,
  for `wrong_target`.
- The sitemap reader finds the `<loc>` elements in the text, with no XML
  parser. It decodes the XML entities and a CDATA section, and it follows
  a sitemap index for one level.
- One client with one guard fetches each sitemap. The start of the guard
  is the `--from` URL, which the user gave. A sitemap of an index goes
  through `Guard::check_redirect` first, so an index cannot send the fetch
  to an internal service. An automated security review found that a new
  guard for each child sitemap trusted the child as a start.
- Each request has a time limit of 30 seconds.

The code review of PR #25 found these points, and the PR closes them:

- **Basic Auth:** the mapper removed the credentials of `--host`, so a
  staging host behind Basic Auth gave 401 for each URL. Each request now
  has the credentials of `--host`, and a step on the same origin keeps
  them, as a browser does.
- **An internal `--target`:** the guard trusted only `--host`, so a check
  after the cutover failed on an internal network. The guard now trusts
  the service of `--target` too, with its own record of its first DNS
  answer (`Learned::target_internal`). An automated security review found
  that an other port of an internal target name then passed, because the
  resolver trusts the name. The policy now classes the target host as it
  classes the start host, and it refuses an other port or scheme of an
  internal target host, or of one with no known address.
- **The step limit:** the check followed one redirect less than
  `max_steps`. With `--max-redirects 10`, a good chain of 10 redirects
  was `chain_too_long`. `max_steps` is now at least `--max-redirects` + 1.
- **A `Location` with UTF-8 bytes,** for example `/de/über-uns/`, was
  `broken`. The check now reads the header as UTF-8. The fixture server
  sends such a target as raw bytes, and it decodes the request path, as a
  web server does. The check of `..`, `/`, and `\` comes after the decode.
- **`--strict-trailing-slash`** now applies to the dedup of the source.
- **`--blacklist-url`:** an old URL that matches gets no request, and the
  report counts it as `skipped`. The guard of a sitemap fetch has the
  patterns too.
- The stderr message names the results with their counts, with no plural
  form, the report structs have doc comments, and a URL file can start
  with a byte order mark.
- A redirect target of the fixture route table can use `{{port}}`, the
  port of the server, for a redirect to an other host name of the server.

