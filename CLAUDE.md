# Claude Code guidelines for this repository

## Git commit rules

- **Never add AI attribution to commits.** Do not append `Co-Authored-By: Claude ...`,
  `Claude-Session: ...`, "Generated with Claude Code", or any similar trailer or footer
  to commit messages, PR titles, or PR bodies. Write plain commit messages describing
  the change only. (This is also enforced via `includeCoAuthoredBy: false` in
  `.claude/settings.json`.)

## Project notes

- Rust workspace with three crates: `webdiff` (library), `cli` (binary `webdiff`),
  and `examples`.
- Edition 2024, `rust-version = 1.85`.
- Verify changes with `cargo build --workspace --all-targets`, `cargo test --workspace`,
  and `cargo fmt --check` before committing.
