# Build Record — S00.13 sandbox backend admission probe: result

| Field | Value |
| --- | --- |
| Change | Record the S00.13 probe on the reference machine, and correct the runbook from the real run |
| Date | Steps 1 and 2 on 2026-12-22; steps 3 to 7 and the account check on 2026-12-25 UTC, about an hour and a half (evening of 2026-12-24, Pacific) |
| Author / agent session | Run by the owner; written by Claude Code, project thread "Run S00.13 sandbox test on Linux" |
| Branch | `claude/s00-13-result-17981826853184` |
| Stage Gate | Foundation-0 Stage 00, S00.13 |
| Related | Stage Plan S00.13; Test Strategy §8.2 (admission row only); ADR 0000 (September 28 addenda); ADR 0004; [runbook](../runbooks/s00-13-admission-probe-linux.md); [move to 0.1.14](2026-12-25-s00-13-openshell-0-1-14.md) |
| Status | Probe complete; candidate admitted for Stage 03 qualification. PR open |

## 1. Plan — Task Contract

1. **Outcome:** The owner knows whether the first sandbox candidate can run on their machine without weakening it, with evidence.
2. **Scope:** Documentation, routine tier: this record and its evidence, the runbook, the gate record, the Stage Plan checkbox, the threat model's evidence paragraph. Not included: Stage 03 qualification, closing Stage 00, or any code or control.
3. **Done when:** every field S00.13 names has a recorded result or an explicit gap; links resolve; `git diff --check` is clean; `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-25: chose the self-built driver and ran every command on the reference machine. No independent check required (documentation only).
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Result

**OpenShell 0.1.14 with rootless Podman 5.7.0 is admitted as the first Ubuntu backend candidate, on exactly the versions below.** Default host protections stayed on, and no step needed one changed. Admission means "worth qualifying at Stage 03", not "safe for untrusted work".

| S00.13 field | Result | Evidence |
| --- | --- | --- |
| Versions | Pass | Kernel `7.0.0-48-generic`; Podman 5.7.0, rootless, cgroup v2; OpenShell CLI and gateway 0.1.14 (`7cccb5af`); Podman driver built from `ai-openshell/desktop` `a3843cb` |
| Provenance | Pass | Four release files: hash `OK` and GitHub attestation exit 0. Driver: `128bee86268682c20dc2bc75fc2783d06e4962472c980b2a6e6ad5ddd0be3117`, equal to three agent builds. Supervisor image `sha256:bb353738f0204e8ca591e5835f572d639ac842e12b3ef89fe192e882c824490c`; the program inside equals the attested release file |
| License, advisories | Pass | Apache-2.0. Five published advisories, none covering 0.1.14, read 2026-12-25 |
| Privileges and services | Pass | Root was used for Podman packages, the `rikuri-sbx` account, linger, and copying files between accounts. OpenShell itself is installed in that account's home and runs as its user service, on `127.0.0.1` only |
| Filesystem | Pass | Baseline 10 of 10 allowed; in the sandbox the 2 permitted operations worked and the 5 forbidden ones were denied, including a symlink escape and a child process |
| Network | Pass | TCP, HTTP and UDP blocked; the mock server saw the baseline's three requests and none from the sandbox |
| Worker container | Pass | `net=none`, no capabilities, `no-new-privileges`, at most 128 processes |
| Approval mode | Pass | `proposal_approval_mode = manual (global)` |
| Worker's proposal route | Pass, see finding 1 | Both `policy.local` calls: `404 feature_disabled`; nothing approved |
| Controller account | Pass | `rikuri-sbx`: groups `rikuri-sbx`, `users`; no root-equivalent group |
| Accounts for `rikurid`, Pi, model servers | Pass for the accounts; nothing runs in `rikuri` yet | `rikuri` (created for `rikurid` and Pi): groups `rikuri`, `users`. `ollama` (local models): `ollama`, `video`, `render`. No root-equivalent group in either, checked 2026-12-25. The owner's own account is in `docker`, `lxd` and `sudo`, so Rikuri must not run there |
| Host loopback | Pass for the worker, see finding 3 | A live listener on `127.0.0.1` was reachable from the host and blocked from the sandbox under all three names tried |
| Bitcoin node's engine unused | Pass | `rikuri-sbx` is not in `docker`, and `/var/run/docker.sock` is `root:docker`, mode `srw-rw----` |
| Operational cost | Recorded | Driver build 1 min 24 s; sandbox start 1.2 s; gateway service 83 MB, 85 MB peak; 1.9 GB of images and 1.8 GB of build files. No manual repair. Cleanup left no container |

Probe output: [evidence](evidence/2026-12-25-s00-13-admission/README.md).

## 3. Findings

1. **A blocked connection drafts a rule by itself.** With proposals disabled, OpenShell still queued a pending request to allow the blocked destination. It opened nothing, and manual mode needs a person to approve it. Stage 03 must keep Rikuri from ever approving through this surface (S03.11, T03.05).
2. **AppArmor does not confine these containers.** The host has AppArmor active, but Podman reports no profile on them. Containment here rests on Landlock, seccomp, namespaces and dropped capabilities. Stage 03 should decide whether that is enough. No host setting was changed.
3. **The supervisor shares the host's network.** The worker could not reach the host through it, but the supervisor itself could in principle reach every service listening on this machine, node services included. The probe did not test a compromised supervisor.
4. **The driver has no upstream signature.** Each OpenShell update needs a new matched commit, build and hash. That is upkeep for Rikuri to own.

## 4. Not yet proven

- **Stage 03 (E5, T03.x, Test Strategy §8.2):** revocation, grant expiry, controller loss, DNS leakage, IPv6, detached descendants, resource exhaustion, credentials, tampering, recovery, supervisor compromise.
- **This run:** the baseline JSON was not reviewed, only its count; control-plane egress was not inspected, only telemetry turned off; the evidence here is transcribed from pasted output.
- **Rikuri actually running as `rikuri`.** `rikurid` is not installed yet, and no `ollama` process was running at the check. Verify the account at launch (S03.11).
- **Automation.** The [September receipt](../security/evidence/2026-09-28-openshell-v0.1.2/README.md) asked S00.13 for a repeatable probe. The runbook repeats it with pinned hashes, but by hand; no automated runner exists. Stage 03 needs one for its requalification runs.
- **Any other version.** A change to the kernel, Podman, the driver, OpenShell or the policy needs requalification at the tier the Engineering Standard sets.

## 5. Runbook corrections

- `openshell sandbox create` and `exec` now read from `/dev/null`, so they cannot swallow commands pasted after them.
- The steps say which window each part belongs in, after one block went into the wrong account (harmless).
- The container settings check is part of step 5d.

## 6. Close-out

- Local: links, `git diff --check`. Full gate: on the PR. Rollback: revert the PR.
- On the reference machine: the gateway is meant to be off (the owner was given the command; its output was not seen). Podman, `rikuri-sbx`, the OpenShell files and the evidence stay for Stage 03.
- Closing Stage 00 is the owner's decision.
