#!/usr/bin/env bash
# ci.sh - the quality gate of webdiff, for CI and for the local machine.
#
# This script is the only definition of the gate commands. The CI workflow
# (.github/workflows/ci.yml) runs one job of it in each matrix entry, and a
# developer runs all jobs before a push. So CI and the local run cannot drift
# apart. Each run compares the job list below with the matrix of ci.yml and
# stops when they differ.
#
# Usage:
#   .github/scripts/ci.sh                    run all jobs, one after the other
#   .github/scripts/ci.sh --parallel         run all jobs at the same time
#   .github/scripts/ci.sh clippy test        run only the named jobs
#   .github/scripts/ci.sh --skip msrv        run all jobs except msrv
#   .github/scripts/ci.sh --list             print the job names
#
# Helpers for the workflow. Each prints one value:
#   --toolchain        the development toolchain of rust-toolchain.toml
#   --msrv             the MSRV toolchain, from rust-version in the manifests
#   --accent-version   the Accent CMS release of specs/.accent-version
#   --nextest-version  the cargo-nextest version of .config/nextest.toml
#   --dist-version     the dist version of the root Cargo.toml
#   --target-dir JOB   the cargo target directory of JOB (empty: no cargo)
#
# The script installs nothing. When a tool is missing, or its version is not
# the pinned version, the job fails and prints the install command.
#
# The script works with bash 3.2, the default bash of macOS.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT" || exit 2

WORKFLOW=".github/workflows/ci.yml"
TMP="${TMPDIR:-/tmp}"
TMP="${TMP%/}"
JOBS="fmt clippy clippy-all-features test doc msrv specs release"

usage() {
    sed -n '2,/^$/s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"
}

die() {
    echo "ci.sh: $*" >&2
    exit 2
}

is_job() {
    case " $JOBS " in *" $1 "*) return 0 ;; esac
    return 1
}

# --- Pinned versions ---------------------------------------------------------

# The development toolchain, from rust-toolchain.toml.
toolchain() {
    local value
    value=$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' rust-toolchain.toml 2>/dev/null)
    [ -n "$value" ] || { echo "ci.sh: rust-toolchain.toml has no channel" >&2; return 1; }
    echo "$value"
}

# The workspace members, from the root Cargo.toml, without comment lines.
members() {
    sed -n '/^members *= *\[/,/\]/p' Cargo.toml | grep -v '^[[:space:]]*#' | grep -o '"[^"]*"' | tr -d '"'
}

# The MSRV toolchain. Every member declares the same rust-version, or the
# function fails. "1.88" becomes "1.88.0", because rustup treats "1.88" and
# "1.88.0" as two different toolchains.
msrv() {
    local member value first="" listing="" mismatch=0
    for member in $(members); do
        value=$(sed -n 's/^rust-version *= *"\([^"]*\)".*/\1/p' "$member/Cargo.toml")
        [ -n "$value" ] || { echo "ci.sh: $member/Cargo.toml declares no rust-version" >&2; return 1; }
        listing="$listing  $member/Cargo.toml: $value"$'\n'
        if [ -z "$first" ]; then
            first=$value
        elif [ "$value" != "$first" ]; then
            mismatch=1
        fi
    done
    [ -n "$first" ] || { echo "ci.sh: no workspace member found in Cargo.toml" >&2; return 1; }
    if [ "$mismatch" -eq 1 ]; then
        echo "ci.sh: the workspace members declare different rust-version values:" >&2
        printf '%s' "$listing" >&2
        return 1
    fi
    case "$first" in
        *.*.*) echo "$first" ;;
        *) echo "$first.0" ;;
    esac
}

# The Accent CMS release, from specs/.accent-version, for example v0.29.0.
accent_version() {
    local value
    value=$(tr -d '[:space:]' < specs/.accent-version 2>/dev/null)
    [ -n "$value" ] || { echo "ci.sh: specs/.accent-version is missing or empty" >&2; return 1; }
    echo "$value"
}

