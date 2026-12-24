# Build Record — S00.13 admission runbook and Stage 00 closure checklist

| Field | Value |
| --- | --- |
| Change | A step-by-step runbook for the owner to run the S00.13 sandbox admission probe on the Ubuntu reference machine, a read-only host evidence collector, and the Stage 00 closure checklist below |
| Date | 2026-12-10 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/s00-13-admission-runbook` |
| Stage Gate | Foundation-0 Stage 00, S00.13. Preparation only; no gate closes |
| Related ADR / requirement | ADR 0000 (September 28 addenda), ADR 0016; Test Strategy §8.2 |
| Status | COMPLETE when the PR merges. S00.13 itself stays OPEN until the owner runs the probe |

## 1. Plan — Task Contract

1. **Outcome:** The owner can run the one-day S00.13 admission probe on their Linux machine from one document, and knows exactly what else is open for Stage 00.
2. **Scope:** Documentation plus one read-only script, routine tier: `docs/runbooks/s00-13-admission-probe-linux.md`, `spikes/s00-13-admission/collect-host.sh`, this record. Not included: running the probe, installing anything on any host, changing the gate record, Stage Plan or any control, an automated probe runner.
3. **Done when:** links resolve, `git diff --check` is clean, `shellcheck` is clean on the script, the script runs on the agent server and refuses bad input, `Full gate (Ubuntu)` is green.
4. **Authority:** Owner, 2026-12-10, Hermes chat: "Yes write step by step S00.13 runbook for linux (I'm on Linux now)" and "prepare checklist and start the schema work". Network: read-only GitHub, quay.io and a download of one public release file, inspected as data and not installed.
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Build and findings

Findings that change the plan, from reading OpenShell's current release (the agent had no Podman host to run it):

- **The September 28 receipt is for v0.1.2, which two published advisories cover** (`GHSA-94c7-w546-2p4f` Landlock symlink, 0.1.0–0.1.7; `GHSA-ph5m-9489-x9qm` credential boundary, 0.1.5–0.1.7; both fixed in 0.1.8; a third, `GHSA-rh98-cmrc-mr4w`, affects only 0.1.6). The receipt cannot stand for a pinned release. The runbook pins v0.1.12 (2026-12-08, latest).
- **The project moved** from `NVIDIA/OpenShell` to `ai-openshell/openshell` (CNCF). Images moved to `quay.io/ai-openshell`. The old `ghcr.io/nvidia/...` image names in the September gateway config no longer apply.
- **A rootless Podman driver exists and is documented as supported.** That meets the Stage Plan's "dedicated account or rootless engine" without ever touching the Bitcoin node's rootful Docker.
- **The proposal route can be turned off** (`agent_policy_proposals_enabled=false` makes `policy.local` answer 404). The runbook tests that rather than assuming it, and tests that `proposal_approval_mode` resolves to `manual` at gateway scope.
- **Checked by the agent on the exact release file:** the `.deb`'s SHA-256 equals the release page and checksum file (`569556584c17f2a4e79a99ccf2ab0699a513819f640913b204715966ff1d7384`); a valid Sigstore attestation ties it to `release-publish.yml` in `ai-openshell/openshell` at commit `2b9b535669d7348d109ca3193a8114eb30d53435`; `postinst` is identical to the source and only reloads systemd; no setuid files; the Podman, Docker and VM driver binaries are inside. quay.io lists both `0.1.12` runtime image tags with the digests quoted in the runbook.
- **Collector script:** run on the agent server against its own account and a missing one. It reported this server's Landlock and AppArmor modules, user-namespace sysctl values, and that this server's own `hermes` account is in the `docker` group. It refuses an existing output directory and missing arguments. Its manifest verifies.

## 3. Stage 00 closure checklist (state at 2026-12-10)

Source: the [Stage 00 gate record](../stage-gates/foundation0/00-bootstrap-kernel.md) and [ADR 0016](../architecture/adr/0016-e2-pi-inside-envelope.md). **Stage 00 cannot close until every row is done and the owner closes the stage.**

| # | Open item | Who | State | What closes it |
| --- | --- | --- | --- | --- |
| 1 | **S00.13** sandbox backend admission probe on the reference installation | Owner runs; agent writes the record | Paused at step 3 since 2026-12-22, waiting for a fixed OpenShell release | Owner runs the runbook; agent turns the evidence into a Build Record; the gate line is updated with the result, pass or not |
| 2 | The accounts running `rikurid`, Pi, model servers and tool servers are outside `docker`, `lxd` | Owner decides; run recorded in S00.13 step 6 | Owner chose a separate account (2026-12-20); proof comes with S00.13 step 6 | Choose a separate account for those processes, or remove the groups; record which |
| 3 | ~~**E2 / S00.12** acceptance~~ | Owner | **Closed 2026-12-22:** accepted, owner option A ([record](2026-12-22-e2-acceptance.md)). Removing the spike code stays a separate owner decision | The owner accepts a disposition after reconciling the literal endpoint and type obligations (ADR 0016 table). The experiment closeout (keep, simplify, drop; what happens to the spike code) is separate and also open |
| 4 | ~~**ADR 0004** threat-model assumptions~~ | Owner | **Closed 2026-12-20:** accepted as written ([record](2026-12-20-adr-0004-acceptance.md)) | Owner accepts or sends changes |
| 5 | ~~Bootstrap gate row on the live gate board~~ | Agent | **Closed 2026-12-22** ([wrap-up record](2026-12-22-stage-00-wrap-up.md)) | Update the row from the existing CI evidence (needs the owner's go-ahead because it edits the gate record) |
| 6 | Stage 00 evidence boxes: T00.01–T00.12 linked, "failure/security/health integration evidence", "required Build Records complete", "documentation/ADRs/Module Contracts current", "threat/control/test traceability current", "Scrap Sweep/clean-tree review", "no unexplained skips or unowned debt" | Agent prepares; owner checks | Reconciled 2026-12-22 ([wrap-up record](2026-12-22-stage-00-wrap-up.md)); the gate record lists what is left | After S00.13 and E2, run one reconciliation pass and link each claim |
| 7 | ~~**Owner demo:** `init`, create a task, forced restart shows the same state, a deliberately broken change fails CI~~ | Owner watches; agent can prepare the script | **Closed 2026-12-23:** the owner ran it on the reference machine, `DEMO PASS` ([output](evidence/2026-12-23-stage-00-demo/output.txt)); interim receipt issued | Run it on the reference machine and fill the Receipt |
| 8 | Flaky guard test (4.0 s wall limit), noted 2026-10-07 | Agent | Open follow-up | Fix or disposition as owned debt |
| 9 | Owner decision to close Stage 00 | Owner | — | After rows 1–8 |

**Not blocking, but visible:** the Stage 01 work begun in parallel (owner decision 2026-12-10, S01.14 concept-layer schema) is outside Stage 00's scope. The Stage Plan and AGENTS.md say not to pull later-stage work into Stage 00; the owner chose parallel preparation on a branch, which this checklist does not change. Nothing from that branch merges before the owner decides how to sequence it.

## 4. Debug

N/A.

## 5. Verify

Links and anchors checked; `git diff --check`; `shellcheck` clean; collector run locally (see §2); CI on the PR. **Not proven:** every OpenShell and Podman command in the runbook (agent had no host to run it). The runbook says so in its status line and in its known-gaps section.
