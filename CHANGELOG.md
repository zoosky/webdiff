# CHANGELOG

## Unreleased

### Added

- The Benchmark workflow also runs the previous release on the same runner, and compares with that result
  (f0030). Two runners of one image differ too much for a comparison with a result file of an other run. A
  result file of `webdiff-bench` records the CPU model, and `compare` notes a different CPU.

## 0.4.0 - 2026-12-01

### Added

- `webdiff site OLD NEW --screenshots` compares the screenshots of two live sites, for example a staging site
  against the production site (f0026, step 1). Before, the old site had to be a snapshot.
  - Each site gets its own Chrome, with the access of its site.
  - The check takes the first `--screenshot-limit` matched pairs (default 100) of HTML pages with a 2xx status.
  - `--widths`, `--hide`, and `--screenshot-limit` set the screenshots. With a snapshot, these flags are an
    error.
  - The library: `Check::with_screenshots` accepts a live old site. Before, `Check::run` returned
    `Error::Visual` for it.
- The project file has a `screenshots` section (f0026, step 2). It activates the screenshots of `webdiff
  snapshot`, `webdiff site`, and `webdiff page`, with `widths`, `hide`, `limit`, `threshold_percent`, and
  `diff`.
  - Each site can have `screenshots.hide` too.
  - A flag overrides its key, and `--no-screenshots` overrides the section.
  - A notice on stderr says that the project file takes screenshots in Chrome.
  - The section has no key for the Chrome executable, so a project file cannot run a program.
- The benchmarks (`webdiff-bench`, f0028, step 1): `run --profile` and `run --target` time an other build of
  the CLI, for example the static musl binary with the profile of the release. `compare --cli-only` compares
  only the CLI benchmarks. A run on demand of the Benchmark workflow with the input `musl` compares the musl
  binary with the glibc binary on the same runner.

### Changed

- The library (a breaking change): `site::visual::VisualCheck` has the field `limit`, the most page pairs of two
  live sites. A struct literal with each field needs `limit`, or `..Default::default()`.
- The library: `PageCheck::run` returns `Error::Visual` for screenshots with no width. Before, it compared
  nothing and found no difference. With two live sites, `Check::run` also refuses a limit of 0.
- The library: when Chrome does not start for a check of two pages or two live sites, the reason of the error
  starts with the page or the site, for example "the old site: ". The other Chrome then closes cleanly.

### Fixed

- The static Linux binaries (musl) use the allocator mimalloc (f0028). With the allocator of musl, `webdiff site`
  was 3 to 4 times slower than with the glibc binary on the same runner. Now it is as fast. The glibc and macOS
  binaries keep the allocator of the system.
  - The musl binaries need more memory: a comparison of two sites of 1,000 pages has a peak of about 107 MB,
    against 39 MB of the glibc binary.

## 0.3.0 - 2026-12-01

### Added

- `webdiff page <OLD> <NEW>` compares two single pages, with no crawl (f0020, step 1). It reports a different
  HTTP status, a redirect of only one page, each difference of the SEO metadata, and a changed text. A
  difference gives exit status 1. `--format json` writes the JSON report, with one entry for each difference.
  The library has the module `page` (`PageCheck`, `PageReport`).
  - Only two HTML pages get the comparison of the metadata and the text. When only one page is HTML, the
    report gives a `content_type` difference.
  - When neither page gives a 2xx status, the exit status is 2.
  - The `basic_auth` of the project file, `--map`, and the `map` of the project file apply as in
    `webdiff site`.
  - `--format html` writes the HTML report, and `--content-diff FILE` writes the diff of the texts as an HTML
    page (f0020, step 2). The JSON report has the object `content` with the score and the diff of the texts.
  - `--screenshots` compares screenshots of the two pages in headless Chrome (f0020, step 3). A width with more
    than `--visual-threshold` percent different pixels is a difference. `--visual-diff DIR` writes the images.
- `webdiff crawl <URL>` lists the pages of a site, one URL on each line, sorted (b0024, f0020).
  - It lists only the pages as `webdiff site` counts them. A URL that redirects, that gives an error status, or
    that is on an other origin is not in the list. So `--tld` adds no URL of an other host.
  - A crawl with no page on the origin where it landed gives exit status 2, and a stop at `--limit` gives a
    note.
  - In 0.2.0, `webdiff page --url1 <URL>` gave this list, as one line with a list in brackets.
- Each release has static Linux binaries (musl) for x86_64 and ARM, which need no glibc (f0025).
- `webdiff site snapshot:DIR NEW --screenshots` compares the screenshots of the matched pages of the new site
  with the screenshots of the snapshot (f0012, step 1b-2).
  - A pair counts as visually changed above `--visual-threshold` percent of different pixels (default 0.1).
  - `--visual-diff DIR` writes the old, the new, and the diff image of each changed pair. The HTML report
    links to them.
  - `--fail-on visual` gives exit status 1 for a changed pair. The text, the JSON, and the HTML report give
    the results.
  - The library has `Check::with_screenshots`, `Report::visual`, `Report::set_visual_images`, the module
    `site::visual`, and `FailClass::Visual`. `VisualCheck::images` keeps the images of the changed pairs.
  - `--fail-on visual` needs `--screenshots`, and the new site must be live.
