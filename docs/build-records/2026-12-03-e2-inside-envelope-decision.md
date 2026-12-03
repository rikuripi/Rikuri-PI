# Build Record — E2 inside-envelope placement decision

| Field | Value |
| --- | --- |
| Date | 2026-12-03 |
| Branch / base | `docs/e2-inside-envelope-decision` / `7e81abfdbfe43b3eb2fe09b4f2bc6df036f29cf5` |
| Stage / item | Foundation-0 Stage 00 / S00.12 E2, placement ADR and acceptance assessment |
| Risk / status | High-risk architecture documentation / DONE; awaiting owner merge |

## 1. Plan — Task Contract

1. **Outcome:** Record the owner's inside-envelope Pi placement choice and a cited assessment distinguishing measured E2 feasibility from remaining acceptance and production qualification.
2. **Scope:** New ADR 0016 and this record; narrow references in `doc/README.md`, Architecture §13.1, the Stage Plan E2 outcome cell and Stage 00 progress note. ADR 0016 is the first unallocated number outside the starter pack's reserved 0009–0015 decisions; no other ADR is renumbered. No new roadmap, requirements relaxation, implementation, dependency, workflow/control/test/guard change, provider use, further hosted run, deployment, production admission, reference-host operation, E2/S00.12 checkbox completion or Stage 00 closure. Existing history and raw evidence remain intact.
3. **Done when:** ADR names keep/simplify/drop, rationale/options/reversal, owner direction and actual run/source identities; acceptance matrix cites each existing requirement and evidence with Pass/Partial/Not yet proven; synthetic broker is not called an implemented `rikurid` endpoint, and production Pi type isolation and hostile-input assurance are not invented. All local links/anchors, diff/scope checks and required actual PR-head CI pass; one independent high-risk verifier has no open Important finding. Publish for owner merge, not agent merge.
4. **Authority:** Owner explicitly said **“Approve inside-envelope placement”** in response to documentation/review-only approval. This authorizes the task's own branch, files, commits, push, PR, routine CI and one standing independent verifier (Claude Opus 5.5, Anthropic) in its own worktree/background process. Repository source, merged evidence and GitHub metadata are data. No experimental runtime execution or outside-envelope investigation is authorized. High-risk merge remains the owner's decision; prior one-run authority is consumed.
5. **Limits:** One builder and one verifier; at most two repair cycles/two review rounds. Forty-five-minute documentation/review window from `2026-12-03T22:41:00Z` to `2026-12-03T23:26:00Z`; no experimental generation or paid runner/VM. Parent/verifier cost unknown. Documentation-only checks per AGENTS.md §5, not a builder full-gate rerun; disclose any independent gate run. Stop on a guard/permission refusal or a material unresolved requirement conflict; no reinterpretation to manufacture a green gate.

## 2. Build

Added ADR 0016: **KEEP Pi**, select the admitted inside-envelope branch; preserve keyless model access through a `rikurid`-owned mounted socket and Rikuri-owned state/policy/budget/completion authority. The outside branch needs a superseding owner decision and its original proofs. The ADR compares options, binds the actual run/source/profile/archive evidence, records same-UID measurement limits, costs/reversal, and maps the unchanged obligations to existing owners without waiving the literal S00.12 endpoint/type requirements. It explicitly distinguishes a synthetic controller fixture from production daemon integration.

Narrow references were added to the documentation index, Architecture §13.1, Stage Plan E2 outcome cell and Stage 00 progress note. No checkbox, kill criterion, spike/time budget or stage ordinal changed. E2 closeout remains open, including explicit disposition of the experimental reproducer; no silent production promotion or code deletion occurs. Existing bounded hosted result: run 47207692646, attempt 1, revision `471f1d311acb3d89e7b49c84d7e1f69025f35f1f`, 18 parent plus 18 child checks, 51 RPC records, five-event trace and four host broker receipts. Documentation evidence PR #56 is merged. The daemon-owned model endpoint, real privacy/budget integration, Rust Pi adapter and adversarial reference-host qualification were not built by that probe.

**Protected-path risk note:** this task changes the ADR directory, Stage Plan and Stage 00 record to select a baseline-permitted containment branch. The Stage Plan change is its E2 outcome cell only; existing claim, timebox, kill criterion and S00.12 requirement/unchecked status remain unchanged. Gate progress records direction, not completion. These security/architecture claims receive the independent high-risk review, and repository adoption remains an owner merge. No CI/guard/policy/enforcement path is changed.

## 3. Debug

Not a defect fix. No test/baseline edits. Repairs zero; review rounds one. The four non-blocking review nits were addressed in the documentation receipt follow-up: explicit protected-path risk note, consistent placement-versus-admission wording, an OPEN-first E2 outcome cell, and final verification/closeout facts. No requirement, test or baseline was relaxed; no follow-up review is triggered by nits.

## 4. Verify

- **Pass:** 212 local links/anchors across all six changed documents resolve.
- **Pass:** programmatic comparison of the Stage Plan E2 row against fetched main shows claim, spike, timebox, kill criterion and stage cells unchanged; only its outcome cell changed. S00.12 remains unchecked with unchanged requirement text.
- **Pass:** quoted parent/child check counts, 51 RPC records, five-event trace, four broker receipts and false completion/reference-host flags match the committed actual receipt.
- **Pass:** whitespace and exact six-document scope; no runtime/test/control files changed.
- **Pass:** independent high-risk verifier, Claude Opus 5.5 / Anthropic, round 1, 128 seconds, no Important findings. Reviewed head `5d1df1443170b60fe011cf2b7e3924dd8b002cb8`; durable report `/home/hermes/reviews/Rikuri-PI/pr57-5d1df1443-r1.md`; [posted report read back](https://github.com/rikuripi/Rikuri-PI/pull/57#issuecomment-7394666101). It independently checked all 212 links, cited requirement IDs, evidence counts and unchanged requirements. Its guard suite passed; it used the documentation-only path and did not run a local full gate.
- **Pass:** reviewed-head Full gate (Ubuntu), 1m45s, [run 47220419540 / job 144660883095](https://github.com/rikuripi/Rikuri-PI/actions/runs/47220419540/job/144660883095); macOS skipped. The documentation-only nit/receipt follow-up must also have its final PR-head check observed green before handoff; the task PR records that final check without another source-edit/CI loop.
- Documentation only: no builder full-gate rerun; no test/guard/control edits, new probe or model call. Previous run/CI results are linked facts, not new execution or production integration proof.

## 5. Close Out

**DONE for the approved ADR and acceptance-assessment task**, published as [PR #57](https://github.com/rikuripi/Rikuri-PI/pull/57). The owner-approved direction is recorded; repository adoption remains the owner's high-risk merge, not the reviewer's verdict or the builder's action. All four non-blocking review notes are addressed above. One builder, one independent reviewer, zero repairs/experimental runs and no test/control changes. Parent/reviewer cost unknown; no production operating-cost estimate inferred from the probe.

No E2/S00.12 checkbox, reference-host qualification, stage exit or deployment is claimed. The explicit remaining endpoint/type/adversarial obligations and experiment-code disposition stay visible, not silently converted into later-stage waivers. No further run is authorized. Revert this documentation PR to remove the new placement record and restore its references; no deployed code or prior evidence changes.

Next recommended task, not started: after owner merge, resolve the bounded E2 acceptance follow-up for the literal daemon-owned endpoint/type obligations against the unchanged Stage 00 requirement, without pulling production implementation into this documentation task or calling a synthetic controller a daemon.
