#!/usr/bin/env bash
# Writes .github/workflows/release.yml again from the dist config in the root
# Cargo.toml (f0016), as yqr does. dist 0.33 writes "axo bot
# <admin+bot@axo.dev>" as the committer of the formula push to the tap, with
# no setting for it. That gives the commits of the tap to a third party. So
# the script then writes the identity of the GitHub Actions bot.
#
# Always write the workflow with this script, never with `dist generate`
# alone, and never by hand.
set -euo pipefail
# The root of the sources, also in a copy with no .git (the release job of
# ci.sh).
cd "$(dirname "$0")/../.."

# dist does not write a file of `allow-dirty`. So the script removes the
# line for the write, and puts it back after it. `dist plan` needs the line,
# because the workflow differs from the output of dist.
perl -0pi -e 's/^allow-dirty = \["ci"\]\n//m' Cargo.toml
dist generate
perl -0pi -e 's/^(\[workspace\.metadata\.dist\]\n)/$1allow-dirty = ["ci"]\n/m' Cargo.toml
grep -q '^allow-dirty = \["ci"\]' Cargo.toml \
    || { echo "dist-regen.sh: allow-dirty is not back in Cargo.toml" >&2; exit 1; }

perl -0pi -e '
  s/GITHUB_USER: "axo bot"/GITHUB_USER: "github-actions[bot]"/;
  s/GITHUB_EMAIL: "admin\+bot\@axo\.dev"/GITHUB_EMAIL: "41898282+github-actions[bot]\@users.noreply.github.com"/;
' .github/workflows/release.yml
# A new dist version can move the strings. Then the script fails, and the
# workflow does not keep the identity of axo.
grep -q 'GITHUB_USER: "github-actions\[bot\]"' .github/workflows/release.yml \
    || { echo "dist-regen.sh: the committer name did not change" >&2; exit 1; }
grep -q 'GITHUB_EMAIL: "41898282' .github/workflows/release.yml \
    || { echo "dist-regen.sh: the committer email did not change" >&2; exit 1; }

# The config must still satisfy dist.
dist plan >/dev/null
echo "release.yml written again, with the committer of the GitHub Actions bot."
