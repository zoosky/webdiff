---
title: "Code review: webdiff"
date: 2026-11-28
source: agent session
ingested: ingested
uid: 01a221dd-d45f-7745-b64a-8649c45f801e
---

I'll start by exploring the project structure and the specs directory to understand the requirements.

Now let me explore the code structure.

The codebase is ~5,800 lines. Let me read the library code first.

Now the CLI files.

Now let me look at the fixture-server and bench code.

Let me check the specs README and the f0015 spec (public library API), plus run the quality gate to see the current state.

Now let me check the git state and run the quality gate to see the current state of the project.

The test job fails only because the pinned nextest (0.9.152) is not installed. Let me verify the tests pass with plain cargo test instead.

The sandbox blocks loopback binds, so the integration tests can't run here. Let me request unsandboxed execution to run the test suite.

All tests pass (with unsandboxed loopback). I noticed two manifest warnings — "unused dependency" in webdiff-bench. Let me examine the manifests and remaining files.

I now have a good picture of the codebase. Let me verify a few specific hypotheses before writing the review.

Let me verify a potential double-encoding issue in `UrlMapper::map` with an already-encoded query.

Let me check a few last details — production line counts, the badges table warning, and the settings files.

Let me do one final end-to-end check of the CLI behavior.

Let me verify the no-unwrap rule in library code and check for any other unwraps.

I have everything I need. Here is the code review.

# Code review: webdiff

## Scope and method

I read the whole workspace (~5,800 lines of Rust across `webdiff/`, `cli/`, `examples/`, `fixture-server/`, `bench/`), the specs under `specs/content/` (f0000–f0019, b0001–b0013), the CI workflow, and the manifests. I ran the quality gate and the test suite, and reproduced the open bugs.

**How to read this review:** findings marked **(spec)** are already tracked in the specs — the review confirms them and adds evidence. Findings marked **(new)** are not in the specs — they are new. Findings marked **(nit)** are style/docs/packaging notes.

## Current state

| Check | Result |
|---|---|
| `fmt`, `clippy`, `clippy-all-features`, `doc`, `msrv`, `specs` | pass |
| `test` (quality gate) | **fails** — the installed `cargo-nextest` is 0.9.132, but `.config/nextest.toml` pins 0.9.152 (`ci.sh` fails with an install command). An environment issue, not a code defect |
| `cargo test --workspace` (run with loopback access) | **all tests pass** (unit + integration + doctests; the two large-site tests need loopback ports, which the sandbox blocks) |
| `webdiff site` on the fixture sites | works — output matches the expected counts |
| `webdiff page --help` | **panics** in debug builds (b0003, reproduced) |
| `webdiff` with no subcommand | prints "No command provided." and exits **0** (b0007, reproduced) |

## Confirmed open bugs (specs)

These are tracked in `b0000-bug-status.md` and verified by reproduction:

- **b0003** — `webdiff page` panics in debug builds. `url1` and `url2` both get `#[clap(short)]` in `cli/src/options/sub_command.rs:11-15`, so clap panics: *"Short option names must be unique for each argument, but '-u' is in use by both 'url1' and 'url2'"*. No test calls `Cli::command().debug_assert()`, so the defect ships.
- **b0005** — `--limit`, `--depth`, `--blacklist-url`, `--accept-invalid-certs` are parsed (`cli/src/options/args.rs:20-32`) but never read. `crawl::website` applies only `--tld` and `--delay` (`cli/src/crawl.rs:54-59`). The help text of `--verbose` ("Print page visited on standard output") describes the wrong behavior.
- **b0007** — exit status 0 after an error: no subcommand (`cli/src/main.rs:65-67`) and the `page` error path (`cli/src/main.rs:29-33`) both return `ExitCode::SUCCESS`. The `site` path correctly exits 2. Also `.unwrap()` on the stdout write at `cli/src/main.rs:46` panics on a closed pipe.
- **b0008** — `fetch_page_html_raw` (`webdiff/src/utils/mod.rs:21-60`): a failed request logs and returns `PageResponse::default()`, whose `status_code` is `200 OK`; stream-chunk errors are dropped silently (`mod.rs:39-42`); the log message passes a literal `{}` that is never substituted (`mod.rs:56`); `error_for_status` is never set.
- **b0009** — `final_url` is set when the raw `target_url` string differs from `res.url()` (`mod.rs:28`), so a normalized input (e.g. `http://example.com` with no path) reports a redirect that did not happen.
- **b0010** — `final_url` is set only in the success branch; a redirect to a 4xx/5xx page loses the final URL (`mod.rs:51-54`).
- **b0011** — spider's default `RedirectPolicy::Loose` screens every redirect hop against loopback/private hosts (`cli/src/crawl.rs:52` — no policy is set), so a redirect on a staging site on an internal address is refused. The fixture tests cannot follow redirects because they run on 127.0.0.1.

## New findings (not in the specs)

**P1 — correctness**

