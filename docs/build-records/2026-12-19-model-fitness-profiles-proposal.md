# Build Record — model fitness profiles proposal

| Field | Value |
| --- | --- |
| Change | Add `doc/research/model-fitness-profiles/README.md` (proposal), a parking-lot row, and this record |
| Date | 2026-12-19 |
| Author / agent session | Claude Code (Opus 5.5), owner's desktop session on the Mac |
| Branch | `docs/model-fitness-profiles` (worktree `/Users/hchome/Rikuri-PI/.claude/worktrees/model-fitness-profiles`) |
| Commits | the single commit on this branch adding this record |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | Architecture §11.2; PRD HAR-002 and the learned-state adaptation clause |
| Status | COMPLETE when the PR merges; committed locally, not pushed |

## 1. Plan — Task Contract

1. **Outcome:** The owner's idea — Rikuri measures each new local model before use, then steers, routes or refuses it from evidence — is written down with the October 2026 Qwen results that motivate it, so it is not lost.
2. **Scope:** Documentation only, **routine** tier. One new research note, one parking-lot row, this record. No PRD, Architecture, ADR, Stage Plan, gate, code, test or dependency change. The untracked October research files in the main checkout are summarised, not moved, committed or deleted.
3. **Done when:** the note states the idea, the evidence, the limits and a proposed shape, and says plainly that it authorizes no work; local links and anchors resolve; `git diff --check` is clean; `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-19, this chat: asked whether per-model evaluation could steer models, then "Yes, we don't want to lose this. It's a well planned proposal." That authorizes writing the proposal and committing it on this branch. Push and PR are asked of the owner separately. No network beyond Git, no model runs, no verifier pass (routine tier).
5. **Limits:** one task; at most two repair cycles and two review rounds.

## 2. Build

- [x] Research note written: `doc/research/model-fitness-profiles/README.md`. October figures taken from the untracked Build Records' own Outcome lines and the source-isolated REPORT.md; none re-run.
- [x] Parking-lot row added (2026-12-19). The documentation index lists no research notes individually, so it is unchanged; the parking lot links the note.

## 3. Debug

N/A — not a defect.

## 4. Verify

- [x] Local link and anchor check: **Pass**, 0 problems across the three changed files (local script, GitHub-style heading slugs).
- [x] `git diff --check`: **Pass**, clean.
- [ ] `Full gate (Ubuntu)` on the PR (CI): **Not yet proven** — no PR opened yet.

## 5. Close Out

- [x] Scrap sweep: no temporary files in the repository; scratch work stayed outside it.
- [x] Status and commits filled in. The untracked October files in the main checkout were read only, not changed.