# The dist version, from `cargo-dist-version` in the root Cargo.toml (f0016).
dist_version() {
    local value
    value=$(sed -n 's/^cargo-dist-version *= *"\([^"]*\)".*/\1/p' Cargo.toml 2>/dev/null)
    [ -n "$value" ] || { echo "ci.sh: Cargo.toml has no cargo-dist-version" >&2; return 1; }
    echo "$value"
}

# The cargo-nextest version, from `nextest-version` in .config/nextest.toml.
nextest_version() {
    local value
    value=$(sed -n 's/^nextest-version *= *"\([^"]*\)".*/\1/p' .config/nextest.toml 2>/dev/null)
    [ -n "$value" ] || { echo "ci.sh: .config/nextest.toml has no nextest-version" >&2; return 1; }
    echo "$value"
}

# The cargo target directory of each job. Jobs that compile with different
# settings use different directories, so they do not invalidate the cache of
# each other, and jobs of a parallel run do not wait for the same lock.
target_dir() {
    case "$1" in
        clippy | test | doc) echo "target" ;;
        clippy-all-features) echo "target-all-features" ;;
        msrv) echo "target-msrv" ;;
        *) echo "" ;;
    esac
}

# --- Checks of the tools -------------------------------------------------------

toolchain_installed() {
    rustup toolchain list | grep -q "^$1-"
}

# The development toolchain is installed and active.
require_toolchain() {
    local want have
    want=$(toolchain) || return 1
    if ! toolchain_installed "$want"; then
        echo "The toolchain $want of rust-toolchain.toml is not installed. Install it:"
        echo "  rustup toolchain install $want --profile minimal --component rustfmt,clippy"
        return 1
    fi
    have=$(rustc --version | awk '{print $2}')
    if [ "$have" != "$want" ]; then
        echo "rustc is $have, but rust-toolchain.toml pins $want."
        echo "Unset RUSTUP_TOOLCHAIN, or remove the rustup override of this directory."
        return 1
    fi
    echo "Toolchain: $(rustc --version)"
}

print_accent_install() {
    echo "  cargo install accent --locked     # accentup, the Accent CMS installer"
    echo "  accentup install --version $1 --force"
}

# --- The jobs --------------------------------------------------------------------

job_fmt() {
    require_toolchain || return 1
    cargo fmt --all --check
}

job_clippy() {
    require_toolchain || return 1
    cargo clippy --workspace --all-targets -- -D warnings || return 1
    # The workspace build unifies the features of the library. So the
    # library alone shows that it builds with its default features (`crawl`,
    # `seo`, `content`, `html`, and `plan`), and with none:
    # `default-features = false` keeps only the inventory comparison.
    cargo clippy -p webdiff --all-targets -- -D warnings || return 1
    cargo clippy -p webdiff --all-targets --no-default-features -- -D warnings || return 1
    # Each feature alone: `webdiff::site` needs `crawl` and `seo`, the crawl
    # reads the SEO metadata only with `seo`, `seo` and `content` share the
    # text helpers of the HTML parser, and `html` turns on the other three.
    # `crawl,seo` is the smallest build of `webdiff::site` and
    # `webdiff::page`, with no `content`.
    local feature
    for feature in crawl seo crawl,seo content html plan visual; do
        cargo clippy -p webdiff --all-targets --no-default-features --features "$feature" \
            -- -D warnings || return 1
    done
    # The cargo lint `unused_dependencies` runs only for the default targets,
    # not with `--all-targets`. The library denies it (b0022), so this check
    # fails when a feature turns on an optional dependency that its code does
    # not use.
    for feature in "" crawl seo content html plan visual; do
        cargo check -p webdiff --no-default-features ${feature:+--features "$feature"} || return 1
    done
    # No crate may use OpenSSL (f0025): the static musl build and `cargo
    # install` need no OpenSSL. `cargo tree -i` fails when no crate matches.
    for package in openssl-sys native-tls; do
        if cargo tree --workspace --all-features -e normal --target all -i "$package" >/dev/null 2>&1; then
            echo "error: a dependency uses $package again (f0025):"
            cargo tree --workspace --all-features -e normal --target all -i "$package"
            return 1
        fi
    done
}

