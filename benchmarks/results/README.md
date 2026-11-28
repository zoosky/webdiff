# Benchmark results of the releases

Each file `vX.Y.Z.json` holds the benchmark results of one release. The
Benchmark workflow (`.github/workflows/benchmark.yml`) makes the file for
each release tag, and the release steps in `AGENTS.md` commit it here.

Commit only result files of the workflow. All of them come from the same
runner image, so they compare. A result file of a local run does not
compare with them. See `bench/README.md`.
