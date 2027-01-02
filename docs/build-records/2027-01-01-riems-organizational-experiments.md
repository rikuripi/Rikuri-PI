# Build record — RIEMS organizational research

2027-01-01 · Codex · `docs/riems-organizational-experiments` · Routine documentation · ADR 0007

## Plan

1. **Outcome.** Preserve the owner's management goal and a falsifiable experiment plan for product Stage 6.
2. **Scope.** Add one research note and link it from the Orchard integration plan. No runtime, authority, data, interface, release gate or current stage change.
3. **Done when.** Verify the Markdown links, whitespace and three-file scope. Record the PR checks separately.
4. **Authority.** Owner approved documentation now via GitHub branch and PR. Routine prose only, no independent code review required.
5. **Limits.** One task, at most two repairs and two review rounds. No experiments, deployment or merge.

## Baseline and review

ADR 0007 assigns team selection to product Stage 6. The integration plan preserves one-worker Orchard operation. The new note should distinguish existing baseline evidence from proposed tests and keep independent acceptance separate from organizational evaluation.

Content commits cf7ef49, 7e0110b and f365a43. GitHub branch readback matched the planned text and all four relative links resolved. No new anchors. Checked the three Markdown changes with `git diff --no-index --check` on temporary copies. No local full gate for documentation only. See the PR for CI status and final revision. No experimental results claimed. Revert the documentation change as a unit to withdraw the proposal.

## Follow-up to PR 151 — technology choices

Extend the Stage 6 research note with a comparison of keeping, tuning or replacing a component. Check for displaced costs, independent recovery and concrete reasons to revisit a deferred option. Same documentation scope and verification plan. No technology adoption, monitoring service or migration is implemented.