job_clippy_all_features() {
    require_toolchain || return 1
    cargo clippy --workspace --all-targets --all-features -- -D warnings
}

# The tests run with cargo-nextest. nextest does not run doctests, so the job
# runs them with cargo test after the nextest run.
job_test() {
    local want have
    require_toolchain || return 1
    want=$(nextest_version) || return 1
    # The first line is "cargo-nextest 0.9.152 (<commit> <date>)".
    have=$(cargo nextest --version 2> /dev/null | head -n 1 | awk '{print $2}')
    if [ -z "$have" ]; then
        echo "cargo-nextest is not installed. Install the pinned version $want:"
        echo "  cargo install cargo-nextest --locked --version $want"
        return 1
    fi
    if [ "$have" != "$want" ]; then
        echo "cargo-nextest is $have, but .config/nextest.toml pins $want. Install the pinned version:"
        echo "  cargo nextest self update --version $want"
        echo "  (or: cargo install cargo-nextest --locked --version $want)"
        return 1
    fi
    echo "cargo-nextest: $have"
    # The CLI turns on the feature `visual` of the library (f0012), so the
    # workspace build has it, and these runs include the visual tests. They
    # need Chrome: they skip with no Chrome, but fail in CI, where the
    # runner has Chrome.
    cargo nextest run --workspace || return 1
    cargo test --workspace --doc || return 1
    # The library alone, with its default features and no `visual`, as a
    # user of the crate builds it. The workspace build above has `visual`,
    # so it misses a defect of a build without it.
    cargo nextest run -p webdiff || return 1
    cargo test -p webdiff --doc
}

job_doc() {
    require_toolchain || return 1
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps || return 1
    # A doc link to an item of a feature breaks the docs with no features.
    # `crawl,seo` is the smallest build of `webdiff::site` and `webdiff::page`.
    local features
    for features in "" crawl seo crawl,seo content html plan visual; do
        RUSTDOCFLAGS="-D warnings" cargo doc -p webdiff --no-deps --no-default-features \
            --features "$features" --target-dir target-doc-no-default || return 1
    done
}

job_msrv() {
    local version
    version=$(msrv) || return 1
    if ! toolchain_installed "$version"; then
        echo "The MSRV toolchain $version is not installed. Install it:"
        echo "  rustup toolchain install $version --profile minimal"
        return 1
    fi
    echo "MSRV toolchain: $(rustc +"$version" --version)"
    cargo +"$version" check --workspace --all-targets
}

job_specs() {
    local want have out rc
    want=$(accent_version) || return 1
    if ! command -v accent > /dev/null 2>&1; then
        echo "accent is not installed. Install the pinned release $want:"
        print_accent_install "$want"
        return 1
    fi
    have=$(accent --version | awk '{print $2}')
    if [ "${have#v}" != "${want#v}" ]; then
        echo "accent is $have, but specs/.accent-version pins $want. Install the pinned release:"
        print_accent_install "$want"
        return 1
    fi
    echo "Accent CMS: $(accent --version)"
    accent validate --config specs/config.yaml || return 1
    out=$(mktemp -d "$TMP/webdiff-specs.XXXXXX") || return 1
    accent build --config specs/config.yaml --output "$out" --clean
    rc=$?
    rm -rf "$out"
    return "$rc"
}

