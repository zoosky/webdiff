---
name: cargo-doc-md
description: Find the API of a Rust crate that webdiff uses, in Markdown files that match Cargo.lock (target/doc-md/). Use it before you write code that calls a dependency. Use it when you are not sure of a signature, a type, or a feature flag.
---

# Crate documentation in Markdown (cargo-doc-md)

`cargo-doc-md` writes the rustdoc of each crate as Markdown files into
`target/doc-md/`. The files match the versions in `Cargo.lock`, so prefer
them to memory and to web pages. `target/` is not in git, so each checkout
makes its own files.

## When to use

- Before you write or change code that calls a dependency.
- When you are not sure of a signature, a trait bound, an error type, or a
  Cargo feature of a crate.
- After `cargo update` or a version bump. The API can change.

For a crate of this workspace (`webdiff`, `cli`, `webdiff-fixture-server`,
`webdiff-bench`), read its source in the repository.

## Find the API of a crate

1. Check the folder of the crate. Generate it when it does not exist, or
   when `Cargo.lock` is newer than it. The test works in bash and in zsh:

   ```bash
   crate=reqwest
   if [ ! -f "target/doc-md/$crate/index.md" ] || [ Cargo.lock -nt "target/doc-md/$crate/index.md" ]; then
     cargo doc-md -p "$crate"
   fi
   ```

   For a crate name with a hyphen, the folder name has an underscore:
   `percent-encoding` is in `target/doc-md/percent_encoding/`.

2. Read `target/doc-md/<crate>/index.md`. It links to one file for each
   module, for example `target/doc-md/url/host.md` for the module
   `url::host`.

`target/doc-md/index.md` lists only the crates of the last run. Each run
keeps the folders of earlier runs. So check the folder of the crate, not
this index.

## Generate the docs

Run the commands from the repository root:

```bash
# One crate or more, with their dependencies.
cargo doc-md -p spider -p reqwest
```

- Always name the crates with `-p`. The root `Cargo.toml` is a virtual
  manifest, so `cargo doc-md` with no `-p` fails with "is a virtual
  manifest".
- `--workspace` documents only the library crates `webdiff` and
  `webdiff-fixture-server`, and their normal dependencies. It skips the
  binary crates and the dev-dependencies, so it does not document `yqr`,
  the YAML reader of the CLI.
- Do not use `--include-private` for a dependency. It adds the private
  items, and the files do not mark them. Code that calls a private item does
  not compile.
- Do not give a toolchain (`cargo +nightly`). `cargo-doc-md` always runs
  `cargo +nightly` for the rustdoc JSON.

## Requirements

- `cargo-doc-md` is installed: `cargo install cargo-doc-md`.
- The `nightly` toolchain is current. Some crates need a newer Rust than an
  old nightly has. For example, the workspace members need Rust 1.100.1, and
  nightly 1.99.0 fails with "rustc 1.99.0-nightly is not supported". Update
  it with `rustup update nightly`.

## Known limits

- Some host-only dependencies of the proc-macro crates fail to document:
  `proc-macro2`, `quote`, `syn`, `synstructure`, and `unicode-ident`. The
  summary lists them as failed. webdiff does not call them, so ignore them.
- A dev-dependency, for example `criterion` or `proptest`, can fail to
  document. Then read its source in `~/.cargo/registry/src/`, in the folder
  of the version in `Cargo.lock`.
- When `Cargo.lock` has two versions of a crate, `-p <crate>` and
  `-p <crate>@<version>` both fail. For example, `Cargo.lock` has `reqwest`
  0.12 and 0.13. The run with the version still writes the rustdoc JSON.
  Convert it, then check its version:

  ```bash
  cargo doc-md -p reqwest@0.13.5          # fails, but writes target/doc/reqwest.json
  cargo doc-md --json target/doc/reqwest.json
  python3 -c "import json; print(json.load(open('target/doc/reqwest.json'))['crate_version'])"
  ```

  The folder does not name the version. When the API differs between the
  versions, read the source of the version that you need.
- The Markdown files do not show the generic parameters of a type, for
  example the `Output` of a boxed `Future`. For an exact signature, read
  the source in `~/.cargo/registry/src/`, in the folder of the version in
  `Cargo.lock`.
- `cargo-doc-md` skips the crates with no library target: `cli` (the binary
  `webdiff`), `webdiff-bench`, and `webdiff_examples`.

## Key crates of webdiff

| Crate | Purpose in webdiff | Folder |
|-------|--------------------|--------|
| `spider` | The crawler of `webdiff::crawl` and of the examples | `target/doc-md/spider/` |
| `reqwest` | The HTTP client of the library | `target/doc-md/reqwest/` |
| `tokio` | The async runtime | `target/doc-md/tokio/` |
| `url` | The URL type of `webdiff::inventory` | `target/doc-md/url/` |
| `regex` | The regular expression mapping rules | `target/doc-md/regex/` |
| `percent-encoding` | The decoded paths of the mapping rules | `target/doc-md/percent_encoding/` |
| `thiserror` | The error types | `target/doc-md/thiserror/` |
| `clap` | The command lines of the CLI, the bench, and the fixture server | `target/doc-md/clap/` |
| `serde`, `serde_json` | The JSON data, for example the JSON report and the result files of the bench | `target/doc-md/serde/`, `target/doc-md/serde_json/` |
| `axum` | The HTTP server of the fixture server | `target/doc-md/axum/` |
| `toml` | The route tables of the fixture sites (`toml` 1) | `target/doc-md/toml/` |