1. **(new) Invalid group references in a regex rule are silently ignored.** `MapRule::from_str` (`webdiff/src/inventory/mapping.rs:136-176`) validates the pattern but never validates the replacement. `regex::Regex::replace` does not error on an out-of-range group reference — I verified `replace("/a/x", "/b/$2")` with a one-group pattern produces `/b/` (the `$2` silently expands to nothing). A typo like `$2` instead of `$1` produces a silently wrong expected URL, which surfaces as a wrong missing/new count. Fix: validate the replacement at parse time (parse each `$N`/`${name}` reference and check it against the pattern's group count), or reject it with `RuleError`.
2. **(new) No timeout on the fetch.** `fetch_page_html_raw` (`webdiff/src/utils/mod.rs:24`) uses the caller's client with no timeout, so a hung server hangs the caller indefinitely. `f0008`/`f0015` should add a default timeout and make it configurable.
3. **(new) `Configuration` is dead code.** Nothing in the workspace reads it — the CLI reads the clap flags directly (`grep` confirms only the definition and its unit test). `webdiff/src/configuration.rs` is a public API that looks useful but is not wired to anything. f0015 proposes the public API; either wire it into the CLI or remove it.

**P2 — user-facing / incomplete**

4. **(new) The `page` command is half-implemented, not just broken.** `url2` is printed but never used (`cli/src/main.rs:24-47`); the command does not compare the two pages at all — it crawls `url1` and prints a `{:?}` debug list of links. The help text says "compare two pages html markup or visual diff", which is not what the command does. f0004 replaces it with positional args; until then, the command should not be advertised as a comparison.
5. **(new) The examples are placeholders.** `examples/example.rs` prints `Hello, world!` while `examples/README.md` describes it as "Simple concurrent run". `examples/crawl.rs` crawls a real site with no delay, no concurrency limit, and no politeness settings, and prints `"N paths"`. The README says "Simple concurrent run" — the example does not do that.
6. **(new) `PageResponse`'s shape.** `error_for_status: Option<Result<Response, Error>>` (`webdiff/src/utils/mod.rs:17`) is never set, and nesting `Result<Response, Error>` inside `Option` is awkward. f0015 redesigns this; until then, either set it or remove it.
7. **(new) `webdiff::utils::log`** is a public function named `log` that takes a `&'static str` message and a data argument, and its format is broken (the `{}` is never substituted — b0008). A public API named `log` with a broken format is a bad look for a crate that publishes its API docs.
8. **(new) `--verbose` help text is wrong** — "Print page visited on standard output"; it turns on `info` logs to stderr (`cli/src/main.rs:14-21`). (Covered by b0005, but the help text deserves its own fix.)

**P3 — hygiene**

9. **(new) Keywords typo** — `url_ckecker` in `webdiff/Cargo.toml` and `examples/Cargo.toml` (crates.io metadata).
10. **(new) `[badges]` table** in `webdiff/Cargo.toml` and `examples/Cargo.toml` — crates.io no longer reads badges; it is dead metadata.
11. **(new) `SKILL.md`** is untracked in the working tree and its "Key Crates" table still lists `minijinja` and `pulldown-cmark`, both removed in f0003. Stale.
12. **(new) `webdiff-bench` manifest warnings** — `cargo test --workspace` warns `unused dependency criterion` and `unused dependency webdiff`. False positive (cargo does not build bench targets for `cargo test`), but it is noisy. Cosmetic.
13. **(nit) Help text typos** — "Comma seperated" (`args.rs:23`), "certficates" (`args.rs:29`).
14. **(nit) `--limit`/`--depth` help text** ("The max pages allowed to crawl") describes a behavior that does not exist yet.

## Best-practice observations

**What is done well**

- The quality gate (`ci.sh`) is one definition of the gate, shared by CI and local runs; the CI matrix runs the same jobs; `ci.sh` fails if the matrix and the job list drift. Genuinely good.
- The `inventory` module is the strongest part of the codebase: property tests for URL normalization and mapping, order-independence tests (`the_result_does_not_depend_on_the_crawl_order`), and a well-documented ranked index (`index_by_key`) that makes the result deterministic.
- The fixture server is a solid test infrastructure: request log, connection counting, truncated bodies, delays, Basic Auth, route tables with strict validation (`deny_unknown_fields`, duplicate-path rejection). Tests run on loopback, never on the network.
- The benchmark tooling is careful: schema versioning, environment comparison note, hyperfine version pin, criterion-home isolation, and a "never times a wrong comparison" check before the timed runs.
- `inventory`/`cli` tests cover the known differences of site-a/site-b, large crawls of 1,000 articles, connection reuse, password masking, and exit codes.
- Library code has no `unwrap`/`expect` outside tests (verified by grep).

**What is weaker**

- **API surface.** The library exposes `reqwest` and `url` re-exports, an unused `Configuration`, a broken `PageResponse`, and a public `log`. f0015 defines the fix; nothing else should ship before it.
- **`inventory` is `pub mod` with no `#![warn(missing_docs)]`** — f0015's acceptance criteria require it; `cargo doc` currently passes with `-D warnings` but the lint is off.
- **`Page` command design** — half-built, untested, and undocumented as incomplete; the README and CLI help imply a working comparison.
- **Docs** — the root README documents `site` well; `examples/README.md` does not match the examples; `cli/README.md` is good. The `Configuration` doc comment does not say that nothing reads it.
- **CLI error paths** — `page` exits 0 on error and panics on closed pipe; `main.rs` mixes `ExitCode` handling inconsistently (`site` → 2, everything else → 0).
- **Tests** — no test for the `page` command (b0003); no test for `fetch_page_html_raw`'s error paths (b0008); no test for the regex replacement validation (new finding 1); no test for `Configuration` (dead code).

## Prioritized recommendations

1. Fix the open bugs in spec order: **b0003 → b0005 → b0007 → b0008/b0009/b0010 → b0011**. Each has a spec with a concrete fix; b0003 and b0007 are the cheapest wins and they block the `page` command and the CI exit codes.
2. Add the regex-replacement validation (new finding 1) — it is a one-file change in `mapping.rs` and prevents silently wrong comparison results.
3. File new specs/bugs for the new findings (`Configuration` dead code is f0015's problem; the rest deserve bug reports) — per rule 17, they should live in `specs/content/bugs/`.
4. Before f0015 lands, do not publish or document the `webdiff` API as stable; keep `PageResponse` and `Configuration` out of the public contract.
5. Fix the examples (or remove the placeholder `example`), and fix the `SKILL.md` table or delete the file.
6. Install the pinned nextest (0.9.152) so the `test` job of the quality gate passes locally.

## Not done

I did not change any code — this is a review. The two large-site tests could not run in the sandbox (loopback bind blocked); they passed in the unsandboxed run. The `specs` job of the gate passes. Nothing was committed.

If you want, I can fix the open bugs (b0003, b0007, b0005) in a branch — they are small, well-specified, and unblock the `page` command and the CI exit codes. Or I can file the new findings as bug reports first.

## Ingestion (2026-11-28)

Each finding was checked on `main` at 90a43ec, after PR #14 to PR #17.
"Confirmed" means that a run or a search showed the defect.

### Bugs that the review confirmed

| Finding | Check | Outcome |
|---------|-------|---------|
| b0003 | `webdiff page --help` exits with status 0 | Resolved in PR #16 |
| b0005 | No code of `cli/src` reads the four flags | Open. PR #14 corrected the help text of `--verbose` |
| b0007 | `webdiff` with no arguments exits with status 2 | Resolved in PR #16 |
| b0008 | A fetch of a closed port gives `status=200 OK`, with no content | Open, confirmed |
| b0009 | A fetch of `http://127.0.0.1:<port>` gives the final URL `.../` | Open, confirmed |
| b0010 | Not run again. The code is the same since f0003 | Open |
| b0011 | `cli/tests/redirect.rs` follows redirects on loopback | Resolved in PR #17 |

### New findings

| No. | Finding | Check | Outcome |
|-----|---------|-------|---------|
| 1 | A regex rule with an invalid group reference | Confirmed. Also `$1x` (read as the group `1x`) and `$idd` give an empty string | b0015 |
| 2 | No timeout on the fetch | Confirmed for `fetch_page_html_raw`. The crawl of the CLI has the timeout of `spider` (120 seconds) | Added to f0015 |
| 3 | `Configuration` is dead code | Confirmed. Only a doc line of `lib.rs` names it | Already in f0015 |
| 4 | `page` is half-implemented | Confirmed before PR #16 | f0020. PR #16 corrected the help text |
| 5 | The examples are placeholders | Confirmed | b0016 |
| 6 | `PageResponse::error_for_status` is never set | Confirmed | Already in b0008. Added to the acceptance criteria of f0015 |
| 7 | `webdiff::utils::log` is public | Confirmed | Added to f0015 |
| 8 | The help text of `--verbose` is wrong | Resolved in PR #14 | No new spec |
| 9 | The keyword `url_ckecker` | Confirmed in two manifests | b0017 |
| 10 | The `[badges]` table is dead | Confirmed in two manifests, and by the Cargo reference | b0017 |
| 11 | `SKILL.md` is stale | Resolved in PR #15: `.agents/skills/cargo-doc-md/`, with the key crates of webdiff | No new spec |
| 12 | Unused dependency warnings of `webdiff-bench` | Confirmed with `cargo test --workspace --no-run` | b0018 |
| 13 | The typos "seperated" and "certficates" | Confirmed | b0017 |
| 14 | The help texts of `--limit` and `--depth` | Confirmed | Part of b0005, and named in b0017 |

### Other points

- `#![warn(missing_docs)]` is off: already an acceptance criterion of f0015,
  and now also in its problem list.
- The missing tests: PR #16 added the tests of `page`. The fixes of b0008
  and b0015 add the tests of the fetch errors and of the group references.
- The local nextest 0.9.132 is older than the pinned 0.9.152. This is a
  setting of the machine, not a defect:
  `cargo nextest self update --version 0.9.152`.
