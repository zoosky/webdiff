# CHANGELOG

## Unreleased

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
  - The re-exports of `CaseInsensitiveString`, `tokio`, `tokio_stream`, `url`, and `string_concat`.
    `webdiff::reqwest` stays, because the public API uses its types.
- Unused dependencies: `minijinja`, `serde-xml-rs`, `strum`, `smallvec`, `compact_str`,
  `case_insensitive_string`, `string_concat`, `url`, and `spider` of `webdiff`, and `serde_json` of the CLI.
  `tokio` is a dev-dependency of `webdiff` now.
- The dependency of the CLI on the `webdiff` library. The CLI used it only for the `tokio` re-export.

### Fixed

- Two clippy errors in the `webdiff` crate, and a doc comment on the `CaseInsensitiveString` re-export that
  described a different item.

## 0.1.0
