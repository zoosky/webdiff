# CHANGELOG

## Unreleased

### Changed

- The minimum supported Rust version is 1.88 (was 1.85). The locked dependencies need 1.88, so a build
  with 1.85 to 1.87 failed.
- The workspace uses Cargo resolver 3. It prefers dependency versions that fit `rust-version`.

### Removed

- The `cache` feature of the `webdiff` crate. It had no implementation, and with it on, the crate did not
  compile.

### Fixed

- Two clippy errors in the `webdiff` crate, and a doc comment on the `CaseInsensitiveString` re-export that
  described a different item.

## 0.1.0
