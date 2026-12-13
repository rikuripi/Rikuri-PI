# Build Record — Task artifact lifecycle

| Field | Value |
|---|---|
| Change | Add safe task-owned artifact cleanup rule |
| Date | 2026-12-13 |
| Author / agent session | Hermes, owner request in chat |
| Branch | `docs/lifecycle-scrap-sweep` |
| Commits | This branch; Git PR records the SHA |
| Stage Gate | N/A, agent rules only |
| Related ADR / requirement | AGENTS.md §2 ownership and §5 evidence |
| Status | IN PROGRESS |

## Task Contract
1. **Outcome:** Agents clean up their own temporary tests, scripts, build outputs, worktrees and superseded code without deleting unrelated work.
2. **Scope:** High-risk change to `AGENTS.md` and this record only; no current worktree/artifact deletion, code, CI, guard or product change.
3. **Done when:** The rule preserves task ownership, regression tests and evidence; local docs checks, PR CI and independent review are reported before owner merge.
4. **Authority:** Owner's 2026-12-13 chat request authorizes the rule change, task branch, commits and PR, not historical cleanup or owner merge.
5. **Limits:** One task; at most two repair cycles and two review rounds; no configured resource budget.

## 1. Plan
- Current behavior: §2 protects other sessions' work; closeout says Scrap Sweep but lacks a concrete worktree and temporary-file lifecycle.
- Add a narrow lifecycle rule to AGENTS.md: task-owned scratch removal; scoped replacement of old code; safe worktree disposal after status/process/evidence check; no age-based sweep.
- Blast radius: agent operating policy, no runtime or product behavior. Risk: broad deletion; ownership boundary and preservation of durable tests/evidence are required.
- Verification: exact diff, Markdown links/anchors and `git diff --check`; CI and independent verifier for high-risk control change.
- Architecture/security/contract/data/backup/cost/replay impact: N/A except task artifact retention; no product or canonical state touched.

## 2. Build
- Documentation-only; no product code, tests, or controls other than agent wording changed.

## 3. Debug
- N/A: not a defect fix.

## 4. Verify
- `git diff --check` passed; the policy adds no links or anchors and preserves all pre-existing headings. CI and independent review remain pending; runtime tests N/A.

## 5. Close Out
- No historical worktree or file deletion in this task. Owner merges high-risk agent-rule PR after evidence.

## Skipped / Deferred / Resequenced — visible, never silent
- Code tests, runtime, recovery, replay, benchmarks, stage gate: N/A for text-only agent rule change; CI still required.
- Historical disk cleanup: outside this task; owner decides separately.

## Evidence log
- Local checks and PR/CI/review receipts to be recorded here.
