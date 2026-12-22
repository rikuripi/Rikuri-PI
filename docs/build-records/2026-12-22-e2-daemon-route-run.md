# Build Record — E2 daemon-route hosted run (BLOCKED) and diagnostics repair

| Field | Value |
| --- | --- |
| Change | Record the one authorized hosted run of the Pi → `rikurid-e2-fixture` route, and make the next failure name its stage and reason |
| Date | 2026-12-22 |
| Author / agent session | Claude Code, project thread "Close out Stage 00 owner decisions" |
| Branch / base | `claude/e2-route-diagnostics-1797909554` / `241efd1` |
| Stage Gate | Foundation-0 Stage 00, S00.12 / E2 follow-up |
| Related | [Preparation record](2026-12-20-e2-daemon-route-preparation.md) (its Task Contract governs; this is its repair cycle 2 of 2); [ADR 0016](../architecture/adr/0016-e2-pi-inside-envelope.md) |
| Status | BLOCKED (run); diagnostics prepared, awaiting owner merge and a separate decision on a second run |

## 1. Plan — Task Contract

Same task and contract as the [preparation record](2026-12-20-e2-daemon-route-preparation.md#1-plan--task-contract). Execution authority: owner, 2026-12-21 19:16 PT (2026-12-22 03:16 UTC), project thread: **"E2 go"**, after merging PR #91. That authorizes one dispatch. The run consumed it; no retry was made.

The repair below is the task's second and last repair cycle. Its scope: `spikes/e2-pi/controller.py`, `spikes/e2-pi/daemon_endpoint.py`, their tests, this record and the Stage 00 note. Unchanged: the workflow, container profile, Pi archive, worker, probe, extension, `rikurid` and every control.

## 2. Run

- Dispatched by the agent on the owner's instruction: `POST …/actions/workflows/e2-pi.yml/dispatches`, `ref=main`, `authorization=execute-reviewed-daemon-route`, at 2026-12-22T03:16:56Z.
- [Run 50961643588](https://github.com/rikuripi/Rikuri-PI/actions/runs/50961643588), attempt 1, job `157325266224`, revision `241efd13482c67224bc205d47792bacf410152ce`, 03:17:01–03:18:29Z.
- **Pass** on the runner: checkout, pinned toolchain, `--locked` fixture build, 15 unit tests, and all 13 route tests against the real fixture on the hosted machine. The runner user is not root, so those tests reached UID 65532 through `sudo -n` and `setpriv`; the log shows the test names passing, not the commands.
- **Fail:** the controller step, after 52.7 s, printed only `{"schema": 1, "status": "REFUSED", "reason": "experiment failed; no fallback"}` and exited 1.

### What the failure shows, and what it does not

- The generic reason comes from `main()`'s catch-all for `OSError`, `ValueError`, `KeyError`, `TypeError`, `IndexError`, `RuntimeError` and `SubprocessError`. `DaemonEndpoint`'s `Refused` subclasses `RuntimeError`, so it lands there too. **The cause is unknown.**
- The 52.7 s is close to the endpoint's 45 s lifetime plus 5 s grace, plus a few seconds of download and pull. That fits a failure somewhere after the endpoint started (container create, inspection, admission or the Pi exchange), followed by `cleanup_resources` → `DaemonEndpoint.close()` waiting out the fixture's window and raising its own refusal over the first one. This is the masking risk the round-1 verifier listed as a nit. It is an inference from timing, **not proven**.
- No Pi tool, result or cancellation evidence was produced. E2 is not advanced by this run. The runner is ephemeral; there is nothing of ours left to clean up on it.

## 3. Repair 2 — diagnostics only

Red first: `DiagnosticsTests` committed failing (4 errors), then green.

- `controller.failure_report` prints the stage reached (`context`, `sources`, `download`, `pull`, `endpoint_start`, `container_create`, `container_inspect`, `admission`, `pi_result`, `worker_exit`, `endpoint_complete`, `receipts`) and a bounded reason: a first-party refusal text, or only the exception type and errno, never untrusted output.
- On a failure, `cleanup_resources` calls `DaemonEndpoint.abort()` instead of `close()`. It stops the fixture at once, removes only the exact socket name the fixture bound, then unstages. The first failure is no longer hidden behind a 50 s wait and a second refusal.
- The fixture's own stderr (first-party, at most 2 KiB) is kept and included in a failure report, so "grant exhausted" and a bind failure can be told apart.
- Test change with reason: `test_e2.py`'s ordinary-host refusal now expects `"stage": "context"` in the output; the refusal itself is unchanged.
- Hand mutants, each killed and restored: cleanup always calling `close()`; a generic reason in place of the refusal text; `abort()` not stopping the fixture; `abort()` not removing the socket.

## 4. Verify

- **Pass:** `test_daemon_route.py` 17 tests with the real fixture (root, disposable container), `test_e2.py` 15, `test-wire.mjs` 2, `git diff --check`. No processes, `/run/e2pi-*` or temp directories left.
- **Pass:** PR CI `Full gate (Ubuntu)` on `5c7158c` ([job](https://github.com/rikuripi/Rikuri-PI/actions/runs/50962781523/job/157329032655)). Required CI does not run the `spikes/e2-pi` tests.
- **Verifier (review round 2): PASS**, no Important finding. It confirmed the red state (4 errors, missing interfaces), matched every run claim above to the job steps and log, and drove the real controller with the real fixture and a stubbed Docker that returned hostile output. A failed container create now reports `stage: container_create` in 0.1 s without echoing the hostile text; the same driver on `241efd1` gave the generic reason after 45.1 s, reproducing locally the masking this record infers (the hosted cause itself stays unproven). `abort()` removes only `<stage>/sock/model.sock` and the staged files. Nits for the backlog: surviving mutants (dropping `failing = True` in `run()`, an unbounded stderr read, dropping one stage marker), since nothing tests `run()` past `context`; `stderr_tail` keeps the first 2 KiB, not the last; a second unclosed-reader ResourceWarning on the overrun path; a cleanup refusal can still replace the first reason while `stage` stays correct; the red tests failed on missing interfaces, and the behavioural red is the verifier's base comparison.
- **Not yet proven:** the cause of the hosted failure. Only a second run can show it, and that needs the owner's separate authorization.

## 5. Close Out

**BLOCKED** on this task's run: the one authorized execution failed without naming its cause. Repair cycles used: 2 of 2, so if the next run fails for a reason that needs a code change, that is a new task for the owner to authorize.

**Next (owner decision, not started):** after merging the diagnostics PR, authorize one more run with the same workflow and value. Its report will name the stage that fails, or pass.

## Addendum — second run (2026-12-22)

Owner: "Yes, run it" (project chat, 03:36 UTC). [Run 50964638864](https://github.com/rikuripi/Rikuri-PI/actions/runs/50964638864), job `157335174138`, revision `8a6e2e7`: steps 1–6 passed again; the probe reported `{"stage": "endpoint_start", "reason": "fixture endpoint start refused; no fallback", "fixture_stderr": "setpriv: failed to execute /run/e2pi-…/rikurid-e2-fixture: Permission denied\n"}`. The diagnostics worked; the cause needs a code change, and this task's repairs are used up, so it moved to a [follow-up task](2026-12-22-e2-stage-location-fix.md) the owner approved.
