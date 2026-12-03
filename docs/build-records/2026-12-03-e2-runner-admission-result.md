# Build Record — one authorized E2 runner admission run

| Field | Value |
| --- | --- |
| Date | 2026-12-03 |
| Branch | `docs/e2-runner-admission-result` |
| Execution source | Owner-merged PR #51; `main` at `92b624f59be2a272dbbd9619e879b0bbca923921` |
| Stage / item | Foundation-0 Stage 00, S00.12 / E2 runner prerequisite only |
| Status | DONE — hosted Python smoke execution/verification only; documentation CI/merge receipts on the task PR |

## 1. Plan — Task Contract

1. **Outcome:** Execute the owner's single authorized manual hosted-runner admission attempt and publish its actual result without changing the approved controls or running Pi.
2. **Scope:** Routine operation/evidence only, using the already owner-reviewed high-risk profile unchanged. Read GitHub merge/workflow/run metadata and logs; add this record and, if useful, exact machine evidence under `docs/build-records/evidence/2026-12-03-e2-runner/`, plus a current observation in the existing Stage 00 gate record. No code, workflow, runtime/image/dependency, guard, gate, reference-host, VPS isolation or live-node change; no Pi/model execution, E2 verdict or stage closure. No inference that a Python-image smoke check admits a future Pi runtime.
3. **Done when:** Verify merge and exact deployed source; dispatch exactly one `e2-runner-admission.yml` run on `main`; read back its exact run ID/event/head/status and final job logs. For success, validate the real strict parent/child receipt against the deployed profile, revision, run/attempt and probe hash. For failure/refusal, record the exact failure and classify admission BLOCKED/Not yet proven without retry, bypass or fabricated evidence. Publish a scoped documentation PR with links/checks; merge it only if routine authority conditions hold. A terminal job status alone is not a containment receipt.
4. **Authority:** Owner said **“Merged. run admission”**. Verified PR #51 MERGED at `2026-12-03T16:59:55Z`; merge commit `92b624f59be2a272dbbd9619e879b0bbca923921`. Deployed workflow/probe tree matches reviewed head `2ee4673818d2ecb238d683460600a1040857d6dd`. Existing root worktree was clean; one task branch, no new worktree, no other workers. GitHub reads and one explicit manual dispatch are authorized; all container operations belong exclusively to that fresh hosted runner, never this VPS. Local work is read/parse/hash of known first-party source and received evidence, targeted documentation checks, own commits/push/PR and routine docs merge if eligible. No independent code review required because no execution/control code changes; existing reviewed profile is reused.
5. **Limits:** Twenty-minute task window beginning `2026-12-03T17:00:57Z`; approved workflow job timeout ten minutes, one instance/attempt, zero execution repairs/retries, no fallback profile. No paid runner/model/extra VM service, cache or artifact upload; only standard public-repository hosted CI and public digest-pinned image retrieval by the trusted Docker client. No worker/provider calls; assistant monetary/token usage unknown. If terminal evidence cannot be obtained inside the limit, report its exact run handle and BLOCKED rather than rerunning.

## 2. Build / operation