- `webdiff snapshot --screenshots` saves a full-page screenshot of the HTML pages of the snapshot, in headless
  Chrome (f0012, step 1b).
  - `--widths` (default `375,768,1280`), `--hide`, `--screenshot-limit` (default 100 pages), `--chrome`, and
    `--no-chrome-sandbox` set the screenshots.
  - The files are `screenshots/<slug>_<hash>_<width>.png` of the snapshot. The manifest lists them, and the
    reason of each failed screenshot. A snapshot with no screenshots stays as before.
  - Chrome gets the headers, the cookies, the credentials of the URL, `--resolve`, and
    `--accept-invalid-certs` of the site. A missing Chrome stops the command before the crawl.
  - The guard of the crawl applies to Chrome: each connection of Chrome goes through a SOCKS5 proxy of
    webdiff, and only the host of the page can be internal. A frame or an image of an other internal service
    does not load. Each screenshot has its own listener of the proxy, and the host of a page keeps the internal
    addresses of its first DNS answer.
  - The screenshots respect `--concurrency`, `--delay`, and `--user-agent`. A URL that redirects gets no
    screenshot of its own.
  - The CLI turns on the feature `visual` of the library. Chrome is necessary only with `--screenshots`.
  - The library has `Take::with_screenshots`, `Snapshot::screenshots`, `Snapshot::screenshot`, and
    `Snapshot::screenshot_settings`, and the option `resolve` of `visual::Options`.
- The library module `webdiff::visual`, with the new Cargo feature `visual`, off by default (f0012, step 1).
  - `Browser` drives headless Chrome through the Chrome DevTools Protocol (chromiumoxide). It takes a
    full-page screenshot at a viewport width, after the network is idle, with hidden elements.
  - Each screenshot has its own browser context. Lazy content loads, and animations show their end state.
  - A credential header goes only to the origin of the page, as in the crawl. An HTTP status of 400 or more
    is an error, and Chrome refuses an invalid TLS certificate unless `accept_invalid_certs` is set.
  - `compare` compares two screenshots pixel by pixel, with a tolerance for anti-aliasing. It gives the share
    of different pixels and a diff image, with each different pixel in red.
  - The default build needs no Chrome. The commands are `webdiff snapshot --screenshots`, `webdiff site
    --screenshots`, and `webdiff page --screenshots`.
- `webdiff snapshot` saves the crawl of a site into a directory, and `webdiff site` reads it in place of a
  live site: `webdiff site snapshot:DIR NEW` (f0013, step 1).
  - The snapshot has the status and the redirect of each URL, the SEO metadata, the main text, the links and
    the assets, `robots.txt`, and the sitemap. The comparison gives the same report as with the live site.
  - The directory has `manifest.json` and one file for each page, `pages/<slug>_<hash>.json`. Two snapshots of
    the same content differ only in the time of the manifest.
  - A snapshot keeps no credentials. With a snapshot of the new site, the link check sends no request.
  - The library has `site::snapshot::Snapshot`, and `Check::with_old_snapshot` and `with_new_snapshot`.
- `webdiff redirects --from snapshot:DIR` reads the old URLs from a snapshot (f0013, step 2).
  - After the cutover, the old site is gone, and the check sends it no request. `--exclude` and `--include`
    apply to the URLs of the snapshot, as to a crawl.
  - The project file accepts `redirects.from: snapshot:DIR`, relative to its directory. The real path must
    stay in that directory, also through a symbolic link.
  - The library has `redirects::Source::Snapshot`, a new variant of the enum, `Snapshot::found_pages`, and
    `Snapshot::info`, which reads only the manifest.
  - A source that starts with `snapshot:` is always a snapshot. A text file with such a name needs a path
    such as `./snapshot:urls.txt`.

### Changed

- `webdiff page` compares two pages now (f0020), so its arguments changed. `--url1` and `--url2` are gone: give
  the two URLs as `webdiff page <OLD> <NEW>`. The list of the pages of a site is now `webdiff crawl <URL>`.
- The library: `utils::PageResponse` has the field `content_type`, and is `#[non_exhaustive]`.
- The build needs no OpenSSL, also on Linux (f0025). The library turns off the default features of `spider`, and
  turns on each of them but `disk_native_tls`. That feature built the sqlite store of `spider` with OpenSSL.
  - A crawl gives the same pages as before, and keeps its visited URLs in memory, with no sqlite file. This set
    has no memory bound, so a crawl of more than 15,000 URLs gives a warning of `spider` with `--verbose`.
  - A build needs only a C compiler, for `aws-lc-sys` and `zstd-sys`. The release config installs no
    `libssl-dev` and no `pkg-config`.
  - `--verbose` still prints the log events of the crates that log with `tracing`, for example chromiumoxide.
  - The `clippy` job of the quality gate fails when a dependency uses `openssl-sys` or `native-tls` again.
