# Build Record — E2 worker and probe task id (follow-up task)

| Field | Value |
| --- | --- |
| Change | Make the contained worker and probe accept the task id the controller now sends, and add a test that keeps the three in step |
| Date | 2026-12-22 |
| Author / agent session | Claude Code, project thread "Close out Stage 00 owner decisions" |
| Branch / base | `claude/e2-task-id-1797911816` / `8d0aa67` |
| Stage Gate | Foundation-0 Stage 00, S00.12 / E2 follow-up |
| Related | [Stage-location fix](2026-12-22-e2-stage-location-fix.md) (previous task, BLOCKED at admission); [run record](2026-12-22-e2-daemon-route-run.md) |
| Status | DONE |

## 1. Plan — Task Contract

1. **Outcome:** The contained worker admits the run the controller starts, so one more hosted run can show whether Pi completes the exchange through `rikurid-e2-fixture`.
2. **Scope:** High-risk experiment harness. `spikes/e2-pi/worker.py` and `spikes/e2-pi/probe.py` (the task-id literal only), `spikes/e2-pi/test_e2.py` (one new test), this record and a Stage 00 note. Not included: the controller, endpoint, workflow, container profile, Pi archive, extension, `rikurid`, any control.
3. **Done when:** a test fails before the fix because `worker.py` and `probe.py` require a task id other than `controller.TASK`, and passes after; `test_e2.py`, `test_daemon_route.py` and `test-wire.mjs` pass; one verifier pass with no open Important finding; `Full gate (Ubuntu)` green on the PR. Then, after the owner merges, one hosted run, recorded whatever its result.
4. **Authority:** Owner, 2026-12-22 03:56 UTC, decision card "Approve a one-line name fix in the worker and probe, then run E2 again?" → **"Approve fix and one more run"**: this task, its PR, and one dispatch after the owner's merge.
5. **Limits:** One task; at most two repair cycles and two review rounds. One hosted run, ≤20 minutes, no retry.

## 2. Evidence for the defect

[Run 50966603004](https://github.com/rikuripi/Rikuri-PI/actions/runs/50966603004) (revision `8d0aa67`) passed the endpoint start, then reported `{"reason": "incomplete exact-profile admission", "schema": 1, "stage": "admission", "status": "REFUSED"}`. `worker.py` and `probe.py` require `E2_TASK_ID == "S00.12-E2-standalone"`; the controller sends `S00-12-E2-daemon-route` (changed in PR #91, since fixture identities allow only `[A-Za-z0-9_-]`). The worker refuses at its first check and prints no admission record.

## 3. Build

- Red first: `test_worker_and_probe_expect_the_controller_task_id` reads the literal each file compares with `E2_TASK_ID` and requires it to equal `controller.TASK`. Before the fix: `AssertionError: ['S00.12-E2-standalone'] != ['S00-12-E2-daemon-route'] : worker.py` (1 failure of 16).
- Fix (own commit): the literal in `worker.py` (main entry check) and `probe.py` (`run_checks`) is now `S00-12-E2-daemon-route`, the same as `controller.TASK`. Nothing else in either file changed.
- Left as is, on purpose: `test_e2.py` line 41 passes `S00.12-E2-standalone` as an arbitrary environment value to the container-command test (any value works there); `test_daemon_route.py` line 170 uses it to prove a dotted id is refused.

## 4. Verify

- **Pass:** `test_e2.py` 16 tests (new test now green), `test_daemon_route.py` 19 tests with the real fixture (root, disposable container), `test-wire.mjs` 2, `git diff --check`.
- **Not yet proven:** that the worker now admits on the hosted runner and Pi completes the exchange. That is the one approved run.

## 5. Close Out

- **Merged:** [PR #95](https://github.com/rikuripi/Rikuri-PI/pull/95), `d648d7c`, merged by the owner 2026-12-22 04:46 UTC; `Full gate (Ubuntu)` green on the head; verifier PASS (nits: Stage 00 note, added before merge; two pre-existing unclosed-file warnings in `test_daemon_route.py`).
- **The one approved run: Pass.** [Run 50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771), job `157369403747`, revision `d648d7c`, 2026-12-22 04:47:08–04:47:50 UTC, conclusion `success`. Receipt kept as [evidence](evidence/2026-12-22-e2-daemon-route/receipt.json). It shows:
  - exact-profile admission with 18 parent and 18 child checks, all true;
  - Pi executed (`pi_executed: true`), 51 RPC records; tool call `e2-normal` finished without error, `e2-cancel` ended as cancelled, `abort` acknowledged, Pi idle after abort and shut down cleanly;
  - model route `rikurid-e2-fixture` only: fixture report `COMPLETE`, 3 model responses, 1 cancellation ack, 0 refused requests, kernel not opened, 0 provider calls; four fixture receipts (tool, result, cancel, cancel_seen);
  - fixture, Pi archive and source hashes unchanged during the run; cleanup verified.
- **What this does not claim:** the receipt itself reports `e2_complete: false` and `reference_host_admitted: false`. It is a bounded driveability observation on a GitHub-hosted runner, not reference-host admission (S00.13), not the Rust adapter / no-Pi-types contract (moved to S04.02 by the owner's option A), and not Stage 00 completion.
- **Repairs used:** 0 of 2. **Leftovers:** none on the runner (ephemeral); this disposable container holds only the empty `/var/lib/rikuri-e2-pi` from local tests.
