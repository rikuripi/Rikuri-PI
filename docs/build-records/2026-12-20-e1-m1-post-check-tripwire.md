# Build Record — E1 M1: refuse writes outside the candidate check's window

| Field | Value |
|---|---|
| Change | `rikurid` refuses a consequential command that writes, appends or records anything after the candidate check, or anything at all on the replay path |
| Date | 2026-12-20 |
| Author / agent session | Claude Code (cloud project thread "Start building the Stage 00 kernel"), started by the owner |
| Branch | `claude/project-thread-ppxcnp` |
| Commits | This branch; the PR records the SHAs |
| Stage Gate | [Stage 00](../stage-gates/foundation0/00-bootstrap-kernel.md#skipped--deferred), Skipped / Deferred row "E1 M1" |
| Related ADR / requirement | [ADR 0005](../architecture/adr/0005-e1-transactional-state-evolution-for-kernel-transactions.md); [E1 record](2026-10-09-s00-11-e1-tse-spike.md#skipped--deferred--resequenced), M1 |
| Status | IN PROGRESS |

## Task Contract

1. **Outcome:** a kernel defect that writes after the pre-commit check, or during a replay, is refused before the commit instead of being promoted unchecked.
2. **Scope:** the owned debt E1 M1, which the Stage 00 record schedules for "Stage 00 hardening, before this gate closes". Files: `apps/rikurid/src/kernel.rs`, its tests, the `rikurid` Module Contract (README), this record and the Stage 00 record's M1 row. **High-risk** (canonical transactions). Not included: E2, S00.13, ADR 0004 acceptance, other owned debt, the guard, CI or quality scripts.
3. **Done when:** (a) a write, an event append or an idempotency record placed after the check is refused, nothing is committed and the daemon is not quarantined, each shown by a test; (b) the same for a write on the replay path; (c) `a_replay_reports_no_write` replays every consequential command; (d) the existing suites, including the crash matrix, still pass (no false refusals); (e) the full gate passes locally and `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** owner started this thread for Stage 00 kernel work ("open a draft PR and ask before merging"). Edit the files above, run tests and the gate in this cloud container (no live node on this host), commit, push the task branch, open a **draft** PR. No merge: high-risk, the owner merges. Independent check: one `verifier` pass (high-risk).
5. **Limits:** one task; at most two repair cycles and two review rounds. No time or cost budget configured; usage reported at close.

## 1. Plan

- Current behaviour: `Kernel::consequential` runs one SQLite transaction. The candidate check reads what the command wrote since marks taken at the start (SQLite change count, newest ledger sequence, newest idempotency rowid). A replay answered from a stored record returns before the check, and nothing guards code added after the check (M1).
- Change: take the same three marks as a `Window`. The replay branch seals the window from the start marks; the normal path seals it from marks taken right after the check, as the last step before the closure returns. A seal finding any change returns an `internal` error, so `Store::write` rolls the transaction back. No new dependency, no schema change.
- Test seam: a `#[cfg(test)]` hook in `kernel.rs`, compiled only into `rikurid`'s own unit tests, runs a planted write at the two places the debt names. Production builds contain no hook.
- Blast radius: every consequential command. Risk: a false refusal if any read in the check or the replay path changes SQLite's change count; the existing suites and the crash matrix would show it.
- I will know this works when each planted write is refused with nothing committed, and every existing suite still passes.

## 2. Build

## 3. Debug

## 4. Verify

## 5. Close Out

## Skipped / Deferred / Resequenced — visible, never silent

| Item | Disposition | Reason | Impact | Owner | Reactivation |
|---|---|---|---|---|---|

## Evidence log

```
```
