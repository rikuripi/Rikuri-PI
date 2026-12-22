# ADR 0016 — E2: keep Pi inside the admitted execution envelope

**Date:** 2026-12-03\
**Status:** Owner-approved placement direction; adopted by owner merge (PR #57). E2 accepted 2026-12-22 by dated clarification below (owner option A)\
**Owner:** Product owner (placement and high-risk merge); existing stage implementers (qualification)\
**Related:** [Architecture §13.1](../../../doc/Rikuri_Pi_Architecture_Spec_v1.7.md#131-pi-backed-governed-workers), [ADR 0000 September 28 decision](../../../doc/Rikuri_Pi_ADR_0000_Foundation0_Scope_Reconciliation.md#september-28-2026--option-c-review-follow-ups-and-foundation-0-credential-scope), [Stage Plan S00.12 / E2](../../../doc/Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md#experiment-register), [this Build Record](../../build-records/2026-12-03-e2-inside-envelope-decision.md)

## Context and authority

E2 asks whether Pi can be driven headlessly with injected tools, results and
cancellation, without leaking Pi types, and which permitted containment branch
will govern the Stage 04 adapter. The baseline allows Pi inside an admitted
execution envelope, or outside it only with its built-in file/shell tools and
in-process extension loading proven disabled and no host authority. It also
requires a credential-free Pi model route owned by `rikurid`; worker network
policy remains empty through a mounted local socket.

The owner separately approved preparation, merged PR #55, authorized one hosted
run, and then said **“Approve inside-envelope placement”** in response to an
ADR/acceptance-documentation-only question. That last approval selects the
placement direction. It is not another execution grant, production admission,
E2/S00.12 completion or Stage 00 closure.

## Decision: KEEP Pi; select the inside-envelope branch

1. **Keep upstream Pi as the default agent-loop substrate.** Do not build a
   replacement loop or fork its core on the strength of this result.
2. **Place the entire Pi process, its explicit adapter extension and every child
   inside the admitted execution envelope.** Treat project/model/tool content as
   untrusted. Exposing only one tool or disabling discovery is defense in depth,
   never a substitute for containment. A future installation uses its qualified
   backend; this decision does not adopt the disposable Docker profile as the
   production/reference backend or bypass OpenShell-first S00.13.
3. **Keep credentials and model authority outside Pi.** The intended production
   route is Pi → mounted Unix socket → `rikurid`-owned model endpoint → admitted
   model adapter/runtime. The endpoint must apply the task grant, privacy/context
   admission and hard-budget reservation before any external request is built.
   Local Only cannot route to cloud; Secret remains excluded. This is a binding
   existing requirement, not an implemented service claim.
4. **Keep canonical state, approval, privacy, budget and completion authority in
   Rikuri.** Pi dispatch and model/tool output do not confer permission or write
   canonical state directly. A small neutral adapter boundary must normalize
   lifecycle, cancellation, errors and evidence; Pi SDK types remain internal.
5. **Do not pursue the outside-envelope branch under this task.** The successful
   inside-envelope route removes the need for that alternative now. Any reversal
   must return to the unchanged baseline proof obligations; no unrestricted
   fallback, credential in Pi or implicit network allowance is permitted.

The probe's controller-owned synthetic socket demonstrates a usable keyless local
route and bounded request grant. **It is not the production `rikurid` model
endpoint.** Three fixed synthetic responses are not microdollar accounting, price
admission, Local Only/Private policy integration or provider-usage reconciliation.

## Evidence and limits

The [actual hosted-run record](../../build-records/2026-12-03-e2-pi-standalone-run.md)
and [captured receipt](../../build-records/evidence/2026-12-03-e2-pi-run/pi-receipt.json)
identify one successful manual attempt:

- Run `47207692646`, attempt 1, job `144616341924`, main revision
  `471f1d311acb3d89e7b49c84d7e1f69025f35f1f`; 11-second job.
- Exact reviewed Linux x64 standalone Pi `v1.8.0`; archive SHA-256
  `acb943e33e71fe6f4db786f869724d3f43fa20dccac5d6b6b7e0d7461831a2f0`.
- Profile `e2-pi-standalone-v1`: no network; non-root UID/GID 65532; read-only
  root/source/release/socket mounts; dropped capabilities; no-new-privileges;
  default seccomp/AppArmor; bounded CPU/memory/PIDs/tmpfs and environment.
- All 18 parent and 18 child admission checks true; actual Pi tool/result capture,
  result-dependent fixture response, tool-side abort acknowledgement, abort RPC,
  idle state and orderly shutdown/cleanup. The receipt retains a five-event trace
  from 51 actual RPC records and four host broker receipts.
- [Receipt validation](../../build-records/evidence/2026-12-03-e2-pi-run/receipt-validation.json)
  checks all five mounted-source hashes against the exact deployed Git blobs,
  run/profile/archive identities, strict report fields and broker sequence.
  No external provider call, credential or repeated attempt was used.

This is bounded hosted feasibility, **not** complete escape resistance, an
independently attested Pi trace, release safety or reference-host qualification.
Pi shares the worker UID and could forge worker output via `/proc`; independent
host broker receipts and container state do not prove honest Pi internals. There
was no hostile-project/model/child escape test through the actual production
adapter, no real local model or cloud provider integration, and no Rust harness
adapter. The earlier [artifact assessment](../../build-records/2026-12-03-pi-ws-reachability.md)
is candidate-specific static evidence, not a complete SBOM/native-safety guarantee.
The affected Node/npm distribution remains held.

## Options and rationale

| Option | Disposition | Reason |
| --- | --- | --- |
| Pi and children inside the admitted envelope, keyless model socket | **KEEP; owner selected** | The exact hosted probe exercised the required lifecycle and contained socket route without weakening the host. Aligns with the existing Pi-primary architecture. |
| Pi outside with tools/extensions disabled and no host authority | Not selected; not tested | Adds proof obligations without an observed need. No claim that CLI flags establish those properties. |
| Fork/replace Pi or change substrate | Not selected | No failure of tool injection/result/cancellation or the inside/socket route was observed. Future proven blockers still invoke the original escalation rule. |
| Admit the current disposable Docker profile as production | Not selected | Hosted feasibility does not qualify the reference installation or selected Option C backend. |

## E2 acceptance assessment and remaining work

This is a traceability assessment of the existing plan, not a new roadmap or new
acceptance criteria. It neither weakens the E2 kill criterion nor moves an unmet
literal S00.12 requirement into another stage to make E2 green. Listed later-stage
owners identify where the existing implementation/qualification work belongs;
they do **not** certify that the Stage 00 endpoint requirement is already met.

| Existing obligation | Assessment at this decision | Evidence / remaining owner and acceptance |
| --- | --- | --- |
| Start Pi headlessly; inject a fake tool; capture tool call, result and cancel (E2) | **Pass for this bounded probe** | Actual run/receipt above; not a scripted test-child result. No rerun needed merely to record this observation. |
| Pick inside-envelope or prove outside capabilities disabled (S00.12; Architecture §13.1) | **Inside direction owner-approved; repository adoption pending owner merge** | This ADR selects the observed inside branch. No outside-disabled claim. Future reference/backend admission remains S00.13 and Stage 03, not this hosted pass. |
| Pi holds no provider key; model calls only through a `rikurid`-owned endpoint (S00.12) | **Partial** | Credential-free mounted synthetic controller socket worked; a real daemon-owned endpoint is **Not yet proven**. The literal requirement is not waived. Existing production owners: S02.01–S02.07 with T02.03/T02.05–T02.09/T02.13, then S04.01–S04.02 wiring. This ADR does not close S00.12. |
| No Pi types leak across crate boundaries (E2; S04.02) | **Partial; production contract Not yet proven** | Pi RPC is consumed within throwaway Python/JS spike code and a small first-party result is emitted; no Rust adapter or production crate boundary was exercised. S04.01–S04.02/T04.01 own neutral trait/adapter contract tests. No SDK type may become a kernel contract. |
| Exact Ubuntu reference backend admitted without weakening protections (S00.13) | **Not yet proven** | Hosted Docker checks are only for their exact workload profile. S00.13 must inspect the actual reference installation, controller account, root-equivalent groups, approval channels and host reach; no reference-host authority is granted here. |
| Hostile Pi/project/model/child cannot escape or bypass the model route (Stage 03; T04.05) | **Not yet proven** | Parent/child synthetic admission checks are not the hostile Pi-path suite. Preserve Stage 03 qualification and re-run its applicable adversarial fixtures through Pi at T04.05. |
| Keep/simplify/drop recorded; bounded spike code disposition (experiment rules) | **KEEP direction recorded; formal experiment closeout open** | No silent production promotion. The already-adopted manual probe stays experimental pending explicit E2 closeout, which must dispose of or explicitly promote its code under the experiment rules. This documentation task changes/deletes none of it. |
| E2/S00.12 acceptance and Stage 00 exit | **Open; not authorized by this approval** | After repository adoption, reconcile the remaining literal endpoint/type obligations and record an explicit supported E2 acceptance disposition. S00.13, existing exit criteria, stage drill and owner Stage 00 decision remain separate. Do not infer stage completion from a feasibility pass. |

The E2 kill criterion is unchanged. The successful observed path supplies positive
feasibility evidence, not proof of the unimplemented daemon policy/type contract.
If a required route cannot satisfy the baseline within an authorized bounded
follow-up, escalate to the owner for Pi extension work or substrate reconsideration
before Stage 04; do not label an incomplete requirement passed.

## December 4 follow-up — isolated daemon-package fixture preparation

This placement ADR was adopted by owner merge of PR #57 (`428cc7a80d185d6dadd32bf11cdf3f493f936323`).
The owner then approved **E2-only endpoint preparation**, a narrow experimental
exception to the Stage 00 daemon Module Contract, not a production model service.
The [preparation record](../../build-records/2026-12-04-e2-daemon-fixture-preparation.md)
and [daemon contract](../../../apps/rikurid/README.md#e2-only-preparation-exception--december-4-2026)
describe the required-feature `rikurid-e2-fixture` sibling executable, separate
owner-only model socket and typed Rust reply test. Normal `rikurid` and its
canonical command socket remain unchanged and unexposed.

First-party fixture tests do not prove actual Pi use of this endpoint, cross-UID
worker connectivity, daemon production model/policy/budget integration or the
Stage 04 adapter. The original hosted receipt still used the Python controller
broker; it is not relabelled. All Partial/Not yet proven qualifications and open
E2/S00.12 status above remain; no further run or stage closure is authorized.

## December 22 clarification — E2 acceptance (owner option A)

**Authority.** The owner chose option A in the project chat ("A and A", recorded in the [Stage 00 record](../../stage-gates/foundation0/00-bootstrap-kernel.md) on 2026-12-20): one more hosted run with Pi's model route served by `rikurid-e2-fixture`, then accept E2 with the Rust adapter / no-Pi-types item formally moved to S04.02. The owner later approved the follow-up fixes and their runs (PRs #92, #93, #95).

**Evidence.** [run 50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771) at `d648d7c` passed: exact profile admitted (18 parent, 18 child checks); Pi executed tool, result, cancellation, abort and clean shutdown; its only model route was `rikurid-e2-fixture`, running as Pi's UID outside the container (fixture report `COMPLETE`, 0 provider calls, kernel not opened); cleanup verified. [Record](../../build-records/2026-12-22-e2-task-id-fix.md#5-close-out), [receipt](../../build-records/evidence/2026-12-22-e2-daemon-route/receipt.json).

| Obligation (from the table above) | Disposition on 2026-12-22 |
| --- | --- |
| Start Pi headlessly; inject a fake tool; capture call, result and cancel | **Pass** (December 3 run and [run 50975041771](https://github.com/rikuripi/Rikuri-PI/actions/runs/50975041771)). |
| Inside-envelope placement | **Pass for E2**; placement adopted. Reference backend admission stays S00.13 and Stage 03. |
| No provider key; model calls only through a `rikurid`-owned endpoint | **Pass for E2** through the feature-gated `rikurid-e2-fixture` endpoint. The production model service, policy and budget stay with S02.01–S02.07 and S04.01–S04.02; nothing here makes the fixture a production endpoint. |
| No Pi types across crate boundaries | **Moved to S04.02 by the owner** (option A). Not proven here; S04.01–S04.02/T04.01 own the neutral trait and adapter contract tests. Not waived. |
| Hostile Pi, project, model or child cannot escape or bypass the route | **Not yet proven**; unchanged, Stage 03 and T04.05. |
| Keep/simplify/drop and spike-code disposition | **KEEP Pi.** The `spikes/e2-pi` code and the `rikurid-e2-fixture` feature stay as they are, experimental and unpromoted; no production code depends on them. Removing them is a separate owner decision. |
| E2/S00.12 acceptance | **Accepted** with the S04.02 move above. Stage 00 exit is not claimed: S00.13, the remaining exit criteria, the stage drill and the owner's Stage 00 decision stay open. |

The E2 kill criterion is unchanged and did not fire.

## Consequences, cost and reversal

- Future launch, cancellation, recovery and host/backend upgrade tests include Pi
  itself and its children. No trusted out-of-envelope Pi process is assumed.
- Model/provider credentials remain only in Rikuri's admitted provider path.
  No worker external destination or loopback exception is introduced.
- This consumes the measured inside route instead of investigating another
  containment branch. Production integration/qualification cost is **unknown**;
  the 11-second probe is not a performance or operating-cost estimate. Parent and
  independent-document-review costs are also unknown.
- No runtime, schema, dependency, workflow or security control changes here.
  Repository adoption requires the owner's high-risk merge. There is no new run,
  deployment, E2/S00.12 completion or Stage 00 closure authority.
- Reverse through a superseding owner-approved ADR and matching acceptance work;
  re-establish every original requirement for the alternative. Reverting this
  documentation change changes no running system and does not invalidate the
  preserved raw observation or un-hold Node/npm.
