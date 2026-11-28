# CHANGELOG

## Unreleased

### Added

- The `webdiff site OLD NEW` command compares the page inventory of an old site and a new site:
  - It crawls the two sites at the same time, with the same crawl settings.
  - It maps each page of the old site to the URL where it is expected on the new site. The mapping replaces
    the scheme, the host, and the port. `--map FROM=TO` adds a path rule: a path prefix
    (`/de/produkte/=/de/products/`) or a regular expression (`^/news/(\d+)/(.*)$=/blog/$1-$2`).
  - It prints each missing page and each new page, and the count of matched, missing, and new pages.
  - `--strict-trailing-slash` treats `/blog/` and `/blog` as different pages.
  - An invalid argument, or a site with no reachable page, gives exit status 2.
- The `inventory` module of the `webdiff` crate: `Normalizer`, `MapRule`, `UrlMapper`, `CrawledPage`, and
  `compare`. It does no network I/O, so another tool can compare the crawls that it makes itself.

### Changed

- The minimum supported Rust version is 1.88 (was 1.85). The locked dependencies need 1.88, so a build
  with 1.85 to 1.87 failed.
- The workspace uses Cargo resolver 3. It prefers dependency versions that fit `rust-version`.

### Removed

These are breaking changes of the 0.1.0 API of the `webdiff` crate. No code used the removed items.

- The `cache` feature of the `webdiff` crate. It had no implementation, and with it on, the crate did not
  compile.
- The `cache_chrome_hybrid`, `chrome`, `headers`, and `sitemap` features of the `webdiff` crate. They had no
  implementation.
- From the `webdiff` crate:
  - The fields of `Configuration` that no code read. `tld` and `delay` stay.
  - `utils::put_hybrid_cache`, an empty function, and `utils::HttpResponse` and `utils::HttpVersion`, which
    only its signature used.
  - `PageResponse::headers`, the field of the `headers` feature.
  - The re-exports of `CaseInsensitiveString`, `tokio`, `tokio_stream`, and `string_concat`.
    `webdiff::reqwest` and `webdiff::url` stay, because the public API uses their types.
- Unused dependencies: `minijinja`, `serde-xml-rs`, `strum`, `smallvec`, `compact_str`,
  `case_insensitive_string`, `string_concat`, and `spider` of `webdiff`, and `serde_json` of the CLI.
  `tokio` is a dev-dependency of `webdiff` now.
- The `webdiff website` command. It crawled one site, created an empty directory, and discarded the result
  (b0006). Use `webdiff site`.

### Fixed

- Two clippy errors in the `webdiff` crate, and a doc comment on the `CaseInsensitiveString` re-export that
  described a different item.

## 0.1.0
