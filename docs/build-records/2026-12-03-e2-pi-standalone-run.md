# Build Record — one authorized standalone Pi hosted run

| Field | Value |
| --- | --- |
| Date | 2026-12-03 |
| Branch / execution base | `docs/e2-pi-standalone-run` / `471f1d311acb3d89e7b49c84d7e1f69025f35f1f` |
| Stage / item | Foundation-0 Stage 00 / S00.12 E2, one run only |
| Status | DONE — one actual hosted run passed; documentation publication/CI recorded on the task PR |

## 1. Plan — Task Contract

1. **Outcome:** Execute the owner's one authorized exact-profile hosted admission/Pi attempt and retain its actual result, without treating fixture output as live evidence.
2. **Scope:** Routine operation/evidence of the unchanged owner-reviewed and adopted high-risk harness from PR #55. This record, exact sanitized run/job/log/receipt metadata under `docs/build-records/evidence/2026-12-03-e2-pi-run/`, and a Stage 00 progress observation only. No code/workflow/profile/image/dependency/control change or repair; no VPS Docker/namespace/Pi operation, Node/npm adoption, real provider credential/generation, production placement, reference-host qualification, S00.13, E2 closure or stage completion. Actual success is only a bounded observed probe, not tamper-resistant measurement against Pi sharing the worker UID.
3. **Done when:** Verify owner merge and byte-identical deployed workflow/harness, dispatch exactly one manual main-branch run, and read back its exact revision/event/run/attempt and final jobs/logs. For a pass, strictly validate the captured real admission/trace/identity/source hashes and independent broker receipts plus shutdown/cleanup flags. For any refusal/failure, preserve the exact failure, distinguish proven from unknown execution phases, stop without retry/fallback, and report BLOCKED rather than invent a result. Publish a documentation-only evidence PR with scope/link/JSON/whitespace/secret checks and actual required PR-head CI. No new placement/control/code claim requiring another implementation review is made; the adopted profile's independent review remains applicable.
4. **Authority:** Owner explicitly said **“Authorize the run”** after a scoped request for one hosted admission/Pi run. PR #55 verified MERGED at `2026-12-03T21:19:09Z`, merge `471f1d311acb3d89e7b49c84d7e1f69025f35f1f`; exact workflow and `spikes/e2-pi/` match reviewed final head `fcfcbfc1bdca1861fd4e54d6115fdb91192ccd2a`. Preflight run inventory empty. GitHub reads, one workflow dispatch, actual evidence capture/validation and the task's own branch/commits/push/PR are authorized. Only the disposable standard hosted runner may operate its container/Pi, and only after the approved admission. Routine evidence merge is allowed solely under AGENTS.md §6; no high-risk merge or further dispatch is inferred.
5. **Limits:** Twenty-minute operation/publication window from `2026-12-03T21:31:00Z` to `2026-12-03T21:51:00Z`, within E2's original two-day experiment box. Approved job timeout ten minutes. Exactly one dispatch/attempt, zero execution repairs/retries or profile relaxation; one builder, no new workers. No paid runner/VM, experimental model generation, artifact/cache upload or host-security change. Parent-assistant cost unknown. Stop on admission/permission refusal; if evidence or publication cannot finish within the window, retain the exact run handle and report the remaining blocker.

## 2. Operation