- `README.md` says what webdiff checks, and has a quick start and a section on the visual check (f0017).
  `CONTRIBUTING.md` replaces its template text with the work flow of the repository, and `cli/README.md` has a
  section on `webdiff page`.

### Fixed

- `webdiff site --content-diff` no longer replaces the report of `--output` when the two options name the same
  file in other spellings, for example `sub/../report.json`, a link, or another case of the name on macOS. The
  command then stops with exit status 2, and the report stays.
- The notices with a count give the singular for 1 (b0025).
  - The robots notice says "robots.txt of ORIGIN disallows 1 URL that the crawl found, so the crawl did not
    request it".
  - The sitemap notice has a new text for each count: "the crawl read 3 URLs from the sitemap SITEMAP, but none
    on ORIGIN, so it does not use them". Before, it said "lists no URL on ORIGIN, so the crawl uses none of its
    3 URLs".
  - The note of the content pairs with no main element, in the text, the HTML report, and the content diff
    page, and the progress notice of the screenshots.
- A crawl accepts `--concurrency 1`, so it can send 1 request at a time to a small server (b0020). `spider`
  2.54.3 keeps the links that wait for a free request (spider-rs/spider#461). Before, a crawl refused a value
  below 2, because `spider` 2.54.2 lost pages with 1.
  - The library needs `spider` 2.54.3 or later, and the constant `crawl::MIN_CONCURRENCY` is now 1.
  - With 1, `webdiff site` also reads `robots.txt` and the sitemap of a site one after the other.

## 0.2.0 - 2026-11-30

### Added

- Release binaries and a Homebrew formula (f0016). A tag `vX.Y.Z` starts the Release workflow of dist. It
  builds `webdiff` for macOS (ARM, Intel) and Linux (x86_64, ARM, glibc 2.34 or newer), with a checksum
  each, and a shell installer. It pushes the formula to the tap: `brew install zoosky/tap/webdiff`.
- The release publishes the crates `webdiff` and `webdiff_cli` 0.2.0 to crates.io, with the new author and
  a repository link that works (f0016). Each crate has the license text.
- `webdiff site` checks the links and the assets of the new site (f0011, step 1). Each URL with a problem
  gets one result, with the pages where it occurs:
  - `broken`: a URL on the new site with a 4xx or 5xx status, or no response.
  - `to_old_host`: a URL on the host of the old site.
  - `to_staging`: a URL on a host of the new option `--staging-host` (or `site.staging_hosts`).
  - `mixed_content`: an `http://` asset on an `https://` page.
  - `redirected`: a URL on the new site that goes through a redirect. It is information only.

  The check sends one `HEAD` request for each asset on the new site, and no request to an other host. The
  new class `--fail-on links` counts each result but `redirected`. The text, the JSON, and the HTML report
  have the results. The library has them as `site::Report::links`.
- `webdiff site --check-external` also checks the links and the assets on other hosts (f0011, step 2).
  - The requests go one at a time for each host, at least 1 second apart, with no header and no credentials
    of the site. A host that answers 429 or 503 gets no more requests.
  - The guard refuses an internal service. A 401, 403, 429, or 503 status is no proof of a broken link.
  - The JSON report counts the requests in `results.links.external`, and the URLs with no status in
    `results.links.external_unchecked`.
  - The project file has the key `site.check_external`, and the library has
    `site::Check::with_external_check`.
- A redirect loop of a link or an asset on the new site is now `broken`, not `redirected`.
- `webdiff site` marks each missing page and each new page that a `robots.txt` explains (f0022). A marked
  page still counts for `--fail-on`.
  - A missing page: `robots.txt` of the new site disallows its expected URL.
  - A new page: `robots.txt` of the old site disallows a URL of the old site that maps to it.
  - The text and the HTML report name `robots.txt` for each such page.
  - The JSON report has `robots_disallowed` for each missing and new page. It also has the number of
    disallowed links of each site (`sites.old.robots_disallowed`, `sites.new.robots_disallowed`).
  - The library has the links as `Crawl::robots_disallowed`, and the marks as
    `site::Report::robots_disallowed`.
- `webdiff plan` writes a load test plan for driller (`benchmark.yml`) from a crawl of the new site (f0021).
  The plan has one request for each page with a 2xx status, in the order of the crawl. `--iterations` and
  `--users` set the `iterations` and the `concurrency` of the plan. driller refuses more users than
  iterations, so `--users` alone gives one iteration for each user. For a site behind Basic Auth, each request
  gets the header `Authorization: 'Basic {{ WEBDIFF_BASIC_AUTH }}'`, so the plan has no secret. The library
  has the plan as `webdiff::plan::Plan`.
- `webdiff site --format html` writes the HTML report (f0014): one self-contained page for a person who does
  not read JSON. It has a summary with the status of each result class, a filter for each class, and a table
  for each check. It also has the content diffs. The page has no script and loads nothing. In the library,
  `site::Report::to_html` gives it, with the feature `html`.
- The project file `webdiff.yml` describes a migration check (f0007): the sites, the mapping rules, the
  crawl settings, and the options of `site` and `redirects`. webdiff reads it only with `--config`, so a
  file of a cloned repository does nothing until you name it. An option of the command line overrides the same value of the file. A placeholder
  `${NAME}` in `basic_auth` takes the value of an environment variable that starts with `WEBDIFF_`.
  `webdiff init` writes a commented example. The reader is the YAML library yqr, so each error names its
  line and column.
- `webdiff site` takes `OLD` and `NEW` from the project file when the command line has none.
- New crawl controls (f0008), as global options and as keys of the `crawl` section of the project file:
  - `--concurrency <N>` sets the maximum number of requests of each crawl at the same time. The default
    stays 16. A crawl refuses a value below 2, because a crawl of `spider` 2.54.2 with 1 can lose pages
    (b0020). The redirect check of `webdiff redirects` accepts 1 or more.
  - `--user-agent <TEXT>` sets the `User-Agent` header. The default is `webdiff/<version>`. Before, the
    crawl sent a random user agent of a browser. A text with a control character is a usage error.
  - `--include <REGEX>` crawls only the URLs that match, and the start URL.
  - `--from-sitemap` also crawls the URLs of `/sitemap.xml`, so the crawl finds the pages that no link
    reaches.
  - `--ignore-robots` disables the respect for `robots.txt`.
- The access to a staging site (f0008), as global options and as keys of the `crawl` section:
  - `-H`, `--header <NAME: VALUE>` and `--cookie <NAME=VALUE>` go with each request. An `Authorization`
    header, a `Cookie` header, or a cookie keeps the crawl on the origin of its start URL. Each other header
    goes to each host of the crawl. No log shows the values.
  - `--resolve <HOST:PORT:ADDRESS>` gives the address of a host with no DNS entry, as in curl. The guard
    checks the address as a DNS answer.
  - In `webdiff site`, `--cookie` and the `Authorization` and `Cookie` headers go only to the new site.
    The old site and the new site of a CMS migration have different credentials.
  - The redirect check sends a header with credentials only to the origin of `--host`. The source of the
    old URLs gets the options of the old site, unless it is on that origin.
- `webdiff::redirects::Options` has `origin_headers`: the headers for each request on the origin of the
  request URL.
- `webdiff site` compares the SEO metadata of each matched page pair (f0009). The crawl reads the metadata,
  so the check sends no extra request. The fields:
  - The title, the meta description, and the meta robots value.
  - The canonical and `hreflang` links, and the first `<h1>`.
  - The Open Graph fields, and the JSON-LD types.
  - A URL field of an old page goes through the mapping rules first.
  - It reports a canonical link to an other host, a new `noindex`, and the same title on more than one page.
  - The text output has `seo` lines, and the JSON report has `results.seo` and `summary.seo`.
  - The new class `seo` of `--fail-on` is not in the default.
- `webdiff::seo` reads and compares the SEO metadata of pages, with the Cargo feature `seo`. Its parser is
  `lol_html`.
- `webdiff site` compares the main text of each matched page pair (f0010, step 2). The crawl reads the text,
  so the check sends no extra request.
  - The text comes from the `main` element of each page. A page with no `main` element gives the text of the
    whole page, with no `header`, `nav`, `footer`, and `aside`, and a line on stderr.
  - A pair with a score below 0.95 is `changed`, and a pair from 0.95 to 1 (not 1) is `edited`. The same
    text in other markup has the score 1.
  - Each page of the new site with mojibake is a result, for example `GrÃ¶ÃŸe` in place of `Größe`.
  - The text output has `content` lines and the count `Content: N`. The JSON report has `summary.content` and
    `results.content`, with the diff of each pair.
  - `--fail-on content` gives exit status 1 for a `changed` pair, or for a page with mojibake that its old page
    does not have (f0010, step 3).
  - `--content-diff <FILE>` writes an HTML page for a visual inspection. It marks the removed and the added
    words of each page pair, and the mojibake of the new site. It loads nothing, so it opens with no network
    access.
  - The project file gives the element of the main text of each site in `sites.old.content` and
    `sites.new.content` (`main_selector` and `exclude`), and the threshold in `content.threshold`.
    `site.content_diff` gives the file of the page.
- The library compares the text in its site check (f0010, step 2). `Check::with_selectors` gives the
  selectors of each site, and `Check::with_content_threshold` the threshold. `Report::content` gives the
  results. The class `FailClass::Content` counts the `changed` pairs and the new mojibake.
  `Crawler::with_content` reads the text of each page into `Crawl::content`.
- The new Cargo feature `html` of the library, on by default, gives `site::Report::content_html`: the content
  diff page (f0010, step 3). Its template is MiniJinja 3, embedded in the binary.
- `webdiff site` compares `robots.txt` and the sitemaps of both sites (f0023), as SEO results:
  - A rule of the new `robots.txt` that disallows pages that the old file allows.
  - A URL of the old sitemap that the new sitemap does not list, after the mapping.
  - A URL of the new sitemap that gives no 2xx status in the crawl.
  - A new site with no sitemap, when the old site has one.
- `webdiff::seo::robots` reads a `robots.txt` file, as RFC 9309 defines it.
- The settings of one site (f0008): the old site and the new site of a CMS migration have different
  credentials.
  - `--old-header <NAME: VALUE>` and `--old-cookie <NAME=VALUE>` go only to the old site.
  - `sites.old.crawl` and `sites.new.crawl` of the project file override `crawl` for that site, key by key.
  - A header of a higher layer replaces the header with the same name. The credentials of `crawl` go only to
    the new site. The credentials of the section of a site go only to the origin of the `url` of that site.
  - The JSON report has the `limit` of each site. `options.limit` is `null` when the two limits differ.
- The `webdiff redirects` command checks the redirects of the old URLs (f0005). It sends the path of each
  old URL to `--host`, follows the chain one step at a time, and gives each URL one result: `ok`,
  `wrong_target`, `not_permanent`, `chain_too_long`, `broken`, or `loop`. The old URLs come from a sitemap,
  a crawl, or a text file (`--from`). The report is text or JSON, and `--fail-on` sets the exit status. The
  credentials of `--host` go to each request as Basic Auth.
- `webdiff::redirects` has the check for the library: `check`, `Chain`, `Step`, and `Outcome`.
- The `webdiff site OLD NEW` command compares the page inventory of an old site and a new site:
  - It crawls the two sites at the same time. Each site can have its own crawl settings (f0008).
  - It maps each page of the old site to its expected URL on the new site. The mapping replaces the scheme,
    the host, and the port with the origin where the crawl of the new site landed. `--map FROM=TO` adds a
    path rule: a path prefix (`/de/produkte/=/de/products/`) or a regular expression
    (`^/news/(\d+)/(.*)$=/blog/$1-$2`). A rule matches the decoded path, so `/de/größe/` works.
  - It prints each missing page and each new page, and the count of matched, missing, and new pages.
  - `--strict-trailing-slash` treats `/blog/` and `/blog` as different pages.
  - The comparison ignores pages on other hosts, for example the target of a link to another site.
  - The output hides the password of a URL with credentials.
  - `--format json` writes the full JSON report (schema version 1), and `--output <FILE>` writes the result
    into a file. The text output lists the first 20 entries of each class.
  - The exit status is 0 for a complete comparison. It is 1 when a class of `--fail-on` (default `missing`)
    has an entry. It is 2 for an invalid argument, or for a site with no reachable page.
- The `inventory` module of the `webdiff` crate: `CrawledPage`, `Inventory`, `Normalizer`, `MapRule`,
  `UrlMapper`, and `compare`. It does no network I/O, so another tool can compare the crawls that it makes
  itself.

- The benchmark of the CLI and the library across releases (`bench/`, package `webdiff-bench`):
  - `webdiff-bench run` times `webdiff site` with hyperfine 2.0.0 on generated sites of 100 and 1,000
    articles, and runs criterion benchmarks of `webdiff::inventory`. It writes one result file.
  - `webdiff-bench compare` compares a result file with the result file of the previous release. It warns
    about each metric that is worse by more than 10 percent.
  - The Benchmark workflow runs both for each release tag. The results of the releases go into
    `benchmarks/results/`.
- The library crawls a site (f0015): the module `webdiff::crawl`, with the Cargo feature `crawl`, on by
  default. Disable it with `default-features = false` for the inventory comparison only.
  - `Crawler::new(url, &Options)` builds a crawl, and `Crawler::run` gives a `Crawl` with the crawled
    pages. `Options` has the crawl settings of the CLI, for example `limit`, `exclude`, `headers`, and
    `resolve`.
  - The crawl has the guard against requests to internal services. `crawl::guard::apply` adds it to an own
    client.
  - `Crawler::on_notice` gives the notices of a crawl, for example the URLs that `robots.txt` disallows.
  - `crawl::sitemap` reads a sitemap and a `robots.txt`. `crawl::credentials` makes the headers of a site
    behind Basic Auth.
  - A crawl that cannot start is `Error::NotStarted`, with the reason in `crawl::NotStarted`.
- The library compares two sites (f0015): the module `webdiff::site`, with the features `crawl` and `seo`.
  `Check::new(old, new, options).run()` crawls both sites, and compares their page inventories, the SEO
  metadata of each page pair, and their `robots.txt` files and sitemaps. The `Report` gives the JSON report
  of `webdiff site` (`Report::to_json`), its text output (`Report::text`), and the classes of `fail_on` with
  an entry (`Report::failing`). `Check::on_notice` gives the notices of the comparison. A crawl with no page
  is `Error::NoPage`.
- The library checks the redirects of a list of old URLs (f0015): `webdiff::redirects::Check`, with the
  feature `crawl`. `Source` gives the old URLs from a sitemap, a crawl, a text file, or a list. The `Report`
  gives the JSON report of `webdiff redirects`, its text output, and the outcomes of `fail_on` with a chain.
- The example `site` (`examples/site.rs`) compares two sites through the library in less than 30 lines
  (f0015).
- The library compares the text of an old page with its new page (f0010, step 1). The module is
  `webdiff::content`, with the new Cargo feature `content`, on by default. `webdiff site` does not use it
  yet.
  - `Text::extract(html, &selectors)` reads the main text of a page: one line for each block element, with
    no `script`, `style`, hidden, or excluded elements. `Selectors::new(main)` and `with_exclude` give the
    main element and the excluded elements of a site. With no main element, the text comes from the whole
    page, with no `header`, `nav`, `footer`, and `aside`.
  - `content::compare(&old, &new)` gives the similarity score of the words, from 0 to 1, and a line diff
    that marks the changed words. The same text with other markup has the score 1.
  - `Text::mojibake()` finds UTF-8 text that a program read as Latin-1 or Windows-1252, for example
    `GrÃ¶ÃŸe` in place of `Größe`, and the replacement character U+FFFD.
  - A selector that is not valid is `Error::Selector`.
- The SEO metadata decodes the HTML entities as a browser does (f0010). A legacy entity needs no semicolon,
  for example `&copy 2020`, but in an attribute it stays before a letter, a digit, or `=`. A numeric
  reference from `&#128;` to `&#159;` gives the character of Windows-1252, for example `&#146;` gives `’`.
- `webdiff::utils::shown` and `shown_text` hide the password of a URL for a message. The crate re-exports
  `regex`, for the patterns of `crawl`.

### Changed

- The CLI package has the name `webdiff_cli`, the name of the crate on crates.io (f0016). Its binary stays
  `webdiff`. Run it from the workspace with `cargo run -p webdiff_cli`.
- A site comparison is faster (f0024). The crawl parses the HTML of each page one time for the SEO metadata
  and the main text. The comparison of the page pairs runs on all threads of the machine, or on the number of
  `Check::with_content_threads`. On a machine with 28 threads, 2,000 changed page pairs take 51 ms in place of
  154 ms.
- The score of a page pair has no time limit, so it is the same on each run (f0024). Up to 10,000 words
  together, it comes from a minimal diff of the words. Above that, it counts the words in common, in any
  order. Before, a slow or busy machine could lower the score of a long page.
- The crawl respects `robots.txt` by default (f0008). It requests no URL that `robots.txt` disallows, and
  it waits the `Crawl-delay` of the file when it is longer than `--delay`. A message on stderr gives the
  number of disallowed URLs, and a longer wait. A start URL that `robots.txt` disallows is an error that
  names `robots.txt`. A page that only one of the two sites disallows shows as missing or new.
  `--ignore-robots` gives the earlier behavior.
- `--exclude` is the new name of `--blacklist-url` (f0008). `--blacklist-url` stays as an alias.
- `--user-agent` and `--concurrency` also apply to the requests of `webdiff redirects`.
- The feature `seo` of the library is on by default (f0015). The feature `crawl` adds `serde` for the JSON
  reports (b0022).
- `webdiff site` compares the sites through the library (f0015). Its text output names no option:
  - A crawl that stopped at its limit gives "stopped at its limit of N pages".
  - A long list ends with "The JSON report lists all of them".

  The field `tool.version` of the JSON report is the version of the library. It is also the version of the
  CLI.
- `webdiff redirects` checks through the library (f0015). Its text output names no option:
  - An old URL that matches a pattern of `--exclude` gives "because they match a pattern of `exclude`".
  - A long list ends with "The JSON report has all of them".

  A pattern of `--exclude` that is not valid gives "The redirect check cannot start: ...".
- The CLI crawls through the library, so it has no `spider` dependency (f0015). A redirect that the guard
  refuses for `--exclude` gives the reason "a redirect to a URL that matches a pattern of `exclude`". A
  sitemap index that lists a URL that the guard refuses gives "The sitemap ... cannot be read: the index
  lists ...". A line of a `--from` file that is not a URL shows only its part after the last `@`, because
  the part before it can be a password.
- The example `crawl` crawls through `webdiff::crawl`, so it obeys `robots.txt`. A crawl that finds no page is
  an error with exit status 1. The file name has no password. The examples crate has no `spider` dependency.
- `webdiff::utils::fetch_page_html_raw` returns `webdiff::Result<PageResponse>` (b0008, f0015). A failed
  request, a URL that is not an `http` or `https` URL, or a body that cannot be read is an error. Before, the
  function gave `200 OK` with no content. An error status, for example 404, is not an error. The message of
  an error hides the password of the URL.
- The library has one error type, `webdiff::Error`, and `webdiff::Result` (f0015). It has the variants of
  the fetch, and `Error::Rule` for a mapping rule that is not valid.
- Each request of the library has a time limit of 30 seconds by default (`utils::DEFAULT_TIMEOUT`). The
  limit replaces a timeout of the client of the caller. `utils::fetch_page_html_raw_with` with
  `utils::Limits`, and `redirects::Options::timeout`, change it.
- The body of a page has a size limit of 64 MiB by default (`utils::DEFAULT_MAX_BYTES`). A larger body is
  `Error::TooLarge`.
- `MapRule::from_str` returns `webdiff::Error`, with the reason in `Error::Rule`. `Error::report` gives the
  message of an error with each cause, and the CLI uses it for a sitemap or a `robots.txt` that cannot be
  read.
- The library has `#![warn(missing_docs)]`, so the quality gate fails for a public item with no doc comment.
- After an error status, `fetch_page_html_raw` reads the body, so the connection goes back to the pool.
- The minimum supported Rust version is 1.100.1. Release 0.1.0 declared none. The development toolchain is
  Rust 1.100.1.
- The workspace uses Cargo resolver 3. It prefers dependency versions that fit `rust-version`.
- The dependencies are at their latest versions for Rust 1.100.1, for example `spider` 2.54.2, `tokio`
  1.54.1, and `reqwest` 0.13.5. The fixture server uses `base64` 0.23.

### Removed

From the CLI. A script that uses this command fails with a usage error (exit status 2):

- The `webdiff website` command. It crawled one site, created an empty directory, and discarded the result
  (b0006). Use `webdiff site`.

From the `webdiff` crate. These are breaking changes of its 0.1.0 API, but no code used the removed items:

- The `cache` feature of the `webdiff` crate. It had no implementation, and with it on, the crate did not
  compile.
- The `cache_chrome_hybrid`, `chrome`, `headers`, and `sitemap` features of the `webdiff` crate. They had no
  implementation.
- From the `webdiff` crate:
  - The module `configuration` and its `Configuration` type (f0015). No code read them.
  - `utils::put_hybrid_cache`, an empty function, and `utils::HttpResponse` and `utils::HttpVersion`, which
    only its signature used.
  - `PageResponse::headers`, the field of the `headers` feature.
  - `PageResponse::error_for_status`, which no code set (b0008), and `Default` of `PageResponse`, which gave
    the status `200 OK`.
  - `utils::log`, which had only one caller with a broken message (b0008), and the `log` dependency.
  - The re-exports of `CaseInsensitiveString`, `tokio`, `tokio_stream`, and `string_concat`.
    `webdiff::reqwest` and `webdiff::url` stay, because the public API uses their types.
- Unused dependencies: `minijinja`, `serde-xml-rs`, `strum`, `smallvec`, `compact_str`,
  `case_insensitive_string`, and `string_concat` of `webdiff`, and `serde_json` of the CLI. `spider` and
  `tokio` came back with the feature `crawl` (f0015).

From the examples:

- The placeholder example `example`, which printed only "Hello, world!".

### Fixed

- `--from-sitemap` crawls the links of the sitemap pages after a start URL that redirects (b0023). `spider`
  2.54.2 builds the scope of the second crawl from the start URL again:
  - After a redirect to an other host, the second crawl refused each link on the landed host.
  - After a redirect to an other scheme, it gave each link the scheme of the start URL, so it could request
    pages again.
- A crawl accepts `--concurrency 2` and 3 (b0020). Only a limit of 1 can lose pages: `spider` 2.54.2 then
  ends the crawl after the first page with no new link (spider-rs/spider#460).
- A build of the library with only the feature `seo` gives no warning about an unused `serde` (b0022). The
  feature no longer turns on `serde`. The library denies the cargo lint `unused_dependencies`, and the
  quality gate checks each feature alone with it.
- `cargo test --workspace` gives no warning about unused dependencies of `webdiff-bench` (b0018). The tests
  also run each criterion benchmark one time, in the test mode of criterion.
- The help of `--delay` has no typo, and the `webdiff` crate has real keywords, no `[badges]` table, and no
  category `command-line-utilities` (b0017).
- The help of `--tld` says what the option does (b0017). The crawl follows the links to each host with the
  same root domain as the start host: its last two labels. For `www.example.co.uk`, this is each host that
  ends in `.co.uk`, also of other owners.
- `examples/README.md` describes what the examples do (b0016): their output, their exit statuses, and the
  rule to crawl only sites that you may test. `.gitignore` ignores the output file of `crawl` in each
  directory, and the file name has only letters, digits, `.`, `-`, and `_`.
- A crawl sent Basic Auth only for its start URL (b0021). `spider` removes the credentials from each link
  that it finds, so each other page of a staging site got HTTP 401. Now the client of the crawl sends the
  Basic Auth of the start URL with each request. The crawl then stays on the origin of the start URL. It
  follows no link and no redirect to an other host, scheme, or port, and `--tld` is an error. The log of
  `--verbose` no longer shows the password of the start URL.
- In a crawl with Basic Auth, a page that redirects to an other origin is a page on an other host, as
  without credentials. The crawl sends no request to that origin. A start URL that redirects to an other
  origin gives an error with advice.
- A `%` in the `user` or the `password` of `basic_auth` in the project file was decoded, so `ab%41c` became
  `abAc`. The password stays as it is in the file now.
- A sitemap index of a site behind Basic Auth gave HTTP 401 for each of its sitemaps. Each sitemap on the
  origin of the index gets its credentials now.
- `fetch_page_html_raw` reported a redirect for a URL in an other form of the same URL, for example with no
  `/` path, with a host in upper case, or with a user name and a password (b0009). It now compares the
  parsed URLs, with no user name and no password.
- `fetch_page_html_raw` lost the final URL of a redirect to an error status, for example a 301 to a page that
  does not exist (b0010). `final_url` is now set for each status.
- The global options `--limit`, `--depth`, `--blacklist-url`, and `--accept-invalid-certs` had no effect
  (b0005). The crawl now applies them:
  - `--limit` must be 1 or more. A crawl that stops at the limit gives a partial comparison. The text report
    and stderr say so, and the JSON report has the new fields `sites.*.limit_reached` and `options.limit`.
  - `--depth` counts the path segments of a URL, as spider does, not the links from the start page. The
    crawl always requests the start URL.
  - `--blacklist-url` takes one regular expression, and you can give it more than one time. It was a
    comma-separated list, but a regular expression can contain a comma. It applies to the links and to the
    redirects. A pattern that is not valid, or that matches a start URL, is an error.
  - `--accept-invalid-certs` applies to both sites.
- A link could send the crawl to an internal service (b0019). Examples are an other port of an internal start
  host, and with `--tld`, a proxy host or the cloud metadata service. The crawl now gives spider a blacklist
  with the rules of the redirect guard. The CLI turns on the `regex` feature of spider for it.
- A regex mapping rule with a reference to a group that does not exist gave a wrong expected URL, with no
  error (b0015). The `regex` crate replaces such a reference with an empty string. Examples are `$2` with one
  group, and `$1x`, which is the group `1x`. A rule with such a reference is now a usage error. For `$1x`, the
  error says to write `${1}x`. `RuleError` of `webdiff::inventory` has two new variants for these errors:
  `UnknownGroup` and `UnclearReference`.
- A redirect to a host name that resolves to an internal address passed the guard of the crawl (b0014). An
  example is a name that points to the cloud metadata service. A DNS resolver now checks the addresses at
  each connection. The start host keeps the internal addresses of its first answer, so DNS rebinding does not
  pass. Before the crawl, webdiff resolves the start host and each proxy name. The crawl refuses a redirect
  to a proxy host.
- An other scheme of an internal start host is an other site, as an other port is. For example, the crawl
  refuses a redirect from `http://staging.corp/` to `https://staging.corp/` when the host is internal.
  Start the crawl with the final URL.
- A crawl refused each redirect on a loopback or private host, also inside one host (b0011). A staging site
  on an internal address lost each page behind a redirect. The crawl now follows a redirect on its own host
  and port. It still refuses a redirect to an other internal site or service, also on an other port of the
  same host.
- `webdiff page` needs `http` or `https` URLs, as `webdiff site` does. A URL with no scheme is a usage error
  (exit status 2).
- `webdiff page` panicked in a debug build, also with `--help`, because `--url1` and `--url2` both had the
  short flag `-u` (b0003). `--url2` has no short flag now.
- The CLI exited with status 0 after an error (b0007):
  - A run with no arguments prints the help and exits with status 2. A run with options but no subcommand
    gives a usage error with status 2.
  - `webdiff page` exits with status 2 when its crawl cannot start, when the crawl finds no page, or when
    stdout cannot be written.
  - A closed stdout, for example `webdiff page ... | head`, ends the program normally, with no panic.
- `webdiff page` writes its status line to stderr, so stdout holds only the URLs. It hides the password of
  each URL, and its help text says that it does not use `--url2` yet (f0020).
- A fast crawl of `webdiff site` lost pages, so the comparison reported false missing and new pages (b0012).
  The CLI now collects each page in a callback of `spider`, in the crawl task of the page, with no channel
  that can overflow.
- A crawl opened a new TCP connection for almost each request, and repeated runs could exhaust the local
  ports (b0013). The crawl of each site now sends at most 16 requests at the same time, so a crawl of 1,000
  pages uses about 17 connections.
- Two clippy errors in the `webdiff` crate, and a doc comment on the `CaseInsensitiveString` re-export that
  described a different item.

## 0.1.0 - 2024-06-29 [YANKED]

The owner yanked `webdiff` 0.1.0 and `webdiff_cli` 0.1.0 on crates.io on 2026-12-01 (f0029). Use 0.2.0 or a later
version.