# The release workflow of dist (f0016): the plan of its config, and a
# workflow that matches the config. The job writes the workflow again with
# .github/scripts/dist-regen.sh in a copy of the sources, so the other jobs
# never see a change of Cargo.toml, and compares it with the workflow.
job_release() {
    local want have out rc
    want=$(dist_version) || return 1
    if ! command -v dist > /dev/null 2>&1; then
        echo "dist is not installed. Install the pinned version $want:"
        echo "  curl --proto '=https' --tlsv1.2 -LsSf https://github.com/axodotdev/cargo-dist/releases/download/v$want/cargo-dist-installer.sh | sh"
        return 1
    fi
    have=$(dist --version | awk '{print $2}')
    if [ "$have" != "$want" ]; then
        echo "dist is $have, but Cargo.toml pins $want. Install the pinned version:"
        echo "  curl --proto '=https' --tlsv1.2 -LsSf https://github.com/axodotdev/cargo-dist/releases/download/v$want/cargo-dist-installer.sh | sh"
        return 1
    fi
    echo "dist: $have"
    dist plan > /dev/null || return 1
    out=$(mktemp -d "$TMP/webdiff-release.XXXXXX") || return 1
    # The sources with no build output and no history.
    tar --exclude './target*' --exclude './.git' --exclude './crawl-output' -cf - . | tar -xf - -C "$out"
    rc=$?
    if [ "$rc" -eq 0 ]; then
        (cd "$out" && .github/scripts/dist-regen.sh > /dev/null)
        rc=$?
    fi
    if [ "$rc" -eq 0 ] && ! diff -u .github/workflows/release.yml "$out/.github/workflows/release.yml"; then
        echo "release.yml differs from its config. Write it again with .github/scripts/dist-regen.sh."
        rc=1
    fi
    rm -rf "$out"
    return "$rc"
}

# Run one job in a subshell, with the target directory of the job.
run_job() {
    local job=$1 dir
    dir=$(target_dir "$job")
    (
        if [ -n "$dir" ]; then
            export CARGO_TARGET_DIR="$ROOT/$dir"
        fi
        "job_$(echo "$job" | tr '-' '_')"
    )
}

# --- The drift check -------------------------------------------------------------

# The job list of this script and the matrix of the workflow are the same set.
check_workflow() {
    local matrix job only_script="" only_workflow=""
    [ -f "$WORKFLOW" ] || { echo "ci.sh: $WORKFLOW is missing" >&2; return 1; }
    matrix=$(sed -n 's/^[[:space:]]*job:[[:space:]]*\[\(.*\)\][[:space:]]*$/\1/p' "$WORKFLOW" | tr ',' ' ')
    if [ -z "$(echo "$matrix" | tr -d ' ')" ]; then
        echo "ci.sh: no 'job: [...]' matrix line found in $WORKFLOW" >&2
        return 1
    fi
    for job in $JOBS; do
        case " $matrix " in *" $job "*) ;; *) only_script="$only_script $job" ;; esac
    done
    for job in $matrix; do
        is_job "$job" || only_workflow="$only_workflow $job"
    done
    if [ -n "$only_script$only_workflow" ]; then
        echo "ci.sh: the jobs of ci.sh and the matrix of $WORKFLOW differ." >&2
        [ -z "$only_script" ] || echo "  only in ci.sh:$only_script" >&2
        [ -z "$only_workflow" ] || echo "  only in $WORKFLOW:$only_workflow" >&2
        return 1
    fi
}

# --- The summary -----------------------------------------------------------------

RESULTS=""
FAILED=0
SKIPPED=0

record() {
    RESULTS="$RESULTS$1 $2 $3"$'\n'
    [ "$2" = "fail" ] && FAILED=$((FAILED + 1))
    [ "$2" = "skipped" ] && SKIPPED=$((SKIPPED + 1))
    return 0
}

