# Stage Gate Record — Foundation-0 Stage 00: Bootstrap + Kernel

| Field | Value |
|---|---|
| Project | Rikuri Pi Foundation-0 |
| Stage | 00 — Bootstrap + Kernel |
| Owner | Henry Chen (product owner); stage implementer per Build Record |
| Planned start | 2026-10-01 |
| Planned exit | mid-November 2026 (estimate; dates never close a gate) |
| Status | IN PROGRESS (since 2026-10-05) |
| Architecture version | v1.7 with ADR 0000 addenda through September 28, 2026 |

The live checklist, item wording and acceptance tests are in the [Stage Plan, Stage 00](../../../doc/Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md#stage-00--bootstrap--kernel). This record does not copy them. It tracks status, Build Records, blockers and evidence against those item IDs.

## Reference installation (owner decision, 2026-09-28)

- **Machine:** the owner's current development machine. It also runs the owner's Bitcoin node containers on a rootful Docker engine; Rikuri-PI's sandbox controller uses a dedicated account or a rootless engine (S00.13) and never that engine.
- **On 2026-09-28:** Ubuntu 24.04.5 LTS; running kernel (`uname -r`) 6.8.0-138-generic. Kernel 6.8.0-142 is installed and takes effect at the next reboot.
- **Principle:** the reference runs the newest stable Ubuntu LTS with that release's standard (GA) kernel. No hardware-enablement (HWE), OEM or mainline kernels. Unless the owner decides otherwise, kernel series changes happen only when the reference adopts a new LTS.
- **Before S00.13:** upgrade to Ubuntu 26.04 LTS with its standard 7.0 kernel through Ubuntu's supported upgrade path (owner action, a node maintenance event outside this repository). S00.13 runs on it; it is admission evidence, not qualification.
- **Upgrade path status (2026-09-28):** not yet offered. `do-release-upgrade -c` reports no new LTS, and Ubuntu's `meta-release-lts` lists `resolute` 26.04.1 LTS with `Supported: 0`. S00.01–S00.12 do not depend on it. If it is still unavailable when S00.13 is due, the owner chooses between waiting, a fresh 26.04 install, or running S00.13 on 24.04 as provisional admission evidence that the 26.04 move then repeats. Record the choice here.
- **Full qualification:** E5/T03.x/Test Strategy §8.2 runs once at Stage 03 on 26.04's 7.0 kernel. Afterwards, kernel security patches in the 7.0 series use the automated tier-1 rerun; everything else follows the Engineering Standard's [two-tier rule](../../../doc/Rikuri_Pi_Engineering_Standard_v1.2.md#security-assurance-and-upstream-maintenance).
- **Next LTS:** move to the next LTS (expected 28.04) once its first point release is out and Ubuntu enables LTS upgrades. That move is a planned tier-2 full requalification, scheduled between stages, never inside Stage 03.
- **Not planned:** the 26.04 HWE kernels (which roll to newer series, possibly 7.3 from 26.10, about every six months until the final one). Moving to one is a deliberate owner decision and a tier-2 requalification ([ADR 0000 addendum](../../../doc/Rikuri_Pi_ADR_0000_Foundation0_Scope_Reconciliation.md#september-28-2026--reference-installation-and-requalification-tiers)).
- [x] Upgrade done — evidence (`/etc/os-release`, `uname -r`): 2026-10-05, `Ubuntu 26.04.1 LTS`, running kernel `7.0.0-38-generic`, `linux-generic` 7.0.0-38.38 (GA). [Kickoff Build Record](../../build-records/2026-10-05-stage-00-kickoff.md#reference-installation). S00.13 ran on `7.0.0-48-generic`. Its account check passed 2026-12-25: the owner account is in `docker` and `lxd`, so Rikuri gets its own account, `rikuri` ([record](../../build-records/2026-12-25-s00-13-admission-result.md)).

## Goal

`rikurid` survives kill -9 at every kernel transaction point with rollback or deterministic recovery and no duplicate effects, CI provably blocks bad work and planted secrets, and the two early feasibility questions are answered with recorded evidence: whether Pi can be driven headlessly and contained (E2), and whether the pinned Ubuntu execution backend can be admitted without weakening the host (S00.13).

## Required deliverables

Build items S00.01–S00.13 as worded in the Stage Plan. S00.12 (E2) includes the harness-placement decision; S00.13 includes the approval-channel and host-privilege checks ([ADR 0000, September 28 review follow-ups](../../../doc/Rikuri_Pi_ADR_0000_Foundation0_Scope_Reconciliation.md#september-28-2026--option-c-review-follow-ups-and-foundation-0-credential-scope)).

## Required acceptance / demonstrations

- [x] T00.01–T00.12 green with linked evidence — evidence: one row per test in [Evidence](#evidence) below; reconciled 2026-12-22 ([wrap-up record](../../build-records/2026-12-22-stage-00-wrap-up.md)). T00.12's "deletion-governed" part stays only partly proven until forget exists (Stage 01).
- [x] Owner demo: run `init`, create a sample task, see the same state after a forced restart, and see a deliberately broken change fail CI — evidence: the owner ran `scripts/demo/stage-00.sh` on the reference machine on 2026-12-23, `DEMO PASS` ([output](../../build-records/evidence/2026-12-23-stage-00-demo/output.txt)). The paste does not show the commit; its schema list matches `main` from `6abe600` (PR #112) on. Part 2 is the gate's test step run locally; the CI half is the October 6 drill (https://github.com/rikuripi/Rikuri-PI/actions/runs/37548496990), where the red check blocked the merge.
- [x] Receipt format agreed with the owner before the first build change (Stage Plan next actions) — evidence: owner decision 2026-10-05, [kickoff Build Record](../../build-records/2026-10-05-stage-00-kickoff.md#owner-decisions-2026-10-05-in-session); format in [Receipt](#receipt) below.

## Required engineering gates

- [x] All stage modules wired through real call paths / vertical slice (CLI → kernel → repository → ledger): the runtime crates through T00.09 and the smoke (2026-10-08, evidence below), and `rikuri-testkit` through the 12 suites that use it (S00.08, PR #24, [run 37974583233](https://github.com/rikuripi/Rikuri-PI/actions/runs/37974583233); `main` [run 38006747795](https://github.com/rikuripi/Rikuri-PI/actions/runs/38006747795), Ubuntu and macOS). 2026-10-09.
- [x] Failure/security/health integration evidence linked. Failure: T00.06, T00.07 and the refused planted writes of [E1](../../build-records/2026-10-09-s00-11-e1-tse-spike.md) and [M1](../../build-records/2026-12-20-e1-m1-post-check-tripwire.md). Security: T00.02, and the owner-only file and append-only history defects fixed in the [defect record](../../build-records/2026-10-08-storage-ledger-verifier-defects.md). Health: T00.08 (duplicate effect reported, writes quarantined) and T00.10. This covers the kernel only; sandbox security is S00.13 and Stage 03. 2026-12-22.
- [x] Any deferral has reordered downstream checklist entries: `FakeModelAdapter` is in S02.07, `FakeTool` in S04.01, the E2 no-Pi-types item in S04.02; the guard fix-lock row below waits for this gate to close and has no Stage Plan item. 2026-12-22.
- [x] Bootstrap gate and W1 gate green on the live gate board. W1: COMPLETE for the Stage 00 points 2026-10-09 ([run 37885121628](https://github.com/rikuripi/Rikuri-PI/actions/runs/37885121628)); Bootstrap: COMPLETE 2026-12-22 from the T00.01–T00.03 evidence below.
- [x] E1 and E2 outcomes and the S00.13 admission probe recorded, each with a Build Record and probe output. E1: recorded 2026-10-13 (S00.11 below; Stage Plan experiment register). E2: accepted 2026-12-22 ([run 50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771); [ADR 0016 clarification](../../architecture/adr/0016-e2-pi-inside-envelope.md#december-22-clarification--e2-acceptance-owner-option-a)). S00.13: recorded 2026-12-25 ([record](../../build-records/2026-12-25-s00-13-admission-result.md), [probe output](../../build-records/evidence/2026-12-25-s00-13-admission/README.md)).
- [x] Current platform-neutral macOS core suite green: [run 51373261717](https://github.com/rikuripi/Rikuri-PI/actions/runs/51373261717) on `main` at `c4463bc` (2026-12-23), on the owner's Mac: build, unit and contract tests, and the crash matrix (9 passed). It covers the December 20 kernel changes (PR #87, #88), which were unproven on macOS until the Mac came back online. Re-check at exit.
- [x] Module Contracts for domain, storage, ledger and testkit: each crate's `README.md` (Template C), with `rikuri-api`, `rikurid` and `rikuri`; the gate's contract step checks all 7 (`CONTRACT checked 7 crate(s)` in [run 37974583233](https://github.com/rikuripi/Rikuri-PI/actions/runs/37974583233)). 2026-10-09.
- [x] ADR 0001–0004 accepted. ADR 0001 accepted 2026-10-07; 0002 and 0003 accepted 2026-10-08; 0004 accepted as written 2026-12-20 ([record](../../build-records/2026-12-20-adr-0004-acceptance.md)).
- [x] Required Build Records complete. S00.13: [result](../../build-records/2026-12-25-s00-13-admission-result.md), 2026-12-25. The [E2 daemon fixture record](../../build-records/2026-12-04-e2-daemon-fixture-preparation.md#owner-decision-2026-12-22) was closed by the owner on 2026-12-22 with its missing mutation run noted as a known gap.
- [x] Required CI/full-gate green; smoke/running-system probe passed: [run 50978057114](https://github.com/rikuripi/Rikuri-PI/actions/runs/50978057114) on PR #97, now `main` at `0b503d0` (`RESULT: PASS (15 steps)`, `SMOKE PASS`), 2026-12-22. Re-check at exit.
- [x] Relevant contract/property/replay/security suites green: the `test`, `crash-matrix`, `guard`, `secrets` and `dependencies` steps of the same run. Re-check at exit.
- [x] Documentation/help current; ADRs current; Module Contracts current. 2026-12-22: README status, ledger contract boxes and threat-model evidence brought up to date; ADR 0001–0005 and 0016 carry their accepted status; the gate checks all 7 contracts. Re-check at exit.
- [x] Threat/control/test traceability current where applicable. The rows Stage 00 can evidence are linked in the [threat model, §6](../../security/THREAT_MODEL.md#6-current-evidence-and-limits); the backend-approval, container-engine and backend-assurance rows have their S00.13 admission evidence since 2026-12-25, and their Stage 03 tests remain. Re-check at exit.
- [ ] Scrap Sweep/clean-tree review complete. The gate's `scrap` step passes in CI. Left for exit: the owner's decision on merged branches and on the E2 spike code.
- [x] No unexplained skipped tests or unowned debt increase: ratchet baseline is 0 ignored tests, 0 lint suppressions, 0 TODO markers; known debt is listed with an owner under Follow-ups and Skipped / Deferred. Re-check at exit.

## Progress

- [x] Kickoff: owner decisions, reference installation evidence — [Build Record](../../build-records/2026-10-05-stage-00-kickoff.md)
- [x] S00.01–S00.03 bootstrap: workspace, full gate, CI, secret scan, ratchet, hooks — [Build Record](../../build-records/2026-10-05-s00-bootstrap-ci-quality-gates.md). T00.01 red/green, T00.02, T00.03 (Ubuntu), T00.11 Pass; T00.01 "blocks" Pass (2026-10-06, drill PR #10, after protection was enabled); `smoke.sh` came with S00.07; macOS half of T00.03 now runs on the owner's Mac as a self-hosted runner ([owner decision 2026-10-06](../../build-records/2026-10-06-macos-self-hosted-runner.md)): Pass — first green run on `main`, run 37567919632 at `e2a7d53` (24 unit + 4 property tests), after the first attempt (run 37564819464) failed and was fixed in PR #11. COMPLETE: `smoke.sh` arrived with S00.07 (T00.10); closed out 2026-12-22.
- [x] PR #7 review defects (merge-commit secrets, lint opt-in, contract headings, ratchet, allowlist, `AnyId` deserialization, bounded errors) — [Build Record](../../build-records/2026-10-05-s00-gate-review-fixes.md). Fixed with regression tests committed first; CI run 37401144525 green (13 steps). Re-verified: the second review found more in the same classes (next line); the whole of PR #7 was verified at `e42901a` on 2026-10-06, PASS.
- [x] Second PR #7 review defects (lint policy for every workspace member, lint-capping build flags, wrapped suppressions, force-added ignored files, a redaction check that could not fail) — [Build Record](../../build-records/2026-10-05-s00-gate-review-fixes-2.md). Regression tests committed first (fixtures corrected with owner approval), then three verifier rounds that found more bypasses and false positives, each closed tests-first. Owner threat model: the gate is a tripwire for accidental or careless weakening; accepted gaps are listed in the record. Fix `5e8148a`; CI run 37414127507 green (13 steps).
- [x] S00.04 `rikuri-domain` — [Build Record](../../build-records/2026-10-05-s00-04-rikuri-domain.md). Built and tested; complete since PR #20 (2026-10-08), when `rikurid` became its real caller (S00.05–S00.07). ADR 0001 Accepted 2026-10-07.
- [x] S00.05 `rikuri-storage` — [Build Record](../../build-records/2026-10-05-s00-05-rikuri-storage.md). T00.04 contract suite, migration tests and property test pass; five mutants each fail a test. Replayed onto `main` 2026-10-08, full gate PASS (13 steps). Complete since PR #20 (2026-10-08), when `rikurid` began writing through it (S00.07); ADR 0002 Accepted 2026-10-08. The first independent verification (2026-10-08) found the owner-only and all-or-nothing-upgrade claims false; fixed tests-first in the [defect record](../../build-records/2026-10-08-storage-ledger-verifier-defects.md).
- [x] S00.06 `rikuri-ledger` — [Build Record](../../build-records/2026-10-05-s00-06-rikuri-ledger.md). T00.05 contract suite (9 tests including the property at first, 13 after the 2026-10-08 defect fixes) passes; five mutants each fail a test. Same replay and gate. `rikurid` appends through it (S00.07, merged). T00.06, T00.07, T00.08 and T00.12 pass ([crash matrix record](../../build-records/2026-10-08-stage-00-crash-matrix.md)), CI [run 37885121628](https://github.com/rikuripi/Rikuri-PI/actions/runs/37885121628) on PR #21. COMPLETE 2026-10-09. ADR 0003 Accepted 2026-10-08. The same verification found `INSERT OR REPLACE` rewriting history; fixed in the same [defect record](../../build-records/2026-10-08-storage-ledger-verifier-defects.md).
- [x] S00.07 `rikurid`, `rikuri` CLI and `rikuri-api` — [Build Record](../../build-records/2026-10-08-s00-07-rikurid.md). Written 2026-10-05, committed 2026-10-08 with its Module Contracts. First run found `state.show` deadlocking the daemon (a re-entered store lock) and an unchecked socket directory; both fixed tests-first. The real path works through the CLI and socket (init, task create, replay, conflict, `state.show`, `ledger.tail`, `system.health`). The first independent verification (FAIL) found health reporting a healthy store while writes failed and `bind` deleting a non-socket file; both fixed tests-first with the smaller items, plus the owner's read-only quarantine and a gate pass over the `crash-injection` feature. Round 3 verification: no Important findings; round 4 PASS on T00.09 (CLI and in-process adapters byte-identical) and T00.10 (`smoke.sh`, a gate step). Merged in PR #20 (`aef4094`) on 2026-10-08; CI green on the PR and on `main` (run 37864086595, macOS included). COMPLETE; S00.04 and S00.05 complete with it (real caller and end-to-end trace). ADR 0004 Proposed.
- [x] S00.08 `rikuri-testkit` — [Build Record](../../build-records/2026-10-09-s00-08-rikuri-testkit.md). `FixtureClock`, `FixtureIds` (passes ADR 0001's ID properties), `CrashInjector`; the crash-point vocabulary moved to `rikuri-domain` (owner decision); the storage, ledger, `rikurid` and CLI suites use the kit instead of their own fixtures; crate policy refuses it as a runtime or build dependency. Verifier PASS. Merged in PR #24 (`48bb7ee`) on 2026-10-09; CI [run 37974583233](https://github.com/rikuripi/Rikuri-PI/actions/runs/37974583233) (PR) and [run 38006747795](https://github.com/rikuripi/Rikuri-PI/actions/runs/38006747795) (`main`, Ubuntu and macOS). COMPLETE. `FakeModelAdapter` and `FakeTool` resequenced (below).
- [x] S00.09 Module Contracts for the four library crates the stage plan names (domain, storage, ledger, testkit), each Template C and checked by the gate (7 crates with `rikuri-api`, `rikurid`, `rikuri`), [run 38006747795](https://github.com/rikuripi/Rikuri-PI/actions/runs/38006747795). 2026-10-09.
- [x] S00.11 E1 spike — [Build Record](../../build-records/2026-10-09-s00-11-e1-tse-spike.md), [ADR 0005](../../architecture/adr/0005-e1-transactional-state-evolution-for-kernel-transactions.md) (accepted 2026-10-09, clarified 2026-10-10). Outcome: one SQLite transaction per kernel command plus a pre-commit check of what the command wrote; explicit candidate/promotion dropped for kernel transactions and kept for multi-store changes. Thirty planted wrong candidates are refused before the commit, with no false refusals across the `rikurid` and CLI suites and the crash matrix. Seven verifier rounds; round 7 had no Critical or Important finding, which ends E1 by the owner's stop rule (2026-10-10). Merged in PR #28 (`2f076e0`) on 2026-10-11; CI [run 38150223421](https://github.com/rikuripi/Rikuri-PI/actions/runs/38150223421) (PR) and [run 38166524585](https://github.com/rikuripi/Rikuri-PI/actions/runs/38166524585) (`main`, Ubuntu and macOS). COMPLETE. Its verifier-round-7 gap M1 is owned debt below.

- [x] S00.10 ADR 0001–0004 — accepted; last one 2026-12-20 ([record](../../build-records/2026-12-20-adr-0004-acceptance.md)).
- [x] S00.13 admission probe — **candidate admitted 2026-12-25**: OpenShell 0.1.14 with rootless Podman 5.7.0 on the reference machine, default host protections on, run by the owner. Admission evidence only; it does not show that untrusted code can be contained (Stage 03). Four findings carry forward: automatic pending rules, no AppArmor profile on the containers, the supervisor's host network, and the unsigned self-built driver. [Result](../../build-records/2026-12-25-s00-13-admission-result.md), [version history](../../build-records/2026-12-25-s00-13-openshell-0-1-14.md).
- [x] S00.12 / E2 — **ACCEPTED 2026-12-22 (owner option A)**: [run 50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771) drove Pi inside the admitted profile with its model route served only by `rikurid-e2-fixture`; the no-Pi-types / Rust adapter item is moved to S04.02, not waived. [Acceptance record](../../build-records/2026-12-22-e2-acceptance.md), [ADR 0016 clarification](../../architecture/adr/0016-e2-pi-inside-envelope.md#december-22-clarification--e2-acceptance-owner-option-a). History follows.
  Earlier, **BLOCKED on the agent VPS, 2026-12-03**: the least-privilege namespace admission command was refused when writing `/proc/self/uid_map` (`Operation not permitted`). [Build Record](../../build-records/2026-12-03-s00-12-e2-pi-driveability.md), [raw host receipt](../../build-records/evidence/2026-12-03-s00-12-e2/host-admission.json). No Pi code was downloaded/run and no isolation bypass attempted. For that VPS attempt, Pi tool/result/cancellation and placement remained **Not yet proven**, not invalidated or complete. The subsequent owner-authorized hosted observation is recorded below; this VPS refusal was not retried or bypassed, and no reference-host access or privilege change is inferred.

## Blockers

- **S00.12/E2 hosted standalone observation passed; inside placement direction approved, acceptance open (2026-12-03):** after owner merge of [preparation PR #55](../../build-records/2026-12-03-e2-pi-standalone-preparation.md), the owner separately authorized one run. [Actual run and captured evidence](../../build-records/2026-12-03-e2-pi-standalone-run.md): **Pass**, exact profile admitted with 18 parent and 18 child checks; actual Pi tool/result/cancellation, idle/shutdown and controller cleanup checks passed in the 11-second hosted job. The five-event trace, four bounded host broker receipts and source hashes are preserved. This is a bounded driveability observation, not tamper-resistant measurement or full escape assurance. Inside-envelope placement direction is now owner-approved; production/reference-backend admission, S00.13 qualification, E2 closure and Stage 00 completion are not claimed. No further run is authorized. The [original hold](../../build-records/2026-12-03-e2-pi-runtime-preparation.md) and [artifact assessment](../../build-records/2026-12-03-pi-ws-reachability.md) remain historical evidence; Node/npm remains held and the VPS refusal is unchanged.

- **E2 placement direction (2026-12-03):** owner approved **Pi inside the admitted envelope**, with no provider credential and the intended model socket owned by `rikurid`; [ADR 0016 and acceptance matrix](../../architecture/adr/0016-e2-pi-inside-envelope.md), [decision record](../../build-records/2026-12-03-e2-inside-envelope-decision.md). Keep Pi as the substrate; do not investigate outside-envelope operation by default. The observed synthetic socket is not the production endpoint, and no Rust adapter or adversarial reference qualification was demonstrated. Literal S00.12 obligations are not waived or moved to claim green; E2/S00.12 and Stage 00 remain open. Repository adoption waits for owner merge; no further run or deployment is authorized.

- **E2 daemon-route run prepared (2026-12-20):** owner chose option A ("A and A", project chat): one more hosted run with Pi's model route served by `rikurid-e2-fixture` running as Pi's UID outside the container, then E2 acceptance with the Rust adapter / no-Pi-types item formally moved to S04.02, and a separate account for `rikurid`, Pi and model servers at S00.13. [Preparation record](../../build-records/2026-12-20-e2-daemon-route-preparation.md). Route tests pass locally with the real fixture; the hosted run waits for the owner's merge and dispatch. E2/S00.12 stays open until that run and the owner's acceptance.

- **E2 daemon-route run BLOCKED (2026-12-22):** the owner's one authorized run ([50961643588](https://github.com/rikuripi/Rikuri-PI/actions/runs/50961643588)) passed the fixture build and the route tests on the hosted runner, then the probe refused after 52.7 s with only a generic reason; cause unknown. Diagnostics so the next failure names its stage are in the [run record](../../build-records/2026-12-22-e2-daemon-route-run.md). A second run needs the owner's separate go. E2/S00.12 stays open.

- **E2 second run BLOCKED at endpoint start (2026-12-22):** [run 50964638864](https://github.com/rikuripi/Rikuri-PI/actions/runs/50964638864) reported `stage: endpoint_start`, `setpriv: failed to execute /run/e2pi-…/rikurid-e2-fixture: Permission denied`; Pi never started. Owner approved a follow-up task and one more run; [fix record](../../build-records/2026-12-22-e2-stage-location-fix.md).
- **E2 third run BLOCKED at admission (2026-12-22):** [run 50966603004](https://github.com/rikuripi/Rikuri-PI/actions/runs/50966603004) got past the endpoint start (PR #93 fix works), then reported `stage: admission`, "incomplete exact-profile admission". Cause from the code: `worker.py` and `probe.py` still check the old task id `S00.12-E2-standalone`; the controller sends `S00-12-E2-daemon-route`. Pi never started. A fix and another run need the owner; [fix record](../../build-records/2026-12-22-e2-stage-location-fix.md#5-close-out).
- **E2 task-id fix (2026-12-22):** owner approved a small task to make `worker.py` and `probe.py` expect the controller's task id, with a test that keeps them in step, and one more run; [task-id fix record](../../build-records/2026-12-22-e2-task-id-fix.md).
- **E2 daemon-route run PASSED (2026-12-22):** [run 50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771) at `d648d7c`: exact profile admitted (18 parent, 18 child checks), Pi ran tool, result, cancellation, abort and clean shutdown with its model route served only by `rikurid-e2-fixture` (0 provider calls, kernel not opened), cleanup verified. [Record](../../build-records/2026-12-22-e2-task-id-fix.md#5-close-out), [receipt](../../build-records/evidence/2026-12-22-e2-daemon-route/receipt.json). E2 acceptance (with the adapter item moved to S04.02, owner option A) is recorded separately; S00.13 and Stage 00 completion stay open.

- **E2-only daemon fixture preparation (2026-12-04):** owner approved a narrow first-party test exception; [record](../../build-records/2026-12-04-e2-daemon-fixture-preparation.md). The feature-gated `rikurid-e2-fixture` sibling executable has a separate owner-only model socket, fixed grant and typed neutral Rust reply boundary. Normal daemon startup and the canonical kernel socket are unchanged. Local process/socket tests are fixture evidence only: Pi routing, UID-65532 connectivity, production policy/budget and the Stage 04 type contract are not proven. No new hosted run or E2/S00.12 completion is authorized.

- E2 hosted-runner smoke prerequisite, 2026-12-03: the owner merged the [manual workflow preparation](../../build-records/2026-12-03-e2-github-runner.md) as PR #51 and separately authorized one dispatch. [Actual run and captured receipt](../../build-records/2026-12-03-e2-runner-admission-result.md): **Pass**, 15 parent and 15 child checks on the pinned Python image. The refused VPS operation was not retried. This admits only that smoke profile, not a different Node/Pi runtime; actual Pi-profile admission, driveability/E2 completion, reference installation and S00.13 remain **Not yet proven**.

- ~~**Branch protection on `main` (S00.01, Bootstrap gate, T00.01 "blocks").**~~ RESOLVED 2026-10-06: the owner upgraded `rikuripi` to GitHub Pro and created ruleset 24616501 "Protect main" (PR required, no approvals, required check `Full gate (Ubuntu)` on an up-to-date branch, no force-push or deletion, no bypass). T00.01 "blocks" Pass ([Build Record](../../build-records/2026-10-05-s00-bootstrap-ci-quality-gates.md#t0001-blocks-2026-10-06-after-the-owner-enabled-protection)). Kernel code may now merge to `main` once CI and the `verifier` are green (kickoff decision).

## Follow-ups from the pre-merge verification of PR #7 (2026-10-06)

Found by the `verifier` subagent at `e42901a` (verdict PASS, none blocks the merge). Owner of each: Henry Chen.

- ~~**`Provenance` trusts its own `origin` field**~~ RESOLVED 2026-10-07 ([record](../../build-records/2026-10-07-provenance-loaded-authority.md)): a loaded `Provenance` always carries `none`. Was: stored `user_live` JSON yields `CurrentUser` authority. Must be resolved before S00.05/S00.06 merge to `main`; storage and the ledger must not load `Provenance` from untrusted bytes until then. Tracked as a deferral in the [S00.04 record](../../build-records/2026-10-05-s00-04-rikuri-domain.md#skipped--deferred--resequenced).
- ~~**Pre-commit hook skips its checks on a large staged change.**~~ RESOLVED 2026-10-07 ([record](../../build-records/2026-10-07-pre-commit-sigpipe.md)): git selects the staged Rust paths with a pathspec, immune to git's pathspec variables; regression test `pre-commit-large-change.sh`. Was: `pipefail` with `grep -q` let `git diff` die of SIGPIPE and the checks were skipped without a message.
- ~~**T00.03 (Ubuntu) re-run from the current README**~~ RESOLVED 2026-10-07: Pass at `3577d3e`, 13 steps ([evidence](../../build-records/2026-10-05-s00-bootstrap-ci-quality-gates.md#t0003-re-run-from-the-current-readme-2026-10-07)). Was: install commands changed in `ea109b0`; the gate is now 13 steps.
- ~~**`claude-guard.yml`**~~ RESOLVED 2026-10-07 ([record](../../build-records/2026-10-07-guard-workflow-pins.md)): actions pinned by SHA, `permissions: contents: read`, comment corrected. Was: pinned by tag, no `permissions:` block, stale comment.
- **Flaky shared guard test** (2026-10-07): `test_guard.GuardRound2.test_round5_many_cds_and_searches_stay_fast` asserts a 4.0 s wall-clock limit and took 4.13 s on GitHub's runner, turning `main` red at `2b42f61` (run 37571810017); a re-run of the same commit passed. Owner: Henry Chen. Fix in rikurinode's shared `test_guard.py` (for example, time a fixture directory rather than `/usr/share`, or assert on work done rather than seconds) and copy it unchanged to every full-tier repository, per the owner's rule; until then a red `guard` step that names this test is re-run once and recorded, never skipped.
- Smaller, with the next `rikuri-domain` change: an overflowing ID (`8ZZZ…`) gets the message "not in canonical form"; proptest uses a random seed per run; `IdError` has public `String` fields (as `UnknownVariant`). *2026-10-08: the storage/ledger defect change touched `rikuri-domain` only to make `bounded` public; these three stay open and move to S00.07, together with that record's deferrals: `Tx` raw transaction control, store health counting domain refusals as failures (done 2026-10-08 in S00.07: `StoreFailure`), `insert` mapping every constraint violation to `AlreadyExists`, the missing ADR 0004 file (done 2026-10-08: it arrived with S00.07, Proposed) ([record](../../build-records/2026-10-08-storage-ledger-verifier-defects.md#skipped--deferred--resequenced)).*
- Owner housekeeping (decisions 2026-10-07): stale fix-lock `14531436-…` released; ADR 0001 accepted; the `stage-00/kernel` worktree (3 unpushed commits; uncommitted: 15 new files, 2,403 lines, of which 2,264 are Rust, plus `Cargo.toml`/`Cargo.lock` changes) moved out of `/tmp` to `/home/junc/Rikuri-PI-worktrees/stage-00-kernel`, nothing committed or changed (copy verified identical, `target/` left behind, `git worktree repair`). Still open: deleting the merged and drill branches on GitHub, which the guard reserves for the owner to run by hand.

## Skipped / Deferred

| Item | Disposition | Reason | Dependency impact | Owner | New stage/ordinal | Reactivation / acceptance condition |
|---|---|---|---|---|---|---|
| S00.08 `FakeModelAdapter`, `FakeTool` | RESEQUENCED | Stage 00 has no `ModelAdapter` (S02.07) or `Tool` (S04.01) interface; a fake of a missing interface would be scaffolding without a real caller (AGENTS.md) | None for Stage 00 gates (no Stage 00 test uses a model or tool). S02.07/T02.13 and S04.01/T04.10 already require fake and live paths to share kernel code; the fakes now ship with them | Henry Chen (decided 2026-10-05) | `FakeModelAdapter` → S02.07; `FakeTool` → S04.01 | Each fake passes the same contract suite as the live implementation of its interface |
| ~~E1 M1: a write outside the pre-commit check's window is not validated (a replay answered from a stored record returns before the check; nothing guards a write placed after it)~~ **Closed in review, 2026-12-20:** the kernel seals both places; six planted writes refused, `a_replay_reports_no_write` replays every command ([record](../../build-records/2026-12-20-e1-m1-post-check-tripwire.md)); merged in PR #87 (`6d2ff09`), CI [run 50685558772](https://github.com/rikuripi/Rikuri-PI/actions/runs/50685558772) | Owned debt (owner's stop rule, 2026-10-10) | Today's code writes in neither place, and the natural forms of the mistake fail existing tests ([E1 record](../../build-records/2026-10-09-s00-11-e1-tse-spike.md#skipped--deferred--resequenced)) | A replay-path or post-check defect touching an object's content would be promoted, then caught by the consistency replay | Henry Chen | Stage 00 hardening, before this gate closes | A tripwire refuses the command if anything is written, appended or recorded after the check, and `a_replay_reports_no_write` covers every command |
| Guard fix-lock coverage of Rust test forms this repository does not use (multi-line `cfg(test)` markers, `#![cfg(test)]` files, out-of-line `mod tests;`, multi-line attributes), a linear-time `inline_tests` rule, and blocking when the hook fails or times out | Frozen at `main` (owner, 2026-10-13: "Freeze at main now") | `main`'s rule (PR #31) covers every test form in the repository on 2026-10-13: 13 files with inline tests, all single-line `#[cfg(test)]`, and 23 files under `tests/`. The fix-lock is off by default until this gate closes. Five chained guard follow-ups had displaced Stage 00 work | None for Stage 00 items. While a lock is held, the uncovered forms are unguarded and a crafted edit can outlast the hook's time limit | Henry Chen | When this gate closes and the fix-lock becomes the default again | The parked work lands in both repositories together: closed PRs #33 and #34, branches `fix/guard-rust-test-layouts-sync`, `claude/awesome-brattain-7939fe` and `claude/brave-jang-a82f4e` here and `fix/guard-rust-test-layouts` in rikuripi/rikurinode, and the multi-line attribute work its session left (stopped mid-turn 2026-10-13); shared guard files identical (`cmp`) and guard tests green. Earlier if a file here uses an uncovered form |

## Evidence

| Claim | Evidence |
|---|---|
| T00.01 planted failing test turns CI red; removed → green | Red: run 37397240985 (`RESULT: FAIL (test)`). Green: run 37399044114 (`RESULT: PASS (12 steps)`). [Build Record](../../build-records/2026-10-05-s00-bootstrap-ci-quality-gates.md#evidence-log). Blocking a merge: Pass, 2026-10-06 — drill PR #10 red (run 37548496990) → GitHub `mergeStateStatus` BLOCKED; test removed (run 37548667310) → CLEAN; closed unmerged |
| T00.02 planted key blocks CI without printing it | Run 37397273842 (`RESULT: FAIL (secrets)`); 0 of 3 key-body canaries in the 534-line log, 3 of 3 in the planted file. [Build Record](../../build-records/2026-10-05-s00-bootstrap-ci-quality-gates.md#evidence-log) |
| T00.03 clean Ubuntu checkout runs the full gate from README alone | Fresh clone, empty HOME, README commands verbatim → `RESULT: PASS (11 steps)` (before the self-test step was added); re-run from the current README at `3577d3e`, 2026-10-07 → `RESULT: PASS (13 steps)`. macOS half: Pass, 2026-10-07 — the core suite on `main` on the owner's Mac (run 37567919632, [runner record](../../build-records/2026-10-06-macos-self-hosted-runner.md)) |
| T00.04 repository contract suite | `crates/rikuri-storage/tests/repository_contract.rs`, `migrations.rs`, `files.rs` and successors green on `main` (run 37864086595). [S00.05 record](../../build-records/2026-10-05-s00-05-rikuri-storage.md), [defect record](../../build-records/2026-10-08-storage-ledger-verifier-defects.md) |
| T00.05 ledger contract suite | `crates/rikuri-ledger/tests/ledger_contract.rs` green on `main` (run 37864086595). [S00.06 record](../../build-records/2026-10-05-s00-06-rikuri-ledger.md) |
| T00.09 CLI → kernel → repository → ledger; CLI and in-process adapters identical | `apps/rikuri-cli/tests/t00_09_cli_matches_in_process.rs`: 19 steps byte-identical, exit codes equal; fails against mutants. CI run 37863769664 (PR #20) and 37864086595 (`main`). [S00.07 record](../../build-records/2026-10-08-s00-07-rikurid.md) |
| T00.10 smoke checks content | `scripts/quality/smoke.sh` gate step: `SMOKE PASS: init, task create, state.show content, ledger and log without content, health, restart` in CI run 37863769664; self-test catches five bad cases. [S00.07 record](../../build-records/2026-10-08-s00-07-rikurid.md) |
| T00.06 no duplicate effect (property) | `apps/rikurid/tests/t00_06_no_duplicate_effects.rs`: 64 random sequences with in-process crashes, retries and duplicate deliveries; every point of every consequential command including `system.init`; the twin fails with idempotency off; 4 mutants caught. CI: [run 37885121628](https://github.com/rikuripi/Rikuri-PI/actions/runs/37885121628) on PR #21 at `c0bd3be`, 2026-10-09. [Crash matrix record](../../build-records/2026-10-08-stage-00-crash-matrix.md) |
| T00.07 crash matrix points 1, 2, 3, 6 (W1) | `apps/rikurid/tests/crash_matrix.rs`, gate step `crash-matrix`: real daemon SIGKILLed at each point of every consequential command, `system.init` through `task.complete` (20 cells); no change or the whole change, clean replay, one effect after the retry. Points 3 and 6 coincide in the kernel today (recorded limitation). CI: [run 37885121628](https://github.com/rikuripi/Rikuri-PI/actions/runs/37885121628) on PR #21 at `c0bd3be` (`GATE crash-matrix: PASS`, 6 passed, `RESULT: PASS (15 steps)`), 2026-10-09. [Crash matrix record](../../build-records/2026-10-08-stage-00-crash-matrix.md) macOS: [run 37899229122](https://github.com/rikuripi/Rikuri-PI/actions/runs/37899229122) on `main` after PR #21 (crash matrix 6 passed). Placement: each point's progress checked in process and in every real-process cell, [run 37957881673](https://github.com/rikuripi/Rikuri-PI/actions/runs/37957881673) on PR #22 ([placement record](../../build-records/2026-10-09-w1-crash-point-placement.md)). |
| T00.08 idempotency off → W1 fails | Same file: the retry duplicates the create; `system.health` reports "duplicate effect" and quarantines writes; a restarted daemon warns and refuses writes. Of the 8 real-process mutants, T00.08 itself catches the three that switch idempotency handling or the oracle off (and a non-stopping crash point only intermittently); T00.07 and T00.12 catch the rest. CI: [run 37885121628](https://github.com/rikuripi/Rikuri-PI/actions/runs/37885121628) on PR #21, 2026-10-09 |
| T00.12 stable IDs and links across crash and replay | Same file: response IDs resolve to typed ledger events in every cell, the owner and project match `system.initialized`, run links and four kinds of outcome/verification match the ledger, the title stays out of the ledger, missing task and run references refused without an effect. "Deletion-governed" is only partly proven until forget exists (recorded). CI: [run 37885121628](https://github.com/rikuripi/Rikuri-PI/actions/runs/37885121628) on PR #21, 2026-10-09 |
| T00.11 Module Contract check | Passes intact; fails on a renamed required section and on a missing contract (scratch clone). [Build Record](../../build-records/2026-10-05-s00-bootstrap-ci-quality-gates.md#evidence-log) |

## Receipt

Format adopted by the owner on 2026-10-05. Filled in when the stage demo can run; until then every claim is Not yet proven.

```text
Stage 00 receipt — Bootstrap + Kernel      <date>
Verdict: <COMPLETE | NOT COMPLETE>  (<n> Pass · <n> Fail · <n> Not yet proven)

Try it (≈3 min):  scripts/demo/stage-00.sh
  You should see: init → sample task → rikurid killed → same task state
  after restart → a planted bad change failing CI.

What you can check            Result          Proof (test · date · link)
Task survives forced restart  <result>        T00.07 crash matrix + replay IDs · <date> · <link>
CLI → store → ledger is real  <result>        T00.09 trace · <date> · <link>
Broken change is blocked      <result>        T00.01 red-test run · <date> · <link>
Planted key blocked, unshown  <result>        T00.02 · <date> · <link>
Core checks pass on macOS     <result>        T00.03 macOS job on main · <date> · <link>
Pi driveable headlessly       <result>        E2 · <date> · <link>
Sandbox backend admissible    <result>        S00.13 · <date> · <link>

Limitations: <what is not covered>
Your decision: <the next owner decision>
Reproduce one claim: <one command>
```

Issued 2026-12-23, after the owner's demo run. It is an interim receipt: Stage 00 stays open until S00.13 has a result, and the receipt is then reissued.

```text
Stage 00 receipt — Bootstrap + Kernel      2026-12-23
Verdict: NOT COMPLETE  (6 Pass · 0 Fail · 1 Not yet proven)

Try it (≈3 min):  scripts/demo/stage-00.sh
  Owner ran it on the reference machine, 2026-12-23: DEMO PASS.

What you can check            Result          Proof (test · date · link)
Task survives forced restart  Pass            T00.07 crash matrix · 2026-12-23 · run 51507441205
CLI → store → ledger is real  Pass            T00.09 trace · 2026-12-23 · run 51507441205
Broken change is blocked      Pass            T00.01 red-test run · 2026-10-06 · run 37548496990
Planted key blocked, unshown  Pass            T00.02 · 2026-10-05 · run 37397273842
Core checks pass on macOS     Pass            T00.03 macOS job on main · 2026-12-23 · run 51507441205
Pi driveable headlessly       Pass            E2 · 2026-12-22 · run 50975041771
Sandbox backend admissible    Not yet proven  S00.13 · paused 2026-12-22 · no result yet

Limitations: nothing here shows that untrusted code can be contained; that is
  S00.13 and Stage 03. Crash points 4, 5, 7 and 8 come with their systems. Pi
  was driven through a test endpoint, not the production one (Stage 04).
Your decision: none now. When S00.13 has a result: close Stage 00 or not.
Reproduce one claim: scripts/demo/stage-00.sh
```

Runs, all on `main` or a drill branch: [51507441205](https://github.com/rikuripi/Rikuri-PI/actions/runs/51507441205) (`c26e929`, Ubuntu and macOS), [37548496990](https://github.com/rikuripi/Rikuri-PI/actions/runs/37548496990), [37397273842](https://github.com/rikuripi/Rikuri-PI/actions/runs/37397273842), [50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771).

Reissued 2026-12-25, after S00.13. The tests above were not re-run for it; the exit re-checks still apply.

```text
Stage 00 receipt — Bootstrap + Kernel      2026-12-25
Verdict: NOT COMPLETE  (7 Pass · 0 Fail · 0 Not yet proven; exit items open)

Try it (≈3 min):  scripts/demo/stage-00.sh
  Owner ran it on the reference machine, 2026-12-23: DEMO PASS.

What you can check            Result          Proof (test · date · link)
Task survives forced restart  Pass            T00.07 crash matrix · 2026-12-23 · run 51507441205
CLI → store → ledger is real  Pass            T00.09 trace · 2026-12-23 · run 51507441205
Broken change is blocked      Pass            T00.01 red-test run · 2026-10-06 · run 37548496990
Planted key blocked, unshown  Pass            T00.02 · 2026-10-05 · run 37397273842
Core checks pass on macOS     Pass            T00.03 macOS job on main · 2026-12-23 · run 51507441205
Pi driveable headlessly       Pass            E2 · 2026-12-22 · run 50975041771
Sandbox backend admissible    Pass            S00.13 · 2026-12-25 · result record (linked below)

Limitations: admission is not containment. Revocation, DNS, IPv6, resource
  exhaustion, controller loss and more are Stage 03. Crash points 4, 5, 7 and 8
  come with their systems. Pi was driven through a test endpoint.
Your decision: what to do with merged branches and the E2 spike code, then
  whether to close Stage 00.
Reproduce one claim: scripts/demo/stage-00.sh
```

S00.13: [result record](../../build-records/2026-12-25-s00-13-admission-result.md). Other runs: as listed above.

## Exit decision

- [ ] Every required item above is satisfied or explicitly dispositioned.
- [ ] Stage owner marks COMPLETE only after acceptance evidence exists.
- [ ] Next stage may start.
