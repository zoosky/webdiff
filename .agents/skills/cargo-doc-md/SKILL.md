---
name: cargo-doc-md
description: Look up the API of a Rust crate that webdiff uses, in Markdown files that match the versions in Cargo.lock (target/doc-md/). Use it before you write or change code that calls a dependency, for example spider, reqwest, tokio, url, regex, axum, or clap, and when you are not sure of a signature, a type, or a feature flag.
---

# Crate documentation in Markdown (cargo-doc-md)

`cargo-doc-md` writes the rustdoc of each crate as Markdown files into
`target/doc-md/`. These files match the exact versions in `Cargo.lock`, so
prefer them to memory and to web pages. `target/` is not in git, so each
checkout generates its own files.

## When to use

- Before you write or change code that calls a dependency.
- When you are not sure of a signature, a trait bound, an error type, or a
  Cargo feature of a crate.
- After `cargo update` or a version bump, because the API can change.

## Look up a crate

1. Make sure that the files are current. Generate them again (see below)
   when `target/doc-md/index.md` does not exist, or when `Cargo.lock` is
   newer than `target/doc-md/index.md`:

   ```bash
   [ Cargo.lock -nt target/doc-md/index.md ] && echo "generate the docs again"
   ```

2. Read `target/doc-md/index.md`, the master index of all documented
   crates. Or go directly to `target/doc-md/<crate>/index.md`. A hyphen in a
   crate name becomes an underscore in the directory name:
   `percent-encoding` is in `target/doc-md/percent_encoding/`.
3. The crate index links to one file for each module, for example
   `target/doc-md/url/host.md` for the module `url::host`.

## Generate the docs

Run the commands from the repository root. The root `Cargo.toml` is a
virtual workspace manifest, so name the packages. A plain
`cargo +nightly doc-md` fails with "is a virtual manifest".

```bash
# Some crates and their dependencies (faster). Use this in most cases.
cargo +nightly doc-md --include-private -p spider -p reqwest

# The library crates of the workspace and all their dependencies (slow:
# spider has several hundred dependencies).
cargo +nightly doc-md --include-private --workspace
```

## Requirements

- `cargo-doc-md` is installed: `cargo install cargo-doc-md`.
- The `nightly` toolchain is current. `cargo-doc-md` always runs
  `cargo +nightly` for the rustdoc JSON, also when you start it with an other
  toolchain. The workspace members need Rust 1.100 or later
  (`rust-version`), so an older nightly fails for them with
  "rustc 1.99.0-nightly is not supported". Update it with
  `rustup update nightly`.

## Known limits

- Proc-macro crates (`proc-macro2`, `quote`, `syn`, `synstructure`,
  `unicode-ident`) fail to document. The summary lists them as failed.
  Ignore them: they are build tools, not APIs that webdiff calls.
- Crates with no library target are skipped: `cli` (the binary `webdiff`),
  `webdiff-bench`, and `webdiff_examples`. Read their source in `cli/src/`,
  `bench/src/`, and `examples/`.

## Key crates of webdiff

| Crate | Purpose in webdiff | Doc path |
|-------|--------------------|----------|
| `spider` | The crawler of the CLI and the examples | `target/doc-md/spider/` |
| `reqwest` | The HTTP client of the library | `target/doc-md/reqwest/` |
| `tokio` | The async runtime | `target/doc-md/tokio/` |
| `url` | The URL type of `webdiff::inventory` | `target/doc-md/url/` |
| `regex` | The regular expression mapping rules | `target/doc-md/regex/` |
| `percent-encoding` | The decoded paths of the mapping rules | `target/doc-md/percent_encoding/` |
| `thiserror` | The error types | `target/doc-md/thiserror/` |
| `clap` | The command lines of the CLI, the bench, and the fixture server | `target/doc-md/clap/` |
| `serde`, `serde_json` | The JSON data, for example the result files of the bench | `target/doc-md/serde/`, `target/doc-md/serde_json/` |
| `axum` | The HTTP server of the fixture server | `target/doc-md/axum/` |
| `toml` | The route tables of the fixture sites | `target/doc-md/toml/` |
| `criterion` | The library benchmarks of `webdiff-bench` | `target/doc-md/criterion/` |
| `proptest` | The property tests of the library | `target/doc-md/proptest/` |
