---
title: 'F0008: Control the crawl and reach a staging site'
alias: f0008
state: done
priority: p2
group: migration_check
complexity: medium
dependencies: [b0005, f0002]
acceptance: []
file_refs:
  - cli/src/project/apply.rs
  - cli/tests/site_settings.rs
  - cli/src/options/args.rs
  - cli/src/options/access.rs
  - cli/src/crawl/credentials.rs
  - cli/tests/staging_access.rs
  - cli/src/main.rs
  - cli/src/crawl/mod.rs
  - cli/src/sitemap.rs
  - cli/src/project/mod.rs
  - cli/tests/crawl_controls.rs
related: [f0007, b0012, b0013, b0020]
uid: 01a21f0e-67be-730d-b328-e93cc97b81d2
---

# F0008: Control the crawl and reach a staging site

**Status:** Done (2026-11-29). Step 1, the crawl controls: PR #27. Step 2a,
the headers, the cookies, and `--resolve`: PR #29. Step 2b, the settings of
one site: PR #31.
**Priority:** P2
**Dependencies:** b0005, f0002

## Problem

The CLI parses `--limit`, `--depth`, `--blacklist-url`, and
`--accept-invalid-certs`, but it ignores them (b0005). Other controls do not
exist. A crawl of a large site with no limit can run for hours and put load
on the server.

The new site of a migration is usually on a staging host. That host often
needs Basic Auth, has a certificate that is not valid, or has no DNS entry
yet.

## Proposal

- Apply the four existing flags (b0005, done). Two open questions:
  - `--depth` of `spider` counts the path segments of a URL, not the links
    from the start page. A depth by links needs a design: `spider` 2.54.2
    has no such setting.
  - A crawl that stops at `--limit` gives a partial comparison. The reports
    say so. The user decided on 2026-11-28 that the exit status keeps
    following `--fail-on`: a user who sets `--limit` knows that the result
    is partial.
