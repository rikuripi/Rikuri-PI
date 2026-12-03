# Build Record — S00.12 / E2 Pi headless driveability

| Field | Value |
| --- | --- |
| Date | 2026-12-03 |
| Branch | `spike/s00-12-e2-pi-driveability` |
| Base | `7baf7b6afd89da4bbb9e6d81781a3dc4b8395993` |
| Stage / item | Foundation-0 Stage 00, S00.12 / E2 |
| Owner authorization | “Next” after the explicit S00.12/E2 recommendation |
| Status | BLOCKED — VPS refused namespace admission; Pi/E2 behavior Not yet proven |

## 1. Plan — Task Contract

1. **Outcome:** Determine whether Pi can be driven by Rikuri-controlled tools with captured results and cancellation, without giving Pi host authority or provider credentials.
2. **Scope:** One throwaway E2 task, not production integration. First characterize whether this VPS admits a disposable, secret-free, least-privilege, no-network process environment. Only if admitted: inspect/pin upstream Pi provenance, source/license/dependencies and side effects before execution; use deterministic fake model responses and one controlled fake tool, no paid models. Artifacts are this record, sanitized receipts under `docs/build-records/evidence/2026-12-03-s00-12-e2/`, and a dated progress note in the current Stage 00 record. Any throwaway probe code stays in task-owned scratch storage and is disposed or explicitly retained as non-production evidence before task close. No runtime/canonical/schema/config/control/CI/dependency change, stage close, host security change, privilege grant, node access, real credentials or external generation.
3. **Done when:** A real Pi headless session accepts one controlled tool, records invocation/result and responds to cancellation, with evidence of disabled/contained built-in tools/extensions and Rikuri-owned credential-free model routing. Failure to admit safe execution is **BLOCKED**, not a Pi verdict or E2 completion. A source feature list or mocked Pi transcript is never a pass. Documentation-only stop receipts need link/anchor/whitespace/secret checks and actual task-PR CI, not a fabricated running-system result.
4. **Authority:** Read repository rules/current plan, host/account/tool metadata and approved public upstream metadata/source; at most one least-privilege user/network/mount namespace admission attempt executing only `/usr/bin/true`, not Pi. No sudo, container startup/control, Docker socket use, security-profile alteration or alternative isolation trick after a permission refusal. Stop and ask the owner on refusal. Task branch/receipts/commit/push/PR are authorized routine mechanics. One builder; at most one independent verifier after actual code/placement claims are ready. No verifier is needed to assert only that a system command was refused and no untrusted code ran. High-risk placement/runtime changes require the owner's merge; a documentation-only blocked receipt does not authorize them.
5. **Limits:** E2's approved two-day time box, with up to one recorded placement day per Stage Plan; admission preflight capped at 20 minutes from `2026-12-03T02:50:55Z`, one refused attempt ends that operation. No experimental model spending or third-party install. At most two repair cycles and two review rounds, not reset by route/branch changes. Record observed time; parent-assistant token/monetary use unknown. No optional Paideia work or next Foundation item begins from this task's result.

### Characterization / ownership

- Clean/fetched checkout at base; GitHub auth passed and no open PR returned. Read AGENTS.md, Engineering Standard risk rules/Template A, Architecture §13.1 and Stage Plan E2 register; Stage 00 record already leaves E2 open.
- Current machine: `srv2208811`, UID/GID 1000 (`hermes`), groups `hermes` and `users`, kernel `7.0.0-44-generic`. Node `v26.12.1`, npm `12.2.2` available. `docker` and `unshare` commands exist; no `bwrap`, `podman`, `firejail` or `nsjail` command was found. Command presence is not isolation or permission evidence. No node/container operation has run.
- The reference installation in the existing Stage 00 record is the owner's separate Ubuntu machine; this VPS cannot silently become that reference. No access to that machine or its node is inferred.
- E2 involves high-risk execution/placement assertions if attempted. The admission-only receipt may remain routine documentation if no third-party code executes and no boundary changes. No automatic fallback from failed containment to running Pi as the host's normal user. An empty HOME or disabled prompts are not a demonstrated process/filesystem/network boundary.

## 2. Build

