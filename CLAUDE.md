@AGENTS.md

## Work cycle with Claude Code

Work through the specs in this cycle:

1. Pick the next item: the next feature of `f0000-feature-status.md` (the foundation group first, then by
   priority), or the next open bug of `b0000-bug-status.md`.
2. Implement it on a branch, with tests.
3. Build it and run the quality gate: `.github/scripts/ci.sh --parallel`.
4. Open a pull request, and run `/code-review` on it. Fix the findings, and push.
5. Update the spec status (rule 18 of AGENTS.md), and wait until CI passes.
6. Merge the pull request, and start the next item.

Merge only when the user started the cycle with `/loop`. Without `/loop`, stop before the merge and ask the
user. Delete a merged branch only when the user says so. Otherwise, give the user the command.