- Add crawl controls:
  - `--concurrency <N>`: the maximum number of requests that the crawl of one
    site sends at the same time. See [Concurrency](#concurrency).
  - `--user-agent <TEXT>`, default `webdiff/<version>`.
  - Respect for `robots.txt`, on by default. `--ignore-robots` switches it
    off, for a site that you operate.
  - `--include <PATTERN>` and `--exclude <PATTERN>`, repeatable.
  - `--from-sitemap`, to start the crawl from the URLs in `sitemap.xml`.
- Add staging access:
  - `--basic-auth <USER:PASSWORD>`, or the project file (f0007).
  - `--header 'Name: value'` and `--cookie <TEXT>`, repeatable.
  - `--resolve <HOST:PORT:ADDRESS>`, as in curl, for a host with no DNS
    entry.
- Each control applies to one site, because site A and site B often need
  different settings. The CLI flags apply to both. The project file can set
  them for each site.

### Concurrency

Since b0013, the crawl of each site sends at most 16 requests at the same
time (`crawl::CONCURRENCY` in `cli/src/crawl/mod.rs`). Without a limit, the
crawl opened a new TCP connection for almost each request.
`--concurrency <N>` makes the limit a setting:

- The default stays 16. A crawl needs 1 or more: it refuses 0 with exit
  status 2. The minimum was 4 until PR #47, and 2 until PR #62, when
  `spider` 2.54.3 fixed the loss of pages with 1 (b0020).
- The limit applies to each crawl. `webdiff site` crawls two sites at the
  same time, so it sends up to N requests to each host, and 2 × N in total.
- The collector of the CLI loses no page: it collects each page in a
  callback of `spider`, in the crawl task of the page, with no channel
  (b0012). With N = 1, `spider` 2.54.2 could stop before it reached each
  page (b0020, spider-rs/spider#460). `spider` 2.54.3 fixes it.
- With a limit of N, a crawl opens about N connections for each site. b0013
  measured 4, 16 to 17, and 69 to 72 connections for N = 4, 16, and 64.
- With N = 1, `spider` 2.54.2 crawled only 22 of the 1,021 pages of a
  generated site (b0013). The option must crawl all pages with N = 1, or
  refuse the value with an error.
- A low value is polite to a small server, and a high value finishes a
  large site sooner. The help text says so.
- The project file (f0007) can set the concurrency for each site, for
  example 4 for a staging host and 16 for the old production site.

## Plan

The user decided these points on 2026-11-29:

- **Two steps, two pull requests.**
  1. Crawl controls: `--concurrency`, `--user-agent`, the respect for
     `robots.txt`, `--include` and `--exclude`, and `--from-sitemap`, also
     as keys of the `crawl` section of the project file (f0007).
  2. Staging access: `--header`, `--cookie`, and `--resolve`, and the
     settings of one site in the project file.
- **robots.txt:** the crawl respects it by default. `--ignore-robots`
  disables it, for a site that you operate.
- **`--exclude`** is the name of the option of b0005, and `--blacklist-url`
  stays as an alias, so no script breaks. `--include <REGEX>` crawls only
  the URLs that match, and the start URL.
- **The settings of one site** are in the project file only:
  `sites.old.crawl` and `sites.new.crawl` override `crawl` for that site.
  The options of the command line apply to both sites.
- `--basic-auth` of the proposal is not necessary: a URL with credentials
  and `basic_auth` of the project file (f0007) give Basic Auth. Before
  b0021, the crawl sent it only for the start URL.

The user decided these points of step 2 on 2026-11-29:

- **Headers:** only an `Authorization` header, a `Cookie` header, and
  `--cookie` keep the crawl on the origin of its start URL, as Basic Auth
  does since b0021. Each other header goes to each host of the crawl.
- **`--resolve`:** an entry replaces the DNS answer of its host for each
  port, because the DNS override of reqwest has no port. The guard checks
  the address as a DNS answer.

Step 2 has two pull requests, because it is large:

- 2a: `--header`, `--cookie`, and `--resolve`, and the keys
  `crawl.headers`, `crawl.cookie`, and `crawl.resolve`.
- 2b: the settings of one site, `sites.old.crawl` and `sites.new.crawl`.

The user decided these points after the review of PR #29, on 2026-11-29:

- **The credentials of the command line are for the new site.** In a CMS
  migration, the old site and the new site have different tokens, headers,
  and cookies. So in `webdiff site`, `--cookie` and the `Authorization`,
  `Cookie`, and `Proxy-Authorization` headers of the command line go only to
  the new site. The old site gets the other headers. This replaces "the
  options of the command line apply to both sites" for the credentials.
- **The old site gets its own credentials** in step 2b, in two ways: the
  keys of `sites.old.crawl` in the project file, and options of the command
  line for the old site, for example `--old-header` and `--old-cookie`.

## Acceptance criteria

- [x] Each flag has a test against the fixture server (f0002). Step 1:
      `cli/tests/crawl_controls.rs`. Step 2a:
      `cli/tests/staging_access.rs`.
- [x] With `--concurrency 4`, a crawl of the generated sites of 1,000
      articles uses at most 8 connections for each site
      (`FixtureServer::connections`).
- [x] With `--concurrency 256`, a crawl of the same sites loses no page, and
      gives the counts of `generated::generate`.
- [x] `--concurrency 0` exits with status 2 and an error message.
- [x] `--concurrency 1` crawls all pages of the generated sites, or exits
      with status 2 and an error message. Since PR #62 it crawls all pages,
      with 1 request at a time to each site (b0020). Until then it exited
      with status 2.
- [x] A crawl with `--limit 10` sends no more than 10 page requests (b0005,
      tested with `--limit 2`).
- [x] `--resolve` reaches a fixture host name that has no DNS entry
      (`staging.invalid`).
- [x] Without `--ignore-robots`, the crawl requests no path that
      `robots.txt` disallows.