summary() {
    local job result secs time
    echo
    echo "Summary:"
    printf '  %-21s %-8s %s\n' "JOB" "RESULT" "TIME"
    while read -r job result secs; do
        [ -n "$job" ] || continue
        if [ "$result" = "skipped" ]; then time="-"; else time="${secs}s"; fi
        printf '  %-21s %-8s %s\n' "$job" "$result" "$time"
    done <<< "$RESULTS"
    if [ "$SKIPPED" -gt 0 ]; then
        echo "  $SKIPPED job(s) skipped. This run is not a full pass of the gate."
    fi
    if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
        {
            echo "| Job | Result | Time |"
            echo "|-----|--------|------|"
            while read -r job result secs; do
                [ -n "$job" ] && echo "| \`$job\` | $result | ${secs}s |"
            done <<< "$RESULTS"
        } >> "$GITHUB_STEP_SUMMARY"
    fi
}

# --- Main ------------------------------------------------------------------------

parallel=0
skips=""
selected=""
while [ $# -gt 0 ]; do
    case "$1" in
        --list) printf '%s\n' $JOBS; exit 0 ;;
        --toolchain) toolchain; exit ;;
        --msrv) msrv; exit ;;
        --accent-version) accent_version; exit ;;
        --nextest-version) nextest_version; exit ;;
        --dist-version) dist_version; exit ;;
        --target-dir)
            [ $# -ge 2 ] || die "--target-dir needs a job name"
            is_job "$2" || die "unknown job: $2 (see --list)"
            target_dir "$2"
            exit 0
            ;;
        --parallel) parallel=1 ;;
        --skip)
            [ $# -ge 2 ] || die "--skip needs a job name"
            is_job "$2" || die "unknown job: $2 (see --list)"
            skips="$skips $2"
            shift
            ;;
        -h | --help) usage; exit 0 ;;
        -*) die "unknown option: $1 (see --help)" ;;
        *)
            is_job "$1" || die "unknown job: $1 (see --list)"
            selected="$selected $1"
            ;;
    esac
    shift
done
[ -n "$selected" ] || selected=" $JOBS"

check_workflow || exit 1

# The script installs nothing: stop rustup from installing a missing toolchain.
export RUSTUP_AUTO_INSTALL=0

is_skipped() {
    case " $skips " in *" $1 "*) return 0 ;; esac
    return 1
}

if [ "$parallel" -eq 0 ]; then
    for job in $selected; do
        if is_skipped "$job"; then
            record "$job" skipped 0
            continue
        fi
        echo
        echo "==> $job"
        start=$(date +%s)
        run_job "$job"
        rc=$?
        end=$(date +%s)
        if [ "$rc" -eq 0 ]; then result=pass; else result=fail; fi
        record "$job" "$result" $((end - start))
    done
else
    logs=$(mktemp -d "$TMP/webdiff-ci.XXXXXX") || die "cannot create a log directory"
    pids=""
    trap 'kill $pids 2> /dev/null; exit 130' INT TERM
    for job in $selected; do
        is_skipped "$job" && continue
        (
            start=$(date +%s)
            run_job "$job" > "$logs/$job.log" 2>&1
            rc=$?
            end=$(date +%s)
            echo "$rc $((end - start))" > "$logs/$job.status"
        ) &
        pids="$pids $!"
    done
    echo "Running in parallel:$selected"
    [ -z "$skips" ] || echo "Skipped:$skips"
    echo "Logs: $logs"
    wait
    trap - INT TERM
    for job in $selected; do
        if is_skipped "$job"; then
            record "$job" skipped 0
            continue
        fi
        rc=1
        secs=0
        [ -f "$logs/$job.status" ] && read -r rc secs < "$logs/$job.status"
        if [ "$rc" -eq 0 ]; then result=pass; else result=fail; fi
        record "$job" "$result" "$secs"
        if [ "$result" = "fail" ]; then
            echo
            echo "==> $job failed. Log: $logs/$job.log"
            cat "$logs/$job.log"
        fi
    done
    [ "$FAILED" -gt 0 ] || rm -rf "$logs"
fi

summary
[ "$FAILED" -eq 0 ]
