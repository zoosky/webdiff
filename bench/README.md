# webdiff-bench

The benchmarks of webdiff across releases. The package is internal
(`publish = false`).

## What it measures

| Benchmark | What it does |
|-----------|--------------|
| `site/100`, `site/1000` | hyperfine runs `webdiff site` 10 times on two generated sites of 100 and 1,000 articles, after one warm-up run. It records the wall time, the peak memory, and the CPU instructions, when the machine gives access to them |
| `inventory/key/1000` | `Normalizer::key` for 1,000 URLs |
| `inventory/map/1000` | `UrlMapper::map` for 1,000 URLs, with a prefix rule and a regex rule |
| `inventory/compare/1000`, `inventory/compare/10000` | `compare` of two inventories of 1,000 and 10,000 pages |

The generated sites come from `webdiff_fixture_server::generated`, and the
fixture server serves them on loopback. Before the timed runs, `run` checks
one run of `webdiff site` for the counts of the generated sites. So the
benchmark never times a wrong comparison.

## Commands

Run these commands from the repository root:

```bash
# Install hyperfine. The runner requires this exact version.
cargo install hyperfine --locked --version "$(cargo run -q -p webdiff-bench -- hyperfine-version)"

# Run all benchmarks. This writes target/bench-results/unreleased.json.
cargo run --release -p webdiff-bench -- run

# Compare a result file with the result file of the previous release in benchmarks/results/.
cargo run --release -p webdiff-bench -- compare target/bench-results/unreleased.json

# Compare two files, and warn from a change of 5 percent.
cargo run --release -p webdiff-bench -- compare current.json --baseline earlier.json --threshold 5

# Only the library benchmarks, with the criterion reports in target/criterion.
cargo bench -p webdiff-bench --bench inventory

# Write the generated sites into a directory, and serve the new site by hand.
cargo run -p webdiff-bench -- generate /tmp/sites --articles 1000
cargo run -p webdiff-fixture-server -- --sites-dir /tmp/sites --site new --port 9000
```

`run --help` shows the other options, for example `--articles`, `--runs` (2
or more), `--skip-cli`, and `--skip-library`. Two options choose the build
of the CLI (f0028):

- `--profile NAME`, for example `dist`, the profile of the released
  binaries. The default is `release`.
- `--target TRIPLE`, for example the static musl binary
  `x86_64-unknown-linux-musl`. The target must be installed. The library
  benchmarks run on the host, so it needs `--skip-library`.

A build that is not the default adds its profile and its target to the name
of the default result file, and the result file records them. `compare
--cli-only` compares only the CLI benchmarks, for two builds with
`--skip-library`. `compare` reads the results of
the releases from `benchmarks/results/` in the workspace, or from
`--results-dir`. It warns about a result file of an other schema version,
and about a benchmark of the baseline that the current run does not have.

## Results across releases

The Benchmark workflow (`.github/workflows/benchmark.yml`) runs `run` and
`compare` for each release tag on the runner image `ubuntu-24.04`. It
uploads the result file as an artifact, and the release steps in
`AGENTS.md` commit it to `benchmarks/results/vX.Y.Z.json`.

The baseline of the comparison comes from the same runner (f0030):

- The job checks out the previous release tag in a `git worktree`, and
  builds the bench of that release there, with its CLI and its library
  benchmarks. Then it builds the current ones, so no timing comes right
  after a cold build.
- The previous release runs before and after the current run. The job
  compares the current result with both. A real change shows in both
  tables, and a drift of the runner shows with opposite signs.
- The previous release is the highest final tag below the version of the
  run. A run on demand uses the latest release. A pre-release tag is never
  the previous release.
- The bench of an older release can pin an other hyperfine version. Then
  the job installs that version for it.
- When the previous release cannot run, the comparison uses its result
  file in `benchmarks/results/`, with a warning.
- The job uploads the same-runner results as an artifact, for the record.

A run on demand with the input `musl` also builds the glibc binary and the
static musl binary with the profile `dist` (f0028). It times them one after
the other in the same job, so on the same runner, compares them with
`--cli-only`, and uploads both result files:

```bash
gh workflow run benchmark.yml -f musl=true
```

A change of more than 10 percent gives a warning, not a failure. Two
runners of the same image can differ much more for the same code. On
2026-12-01, the unchanged module `inventory` moved by 7 to 92 percent
between the runs of v0.3.0 and v0.4.0. So only a comparison on the same
runner can show a regression of 10 or 20 percent.

A result file records the CPU model (f0030), and `compare` says when the two
runs come from different CPUs, machines, or toolchains. On a machine with
access to the CPU counters, the instruction count changes less than the
wall time, so look at it first. The GitHub runners give no access, so their
result files have no instruction count.
