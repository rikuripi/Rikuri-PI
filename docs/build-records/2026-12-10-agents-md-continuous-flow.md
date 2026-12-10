# Build Record — AGENTS.md: continue and merge routine work without asking

| Field | Value |
| --- | --- |
| Change | §4 and §6 of AGENTS.md: after `DONE` the agent starts the next approved item and merges routine green PRs without waiting for a reply; the owner is asked only for risky or critical decisions |
| Date | 2026-12-10 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/agents-md-continuous-flow` |
| Stage Gate | None |
| Related ADR / requirement | AGENTS.md §6 "Owner approval and agent authority" |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** AGENTS.md no longer asks the owner to approve each next step or each routine merge.
2. **Scope:** Four sentences in AGENTS.md (§4 outcomes and closing lines, §6 Continuing work, §6 Asking and reporting). Not included: any change to merge conditions, the owner-decides list, the guard, CI, or the high-risk tier.
3. **Done when:** `git diff --check` clean, `Full gate (Ubuntu)` green.
4. **Authority:** Owner, 2026-12-10, Hermes chat: "I should just be asked for when a risky or critical decision is needed. Normal merge with passed CI and already approved work you can do as routine work and just go to the next task without asking. Amend the AGENTS.md if necessary." This is a change to these rules, which §6 reserves to the owner; the instruction is the owner's.
5. **Limits:** One task.

## 2. Build

The merge conditions already allowed routine merges. The friction was §4 ("then stops", "Next ... not started") and §6 ("may start" the next item, limited to the current stage plan). Now the agent starts the next item (plan item or owner-approved ADR/answer) and reports after the merge. Unchanged: high-risk changes, new dependencies, control and rules changes, security or data exposure, the live node, stage completion and open choices still go to the owner.

## 3. Debug

None.

## 4. Verify

`git diff --check`; CI.

## 5. Revert

Revert the merge commit.