- Preflight: source/merge checked, existing admission-run list empty, approved workflow unchanged. No Docker/namespace command was issued locally.
- Dispatched once: [run 47157845460](https://github.com/rikuripi/Rikuri-PI/actions/runs/47157845460), job `144436710736`, event `workflow_dispatch`, branch `main`, exact revision `92b624f59be2a272dbbd9619e879b0bbca923921`, attempt 1. Read-back confirmed all identities before interpreting success.
- Job ran `2026-12-03T17:03:01Z`–`17:03:18Z` (**17 seconds**) and completed **success**. The approved preparation suite also ran on that host: **11 tests OK**.
- Retrieved the exact job's actual log and extracted its single machine receipt. Stored the unaltered JSON values in [admission receipt](evidence/2026-12-03-e2-runner/admission-receipt.json), alongside actual [GitHub run/job metadata](evidence/2026-12-03-e2-runner/workflow-run.json). Full retrieved log is locally at `/home/hermes/.hermes/cache/scratch/e2-admission-47157845460.log`; GitHub's exact run/job remain the canonical log handles. No synthetic API response or model/tool transcript was constructed.

## 3. Debug

N/A: execution/evidence task, not permission to repair. No workflow failure/refusal and no execution repair or retry occurred. A local extraction assertion initially expected a tab immediately before the unit suite's `OK`; actual GitHub logs contain a timestamp before `OK`. Inspected those two log lines and corrected only the extraction condition to require the exact suite step and timestamped `OK`. The already completed run/receipt/tests were unchanged and were not rerun. The CLI read-only watch was automatically tracked by the tool because its requested timeout exceeded the foreground cap; its exact process was collected as exited 0, with no second watcher or runtime worker started here.

## 4. Verify

- **Pass — actual hosted smoke:** exact run/job completed successfully, not merely queued or dispatched. Strict receipt validation uses the reviewed first-party `validate_report` function against the captured real `checks` object. Every required field is present and strictly `true`: **15 parent + 15 child = 30 checks**.
- **Pass — observed boundaries within this profile:** unprivileged identities, empty capability sets, no-new-privileges, seccomp filter, enforcing AppArmor, distinct namespaces, environment allowlist, cgroup-v2 resource limits, allowed scratch read/write, read-only root and probe, unreadable host canary, denied external/metadata/host-loopback access. The child repeats those checks. The reviewed controller emits success only after source-integrity verification, clean container exit, exact task-container removal and an empty name read-back. This is a bounded smoke check, not full escape-resistance assurance.
- **Pass — receipt/source identity:** run `47157845460`, attempt `1`, revision above, profile `e2-github-admission-v1`, approved image `docker.io/library/python@sha256:1475c4f5b6bcb7d35e57661d6f5d7429ec4041275633c15f2b49350ac898276d`; captured probe SHA-256 `04ffe69af1292260f7c240d10cbfcc266b1f1017cc555cc7f2a348a0bedd2771` equals the merged `payload.py` bytes. The deployed workflow/profile was byte-identical to the previously reviewed implementation before dispatch. No current source or result was inferred from an earlier unit fixture.
- **Pass — explicit non-completion flags:** captured `pi_executed=false`, `provider_calls=0`, `e2_complete=false`, `reference_host_admitted=false`. These counters concern the experiment, not the assistant's own model/tool usage.
- Documentation-only publication: parse both evidence JSON files, check local links/anchors, diff scope/whitespace and redacted secrets, then observe actual `Full gate (Ubuntu)` on this task PR before any routine merge. No local full gate rerun or independent code review is required for unchanged execution code; existing preparation review remains applicable. The PR carries its final-head CI/merge receipts.
- **Not yet proven:** admission of an actual Node/Pi image/profile, Pi source/dependency adoption and headless tool/result/cancel/provider behavior, E2 placement/acceptance, the reference host, S00.13 and stage exit. A Python-image pass does not admit a different runtime.

## 5. Close Out

**DONE for the single authorized hosted smoke execution and receipt verification.** Exactly one dispatch/attempt; zero execution repairs, control changes, local Docker/namespace operations or Pi/provider calls. No paid runner/model/service, cache or artifact upload was added. The job used the existing standard hosted runner for 17 seconds; assistant token/monetary usage is unknown. The earlier VPS refusal remains in force. No user data, live node or reference installation was accessed.

Publication is limited to this record, the two captured JSON evidence files and the Stage 00 progress note; workflow/runtime/security-control files remain unchanged. This routine evidence PR can merge only after its actual required CI is green and scope checks pass; no high-risk merge, stage closure or new experiment is implied. Reverting that documentation PR removes only the observation, not PR #51's already owner-approved workflow or any runtime/user data. The completed hosted VM/container is disposable; no persistent experimental worker was provisioned on the VPS.

**Recommended next task, not started:** prepare the bounded E2 Pi-runtime experiment, inspecting/pinning its real source/dependencies/image and repeating admission in that exact profile before Pi execution. Pi adoption/placement and any new CI/runtime control remain their own owner decisions.