- Executed exactly one trusted-system namespace admission command, with child environment limited to `PATH` and `LANG`: `/usr/bin/unshare --user --map-root-user --mount --net --fork /usr/bin/true`.
- **Refused:** exit 1, stderr `unshare: write failed /proc/self/uid_map: Operation not permitted`. The intended child did not demonstrate an admitted isolation boundary. Raw receipt: [host-admission.json](evidence/2026-12-03-s00-12-e2/host-admission.json).
- Stopped that action immediately, with no alternative namespace flags, sudo, Docker socket, container startup, security-policy change or unrestricted-host execution. No upstream Pi archive, installer, dependency or code was downloaded or executed. No fake or paid model endpoint was created; there are no tool/result/cancel transcripts.
- The submitted diff is **routine documentation/evidence only**: a refused admission command plus a current-stage progress note, not an execution-boundary change or security qualification. A future live E2 placement/probe remains high-risk and needs its own independent verification and normal owner authority.

## 3. Debug

N/A: planned feasibility check, not a defect repair.

## 4. Verify

- **Observed Fail / host refusal:** exact command, base revision, date, sanitized child environment, exit code and stderr recorded in the JSON receipt. No retry or bypass; receipt explicitly states `pi_downloaded=false`, `pi_executed=false`, `provider_calls=0`, `host_security_changes=false`, `container_operations=false`.
- **Pass, receipt checks only:** `python3 /home/hermes/.hermes/cache/scratch/check-e2-blocked-host.py` checks the three allowed paths, exact refusal fields, no-execution flags, three local links/no added anchors, unchanged IN PROGRESS stage and tracked/new whitespace. Redacted Gitleaks scans of the evidence directory and Build Record found no leaks. Staged checks run again before commit; task-PR final-head CI is observed after push and linked on the PR.
- **Not yet proven:** Pi headless driveability, fake-tool injection, result capture, cancellation, disabled/contained built-in tools/extensions, credential-free Rikuri model routing, reference-host placement and E2 keep/simplify/drop verdict. A failure on this VPS does not invalidate Pi or close S00.12.
- Documentation acceptance uses scope/link/anchor/whitespace/secret checks and the actual head's Ubuntu PR gate. No live-Pi tests, full local runtime gate or independent security verifier is run for a documentation-only blocked receipt. CI green would certify the receipt diff only, never the missing E2 behavior.
- Review checks: no unsafe retry/authority expansion, no fallback or fabricated Pi evidence, unchanged acceptance criteria and stage IDs. No open Important finding in the evidence-only diff; no control, dependency, protected runtime or production-code change.

## 5. Close Out

**BLOCKED**, not E2 completion. Namespace receipt timestamp `2026-12-03T02:52:58Z`, within the 20-minute admission budget begun at `02:50:55Z`. No repair cycle or third-party execution occurred. Parent-assistant token/cost usage unknown; experimental model/API spend and calls zero. No deploy, stage closure or next implementation task started.

Record the blocked-host note and publish its task PR under the routine documentation rules; final CI/merge receipts are recorded on that PR. No production behavior was changed, so rollback is a reviewed revert of the evidence-only PR if needed. No owner work, branch, data or source was deleted.

**Proposed next task, not started:** run this same E2 task on an owner-approved disposable runner with proven least-privilege filesystem/network isolation. Prefer a separate VM/worker over adding broad privileges or Docker-group access to this account. The owner's reference machine is not accessed or changed without explicit authorization; its live-node boundary remains in force. No alternate host or relaxed placement has been selected.

## Skipped / Deferred / Resequenced

| Item | Disposition | Reason | Dependency impact | Owner | New stage / ordinal | Reactivation / acceptance condition |
| --- | --- | --- | --- | --- | --- | --- |
| Upstream Pi inspection/pinning and execution | Blocked before download/execution | No admitted disposable runtime on this VPS; namespace permission refusal | E2 remains open; production Stage 04 depends on its eventual placement answer | Product owner / E2 implementer | Unchanged: Stage 00 S00.12 | Owner-approved disposable runner; inspect source/provenance/license/dependencies before execution |
| Tool injection, result capture, cancellation and placement evidence | Not yet proven | Pi not executed; no honest result can be claimed | Stage 00 cannot close on this receipt | Product owner / E2 implementer | Unchanged: Stage 00 S00.12 | Actual headless Pi call/result/cancel trace, contained/disabled tools/extensions, Rikuri-owned credential-free provider route and required independent review |
| S00.13 sandbox admission / stage demo / stage closure | Not started | Outside this one task; no scope or reference-machine permission change | Existing prerequisites/gates unchanged | Product owner | Existing plan sequence | Separate admitted task; stage closure remains owner-only |
