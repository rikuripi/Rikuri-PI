# Build Record — E2 endpoint staging location (follow-up task)

| Field | Value |
| --- | --- |
| Change | Stage `rikurid-e2-fixture` where programs may run, refuse a `noexec` location up front, and make the route tests use the controller's real staging location |
| Date | 2026-12-22 |
| Author / agent session | Claude Code, project thread "Close out Stage 00 owner decisions" |
| Branch / base | `claude/e2-stage-exec-1797911010` / `8a6e2e7` |
| Stage Gate | Foundation-0 Stage 00, S00.12 / E2 follow-up |
| Related | [Run record](2026-12-22-e2-daemon-route-run.md) (previous task, BLOCKED with both repairs used); [preparation record](2026-12-20-e2-daemon-route-preparation.md) |
| Status | BLOCKED (fix merged and proven on the runner; the run then stopped at a separate, out-of-scope defect) |

## 1. Plan — Task Contract

1. **Outcome:** The E2 probe's model endpoint can actually start on GitHub's runner, so one more run can show whether Pi completes the exchange through `rikurid-e2-fixture`.
2. **Scope:** High-risk experiment harness. `spikes/e2-pi/daemon_endpoint.py`, `spikes/e2-pi/test_daemon_route.py`, this record, the run record and a Stage 00 note. Not included: the workflow, controller logic beyond what the endpoint needs, container profile, Pi archive, worker, probe, extension, `rikurid`, any control.
3. **Done when:** staging under a `noexec` mount is refused before anything is staged, with a reason that names the cause (real red/green with a real `noexec` tmpfs); the real-fixture route tests stage at the same default location the controller uses, and assert it allows programs; all route, unit and wire tests pass; one verifier pass with no open Important finding; `Full gate (Ubuntu)` green on the PR. Then, after the owner merges, one hosted run, recorded whatever its result.
4. **Authority:** Owner, 2026-12-22 03:43 UTC, decision card "Approve a small new task to fix where the endpoint starts from, then run E2 again?" → **"Approve fix and one more run"**: this task, its PR, and one dispatch after the owner's merge. Local: first-party code, `mount -t tmpfs -o noexec` and `setpriv` as root in this disposable container.
5. **Limits:** One task; at most two repair cycles and two review rounds. One hosted run, ≤20 minutes, no retry.

## 2. Evidence for the defect

[Run 50964638864](https://github.com/rikuripi/Rikuri-PI/actions/runs/50964638864) (job `157335174138`, revision `8a6e2e7`), with the diagnostics from PR #92, reported:

```
{"fixture_stderr": "setpriv: failed to execute /run/e2pi-5d9ad70933b344ad8201cff3d4866972/rikurid-e2-fixture: Permission denied\n", "reason": "fixture endpoint start refused; no fallback", "schema": 1, "stage": "endpoint_start", "status": "REFUSED"}
```

`setpriv` could not execute the staged copy under `/run`. Ubuntu mounts `/run` `noexec`; that is the likely reason, inferred and not read from the runner's mount table. The route tests passed on the same runner because they staged under a temporary directory, not under `/run`: the tests did not exercise the controller's real location. Pi never started in either hosted run.

## 3. Build

- Red first (`test(e2): red tests…` commit): the real-fixture route tests now stage at the endpoint's own default location (`STAGE_PARENT`) instead of a test directory, and assert that location allows programs and is not `/run`; a new test mounts a real `noexec` tmpfs and requires a refusal that names `noexec` with nothing staged. Before the fix: 7 errors (`STAGE_PARENT` missing) and the `noexec` test failing with only "fixture endpoint start refused; no fallback".
- Fix in `daemon_endpoint.py`: `STAGE_PARENT = /var/lib/rikuri-e2-pi` (root filesystem), created root-owned `0755` if missing; before staging, refuse a parent that is a symlink, not a directory, group/world-writable, or mounted `noexec`, with a reason that names it. The parent directory is left in place (empty); each run's `e2pi-<uuid>` stage below it is removed as before.
- Test change with reason: `DaemonRouteTests` no longer stage under a temporary directory, so the hosted route tests now exercise the exact location the controller uses. Their leftover check compares the `e2pi-*` entries before and after.

## 4. Verify

- **Pass:** `test_daemon_route.py` 19 tests with the real fixture (root, disposable container), `test_e2.py` 15, `test-wire.mjs` 2, `git diff --check`. No mounts, processes, stages or temp directories left.
- Hand mutants, each killed and restored: default location back to `/run` (1 failure); `noexec` check removed (1 failure).
- **Not yet proven locally:** that `/var/lib` on the hosted runner allows programs. The workflow's route-test step checks it on the runner before the probe step runs.

## 5. Close Out

- **Merged:** [PR #93](https://github.com/rikuripi/Rikuri-PI/pull/93), `8d0aa67`, `Full gate (Ubuntu)` green, verifier PASS (nits only: parent owner not checked, symlink and relative-path refusals untested, `/var/lib/rikuri-e2-pi` left in place by design).
- **The one approved run:** [run 50966603004](https://github.com/rikuripi/Rikuri-PI/actions/runs/50966603004), job `157341667154`, revision `8d0aa673`, 2026-12-22 03:50:17–03:51:07 UTC. Steps 1–6 passed, including the route tests on the runner at the real staging location. The probe step failed:

  ```
  {"reason": "incomplete exact-profile admission", "schema": 1, "stage": "admission", "status": "REFUSED"}
  ```

- **What this proves:** the endpoint now starts on the hosted runner (the run got past `endpoint_start`, which run 2 did not). This task's fix works.
- **Cause of the new stop (read from the code, not from runner output):** `worker.py` (line 83) and `probe.py` (line 57) still require `E2_TASK_ID == "S00.12-E2-standalone"`, the old standalone task id. The controller now sends `S00-12-E2-daemon-route` (PR #91 changed it because fixture identities allow only `[A-Za-z0-9_-]`). The worker therefore refuses at its first check and never prints the admission record, so the controller reports "incomplete exact-profile admission". No test compared the worker's and probe's task id with the controller's. Pi never started.
- **Out of scope here:** this task's contract excluded the worker and probe, and its one run is used. Repair cycles used: 0 of 2. Fixing it needs the owner's approval of a new small task and a further run.
- **Leftover:** none on the runner (ephemeral). Locally, the empty `/var/lib/rikuri-e2-pi` from tests in this disposable container, removed with the container.
