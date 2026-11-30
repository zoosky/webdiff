---
title: 'F0012: Compare screenshots of matched pages'
alias: f0012
state: done
priority: p3
group: visual_and_regression
complexity: high
dependencies: [f0004]
acceptance: []
file_refs:
  - cli/src/options/sub_command.rs
  - cli/src/options/screenshots.rs
  - cli/src/site/visual.rs
  - webdiff/src/site/visual.rs
  - cli/src/snapshot.rs
  - cli/tests/screenshots.rs
  - webdiff/src/site/snapshot/shots.rs
  - webdiff/src/visual/
  - webdiff/tests/visual.rs
related: [f0013, f0014, f0026]
uid: 01a21f0e-67c0-72d2-9f51-79f74fbe1fe6
---

# F0012: Compare screenshots of matched pages

**Status:** Done. Step 1, the library module `webdiff::visual` (PR #61).
Step 1b-1, `webdiff snapshot --screenshots` (PR #63). Step 1b-2, `webdiff
site snapshot:DIR NEW --screenshots` (PR #65). f0026 has the follow-ups.
**Priority:** P3
**Dependencies:** f0004

## Problem

A redesign verification often needs the visual result, not only the HTML.
For example, a layout breaks at one viewport width, an image does not load,
or a font is missing. The help of the `page` command says "compare two pages
html markup or visual diff", but no visual comparison exists.

## Proposal

- Render each page in a headless Chrome. Choose between the `chrome`
  feature of `spider` and a CDP client such as `chromiumoxide`, and record
  the reason here.
- Take a full-page screenshot at each configured viewport width. The
  default widths are 375, 768, and 1280 px.
- Before the screenshot, wait for network idle. Hide the configured
  selectors, for example cookie banners and carousels.
- Compare each pair pixel by pixel, with a tolerance for anti-aliasing.
  Report the share of different pixels, and write a diff image that marks
  the differences.
- In a redesign, a comparison of A against B shows a difference on every
  page. So the main use is a regression check: B against a saved baseline
  of B (f0013).
- Put this check behind a Cargo feature, `visual`, so that the default build
  needs no Chrome.

## Decisions

The user decided on 2026-11-30:

- **Browser.** An own CDP client opens only the matched pages, after the
  HTTP crawl. The crawl stays fast and as it is. The client is
  [chromiumoxide](https://crates.io/crates/chromiumoxide) 0.9: it has far
  more users than `chromey`, the CDP client of `spider`, and its MSRV is
  1.85. The `chrome` feature of `spider` would render the whole crawl in
  Chrome, and change its HTML.
- **Scope.** The baseline first: the screenshots of a snapshot (f0013)
  against the new site. Old against new live comes later.
- **CI.** The tests with Chrome run in CI, with the Chrome of the GitHub
  runner. On a machine with no Chrome they skip; in CI they fail.

For step 1b, the user decided on 2026-11-30:

- **CLI build.** The CLI turns on the feature `visual`. So each binary of
  the release can take screenshots when Chrome is installed. Chrome is
  necessary only with `--screenshots`.
- **Pages.** The HTML pages of the crawl with a 2xx status, sorted by URL,
  at most `--screenshot-limit` pages (default 100), 4 pages at the same
  time. `--widths` and `--hide` set the rest.
- **Changed.** A page counts as visually changed above a share of
  different pixels, 0.1 % by default, set with `--visual-threshold`. The
  diff images of the changed pages go into a directory, and the HTML report
  links to them.

## Step 1: the library module

- `webdiff::visual` (`webdiff/src/visual/`), with the feature `visual`, off
  by default.
- `Browser::launch(Options)` starts a headless Chrome with an own profile
  directory: a random name and mode 0700, so two browsers do not share one,
  and no other local user can take it. It checks the widths, the headers,
  and the selectors to hide first. Chrome refuses an invalid TLS
  certificate, unless `Options::accept_invalid_certs` is set, as in the
  crawl.
- `Browser::screenshot(url, width)` takes a full-page PNG at the viewport
  width:
  - Each screenshot has its own browser context, so no cookie, storage, or
    cache of an earlier page changes it.
  - The headers of `Options::headers` go with the requests. As in the
    crawl, a credential header goes only to the origin of the page. Chrome
    pauses each request (`Fetch.requestPaused`), and webdiff adds the
    credentials only for that origin, and removes them from a request of
    an other origin. The cookies of a `Cookie` header join the cookies that
    the site sets.
  - An HTTP status of 400 or more is an error, and so is a redirect to an
    other origin while the options have a credential header.
  - The lazy images and frames load at once, and a scroll through the page
    loads the content that a script adds. Then a wait until no request is
    open for 500 ms (at most 10 s), from the network events of Chrome: the
    network is idle. Then the fonts.
  - Each animation with an end goes to its end state, so an element that
    fades in is visible. The other animations, the transitions, and the
    caret stop. The elements of `Options::hide` get `visibility: hidden`, so
    they keep their place. Each selector has its own CSS rule.
  - The capture goes beyond the viewport, which keeps its height of 900 px.
    So an element with a height of `100vh` keeps its size. A screenshot is
    at most 16,384 px high, and a viewport at most 3,840 px wide.
  - `Options::timeout` covers the whole screenshot.
- `Browser::close` stops Chrome by force when it does not stop in 5 s.
- `compare(old, new, tolerance)` compares two PNG screenshots pixel by
  pixel. A pixel differs when a color channel differs by more than the
  tolerance (`DEFAULT_TOLERANCE`, 24 of 255). A pixel of only one image
  differs too. The `Diff` has the share of different pixels, and a diff
  image: the new screenshot in light gray, each different pixel in red.
- Chrome loads each resource of a page with no guard of the crawl. The docs
  say so. Step 1b-1 adds the guard.
- The `test` job of the gate runs the visual tests with the feature, and
  the doc tests of the module. The feature loops of `clippy`, the check, and
  `doc` have `visual`.

## Step 1b-1: the screenshots of a snapshot

- `webdiff snapshot --screenshots` takes a full-page screenshot of each
  HTML page with a 2xx status, sorted by URL, at most `--screenshot-limit`
  pages (default 100), at each width of `--widths` (default 375, 768,
  1280). `--hide`, `--chrome`, and `--no-chrome-sandbox` set the rest. Each
  flag needs `--screenshots`.
- Chrome starts before the crawl, so a missing Chrome stops the command
  before it sends a request.
- Chrome gets the access of the site from its crawl options: the headers,
  the cookies, the credentials of the start URL as an `Authorization`
  header, the mappings of `--resolve`, and `--accept-invalid-certs`. The
  option `resolve` of `visual::Options` is new for this.
- **The guard of Chrome.** A security review found that a page could
  load an internal service, for example a frame of `http://192.168.1.1/`,
  and the screenshot would show it. So each browser starts a SOCKS5 proxy
  on loopback (`visual/guard.rs`), and Chrome sends each TCP connection
  through it (`--proxy-server`, with `<-loopback>`, no QUIC, and no UDP of
  WebRTC). The proxy applies the rule of the guard of the crawl: only the
  host of a page of a screenshot can be internal. It resolves each name
  itself, with the mappings of `resolve`, and connects to the checked
  address, so DNS rebinding cannot pass. A proxy sees also the connections
  of a frame in an other process, of a worker, and of a WebSocket, which
  the `Fetch` domain of the page does not. The address checks moved from
  `crawl/guard/address.rs` to `webdiff/src/address.rs`, so the two guards
  share them. A Chrome test loads a page with an image and a frame of an
  other internal server: the server gets no request. With no proxy, it
  gets both.
- A second security review found two gaps of the first guard, which the
  guard now closes:
  - Each screenshot has its own listener of the proxy, set as the
    `proxyServer` of its browser context. Only the host of its page can be
    internal there, so the internal host of one page is not open to an
    other page, also not at the same time.
  - As the start host of a crawl, the host of a page keeps the internal
    addresses of its first DNS answer in the browser. A later answer with a
    new internal address (DNS rebinding) does not pass.
- The review of PR #63 found these problems, now fixed:
  - A width that comes again (`--widths 375,375`) broke the write of the
    snapshot. `Browser::launch` now drops a width that comes again, `take`
    drops a page that comes again, and `write` skips a failed shot.
  - A URL that redirects got a screenshot of the page of its target. It now
    gets none.
  - A snapshot with no `screenshots` directory could not be read. Now each
    screenshot of it is an error, and the rest stays readable.
  - The screenshots now respect `--concurrency` (at most) and `--delay`
    (one page at a time, with the delay between pages), and Chrome gets a
    `--user-agent` of the user (`visual::Options::user_agent`).
  - A header value in UTF-8, for example `Zürich`, now goes to Chrome.
  - The pages of the screenshots use the HTML rule of the crawl: a page
    with no content type gets none.
  - The temporary directory of the screenshots comes before the crawl, so
    its failure does not lose a crawl.
- Four pages get their screenshots at the same time, each in its own
  browser context. A failed screenshot gives a notice, and the manifest
  keeps its reason. A notice gives the progress after each 10 pages.
- The snapshot keeps the files in `screenshots/`, named as the page file
  with the width: `de-produkte_9e2b5f4a3c1d7e60_375.png`. The manifest has
  the new optional field `screenshots`, with the widths, the hidden
  selectors, and each screenshot. A snapshot with no screenshots has the
  same manifest as before, so the schema version stays 1.
- The library has `Take::with_screenshots`, `Snapshot::screenshots`,
  `Snapshot::screenshot` (which reads the file of a read snapshot only
  then), and `Snapshot::screenshot_settings`.
- The file helpers of the snapshot moved into `snapshot/disk.rs`, so
  `convert.rs` stays below 500 lines.
- The CLI turns on the feature `visual`, so the workspace build of the
  gate has it. The separate visual runs of the `test` job are gone.

## Step 1b-2: the visual check of a site

- `webdiff site snapshot:DIR NEW --screenshots` takes a screenshot of the
  new page of each matched pair whose old page has screenshots in the
  snapshot, at each of their widths, with the hidden elements of the
  snapshot. Chrome gets the access of the new site, and the guard.
- `Check::with_screenshots` takes the screenshots out of the snapshot
  before the crawl, and starts Chrome then. So a missing Chrome, an old site
  that is not a snapshot, or a snapshot with no screenshots stops the
  command before a request.
- A pair counts as visually changed when its share of different pixels is
  above `--visual-threshold` percent (default 0.1, `VisualCheck::threshold`
  0.001). A changed pair keeps its old, its new, and its diff image. A pair
  with a failed screenshot gives a notice and has no comparison. It does
  not count as changed.
- `--visual-diff DIR` writes `NAME-old.png`, `NAME-new.png`, and
  `NAME-diff.png` of each changed pair. `NAME` is the name of the
  screenshot in the snapshot, with the width. The HTML report links to them
  with a path relative to its file (`Report::set_visual_images`).
- `--fail-on visual` (`FailClass::Visual`) gives exit status 1 for a
  changed pair. The text report lists the changed pairs and the pairs with
  no comparison, the JSON report has `summary.visual` and `results.visual`,
  and the HTML report has a section "Visual changes" with a filter.
- `site/mod.rs` stayed below 500 lines: `Site` and `Options` moved into
  `site/options.rs`, and `ContentSettings` into `site/content.rs`.
- The review of PR #65 found these problems, now fixed:
  - `Report::to_html` failed in a build of the library with no feature
    `visual`, also with the default features, because the template read a
    field of that feature. The gate missed it: the CLI turns on `visual`
    for the workspace build. The template now checks that the field is
    defined, and the `test` job also runs the tests of the library alone,
    with its default features.
  - A matched page that the inventory keys by a URL that redirects got no
    visual check. The check now uses the location of the old page, and the
    snapshot takes the screenshots of the page locations, also of a page
    that only a redirect reaches.
  - With `--visual-diff` in the directory of the report, the link base was
    empty, and the report had no links. It is now `./`. The link base keeps
    a symbolic link of the path of the report, as a browser does.
  - A new site from a snapshot, and `--fail-on visual` with no
    `--screenshots`, are now errors.
  - The images stay in memory only with `VisualCheck::images`, which
    `--visual-diff` sets. Each pair with no comparison gives a notice. A
    shown percent rounds to the side of its verdict. The directory of
    `--visual-diff` comes after the comparison. Chrome stops on each error
    of the comparison before the return.

## Next steps

f0026 has the follow-ups: a `screenshots` section of the project file, and
the visual check of two live sites.

## Acceptance criteria

- [x] Two fixture pages that differ in one element give a diff image that
      marks only that element (`webdiff/tests/visual.rs`, with Chrome).
- [x] Hidden selectors do not count as differences.
- [x] The default build compiles and runs on a machine with no Chrome: the
      feature `visual` is off by default in the library, and the CLI needs
      Chrome only with `--screenshots`.
- [x] `webdiff site snapshot:DIR NEW --screenshots` marks only the changed
      page pair as visually changed, and writes its images
      (`webdiff/tests/visual.rs`, `cli/tests/screenshots.rs`, with Chrome).