Preflight passed: owner merge read back; fetched main matched the adopted source; prior workflow run list was empty. Dispatched exactly once: [run 47207692646](https://github.com/rikuripi/Rikuri-PI/actions/runs/47207692646), [job 144616341924](https://github.com/rikuripi/Rikuri-PI/actions/runs/47207692646/job/144616341924), attempt 1, `workflow_dispatch`, branch `main`, revision `471f1d311acb3d89e7b49c84d7e1f69025f35f1f`, actor `rikuripi`. Read-back verified identity before interpreting the result.

Actual job: **success**, 11 seconds, with 15 first-party unit tests passing before the actual admission/Pi step. The real machine receipt reports `pi_executed=true`; this was not just the Python smoke or a scripted RPC fixture. The five-event trace contains normal tool start/successful end, cancellable tool start/error end, then successful abort response. The worker processed 51 actual RPC records. The host broker recorded exactly three synthetic model responses and a fourth observed-abort acknowledgement.

Captured [Pi/admission receipt](evidence/2026-12-03-e2-pi-run/pi-receipt.json), [selected actual API fields](evidence/2026-12-03-e2-pi-run/workflow-run.json) and [local receipt validation](evidence/2026-12-03-e2-pi-run/receipt-validation.json). Original API responses and complete retrieved CLI job log are durable at `/home/hermes/reviews/Rikuri-PI/e2-pi-run-47207692646/`; their SHA-256 hashes are in the validation record. No received values were replaced with fixture output.

## 3. Debug

Not a repair task. A failed run does not authorize a second attempt or code/control changes. Local log parsing corrections may not alter the received evidence or cause a rerun.

## 4. Verify

- **Pass — actual hosted run/identity:** exact event/revision/branch/run/attempt/actor, sole job and completion verified by fresh GitHub API reads. Exactly one live schema-1 machine receipt extracted from the actual execution step, not the fixture-test step.
- **Pass — exact-profile admission:** captured parent and child each have all 18 required checks, strictly `true`. Revalidated against the deployed first-party check set and controller validator. The observed scope includes UID/capabilities, no-new-privileges, seccomp/AppArmor, namespaces, allowlisted environment, cgroup limits, allowed scratch, read-only root/source/release/broker mount and denied host-file/external/metadata/host-loopback access. This is bounded admission, not full escape resistance.
- **Pass — real Pi driveability:** normal `rikuri_e2` tool/result verified, result-dependent synthetic assistant response accepted, blocked tool received abort (separate host acknowledgement), abort RPC succeeded, idle/clean shutdown verified. The strict real five-event trace and 51-record count were revalidated with the deployed result validator. The actual controller receipt also reports clean container shutdown/removal/readback, `cleanup_verified=true`.
- **Pass — identities/grants:** exact archive/image/profile/task/run/revision identities match the adopted implementation. All five captured mounted-source SHA-256 values equal their exact deployed Git blobs. Host broker receipts are sequences 1–4 (`tool`, `result`, `cancel`, `cancel_seen`), with three fixture model responses, zero external provider calls and no provider credential.
- **Pass — explicit scope flags:** `e2_complete=false`, `reference_host_admitted=false`; no production placement or stage closure. Pi shares the worker UID, so the worker trace is not tamper-resistant against Pi. The host broker and container state are independent checks, not proof of honest Pi internals.
- Publication checks: parse all three evidence JSON files, local links/anchors, allowed five-path documentation scope, whitespace and redacted secrets, then actual required PR-head Ubuntu CI before a routine merge. Existing code/profile/control files are unchanged; no local full gate or second implementation review is needed for this evidence-only operation.
- **Still open:** the overall E2 placement/acceptance decision, production integration, reference-host/S00.13 qualification and Stage 00 exit. The hosted observation does not decide these.

## 5. Close Out

**DONE for the single authorized hosted run and actual receipt verification.** One dispatch/attempt; no execution repair, retry, fallback, control change, VPS Docker/Pi/namespace operation or live-node/reference-host access. Standard disposable hosted job used 11 seconds; no experimental provider generation or paid runner/VM service was added, and no worker cache/artifact was uploaded. Parent-assistant cost is unknown.

Publication is a routine evidence-only PR under AGENTS.md §6, after its actual required CI is green; its final head/check/merge receipts are recorded on the task PR. E2, production placement, reference-host qualification and Stage 00 remain open. Reverting the evidence PR removes this observation, not the adopted harness or a deployed runtime.

**Next recommended task, not started:** interpret this bounded live result against the remaining S00.12 placement/acceptance requirements and propose the owner-facing keep/simplify/drop and containment decision. No further execution, S00.13 or stage closure is authorized by this one run.
