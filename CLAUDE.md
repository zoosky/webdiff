@AGENTS.md

## Work cycle with Claude Code

Do the specs in this cycle:

1. Pick the next item. That is the next feature of `f0000-feature-status.md`, or the next open bug of
   `b0000-bug-status.md`. Take the foundation group first, then go by priority. The tracker files hold no
   rows, so list the specs with the `accent query` commands in [Specs site](AGENTS.md#specs-site).
2. Implement it on a branch, with tests.
3. Build it, and run the quality gate: `.github/scripts/ci.sh --parallel`.
4. Update the spec status (rule 18 of AGENTS.md), before you open the pull request.
5. Open the pull request. Then add its number to the spec, and push.
6. Run `/code-review` on the pull request. Fix the findings, and push.
7. Wait until CI passes. Then merge the pull request, and start the next item.

Merge only when the user started the cycle with `/loop`. Without `/loop`, stop before the merge and ask the
user. In a `/loop` cycle, merge in two steps:

1. Run `gh pr checks <N> --watch --fail-fast`. Merge only when it exits with status 0 and each check shows
   `pass`. The ruleset of `main` does not require the CI checks, so no other step stops a merge with a red
   or pending CI.
2. Run `gh pr merge <N> --squash --admin --match-head-commit <SHA>`, with the SHA that the checks ran on.

The reasons for these options:

- The ruleset of `main` requires a linear history, so a merge commit (`--merge`) fails.
- The ruleset requires an approving review. The pull requests come from the account of the user, and an
  author cannot approve their own pull request. `--admin` skips this rule. The `/code-review` step of the
  cycle takes the place of the approval. The user allowed `--admin` for `/loop` cycles on 2026-11-28. Do not
  use it outside a `/loop` cycle.

Delete a merged branch only when the user says so. Otherwise, give the user the command.
