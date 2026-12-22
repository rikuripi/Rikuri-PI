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
| Status | COMPLETE — verified; merged in PR #87 (`6d2ff09`), 2026-12-20 |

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

- `apps/rikurid/src/kernel.rs`: `Window` (three marks) and `seal`. The replay branch seals from the start marks; the normal path closes the window right after the candidate check and seals it as the last step before the closure returns. A moved mark returns `internal` ("write outside the candidate check refused before promotion"), so `Store::write` rolls back. Production cost: one extra `total_changes`, one ledger tail and one `max(rowid)` per command.
- Test seam: `kernel::plant`, `#[cfg(test)]` only, called at the two places M1 names.
- Tests: `kernel::window_tests` (three plants × two places, plus a no-plant lifecycle), and `a_replay_reports_no_write` now replays all five consequential commands.
- Docs: the `rikurid` Module Contract paragraph on the check's window; the Stage 00 record's M1 row.

## 3. Debug

- Reproduced first: red commit `a659631` (tests and seam only). All six planted writes were committed (evidence log). Fix in its own commit `a523730`.
- Repair cycle 1 of 2: the full gate's clippy step refused `[(&str, fn(&Tx<'_>)); 3]` (`type_complexity`). Fix `9b1ed1f` names the type (`type Plant`); test code changed only by that rename, no behaviour change.

## 4. Verify

- Targeted: `cargo test -p rikurid --lib window_tests` 3 passed; `--test crash_point_placement` 2 passed.
- Workspace `cargo test --workspace --locked`: all suites pass, 0 failed. Crash matrix (`--features crash-injection`): 7 passed.
- Full gate at `9b1ed1f`, in this cloud container (no live node on this host): **Fail at `dependencies`**, which is not this change: `cargo deny` reports `serde`, `serde_core` and `serde_derive` 1.0.229 in `Cargo.lock` as **yanked** upstream (the same lock is on `main`). Every step before it passed (tools, gate-selftests, guard, format, build, clippy, test, smoke, crash-matrix). The five steps after it were run one by one at the same revision and passed (secrets, ratchet, contracts, crate-policy, scrap). `Full gate (Ubuntu)` on the PR is expected to fail the same way until the lock is updated in its own task.
- Independent verifier round 1 (at `26b8dab`): **no Critical or Important finding**. Done-when (a)–(d) Pass; red commit rebuilt and seen failing; no test weakened; seam absent from a release binary. Hand mutants: deleting either seal, a seal that always passes, or ignoring the change count are each killed; ignoring the event or record mark survives (those marks are redundant with the change count). `cargo mutants` not installed, so not run (Not yet proven). Verdict NOT YET PROVEN only for Done-when (e), the yanked serde lock.
- Minor findings: (1) `Window`'s comment claimed "any write" moves a mark, but DDL, `PRAGMA` and REPLACE-removed rows do not move the change count: comment corrected. (2) event and record marks redundant: documented as belt and braces. (3) a future savepoint rolled back after the check would be refused: documented. (4) README said "closed" before the merge: corrected. Documentation only; no code or test change, so no gate rerun is owed for them beyond PR CI.
- Done-when (e): `main` (with PR #88) merged into this branch at `8acd285`; local `cargo deny check advisories` ok; `Full gate (Ubuntu)` **success** on that head, [run 50684811705](https://github.com/rikuripi/Rikuri-PI/actions/runs/50684811705/job/156398352067). The macOS job is skipped on PRs (self-hosted runner, runs on `main`). Its earlier success at `26b8dab` was a stale-cache false green on the dependency step (see the serde record), not evidence for (e).
- Yanked serde: fixed in its own routine task, [PR #88](https://github.com/rikuripi/Rikuri-PI/pull/88) ([record](2026-12-20-serde-yanked.md)); this branch picks it up from `main` after it merges.

## 5. Close Out

- Outcome: E1 M1 closed in code; Stage 00 record row updated, done when this PR merges.
- Task artifacts: the serde task's scratch worktree removed after its PR merged; gitleaks and cargo-deny installed in this ephemeral container's home only (the README's pinned, checksum-verified binaries); verifier scratch copies removed by the verifier. No other task's files touched.
- Usage: one cloud session, about one hour; one verifier round; one repair cycle.
- Next: remaining Stage 00 items need the owner (ADR 0004 acceptance, E2/S00.12 runs, S00.13 on the reference host).

## Skipped / Deferred / Resequenced — visible, never silent

| Item | Disposition | Reason | Impact | Owner | Reactivation |
|---|---|---|---|---|---|
| Yanked `serde` 1.0.229 family in `Cargo.lock` | Not in scope; reported to the owner | Found by the gate's `dependencies` step; affects `main` too. A lock update is its own task (precedent: PR #50, PR #64) | `Full gate (Ubuntu)` fails at `dependencies` on any branch until fixed; this PR cannot merge before it | Henry Chen | Separate task: `cargo update -p serde` to 1.0.230 and its family |

## Evidence log

```
# red, a659631: cargo test -p rikurid --lib window_tests
test kernel::window_tests::no_plant_no_refusal ... ok
test kernel::window_tests::a_write_while_answering_a_replay_is_refused ... FAILED
test kernel::window_tests::a_write_after_the_check_is_refused ... FAILED
  replay:      object write / event append / idempotency record: not refused (ok: true, replayed: true)
  after check: object write / event append / idempotency record: not refused (ok: true, replayed: false)
# green, a523730: 3 passed; crash_point_placement 2 passed; workspace 0 failed; crash_matrix 7 passed
# full gate, 9b1ed1f:
GATE tools/gate-selftests/guard/format/build/clippy/test/smoke/crash-matrix: PASS
GATE dependencies: FAIL  error[yanked] serde 1.0.229, serde_core 1.0.229, serde_derive 1.0.229 (Cargo.lock, unchanged from main)
secret-scan: no leaks found; RATCHET 0/0; CONTRACT checked 7; POLICY checked 7; SCRAP clean
```
