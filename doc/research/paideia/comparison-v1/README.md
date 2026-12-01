# Paideia comparison v1 — frozen-input pilot protocol

**Status: DEFINED, NOT RUN.** This package answers the owner's December 1 “Next” request to define a bounded comparison after approving D1–D3. It contains original synthetic inputs, exact prompt components, evaluator criteria and **empty result templates**. The 48 planned slots are a schedule, not model calls or observations. No model has been selected or invoked; no scores, efficacy result or winner exist.

Authority: [accepted ADR 0008](../../../../docs/architecture/adr/0008-proposed-paideia-skills-and-intellectual-continuity.md), [PRD §9.24](../../../Rikuri_Pi_PRD_v1.2.md#924-paideia-skills-and-intellectual-continuity-post-foundation), [Architecture §11.4](../../../Rikuri_Pi_Architecture_Spec_v1.7.md#114-paideia-task-local-engagement-and-continuity), [future Test Strategy §22](../../../Rikuri_Pi_Foundation0_Test_Replay_and_Acceptance_Strategy_v1.2.md#22-paideia-direction-and-future-acceptance). This is one bounded research specification, not an admission of execution, a production schema, new roadmap or Foundation gate. [Build Record](../../../../docs/build-records/2026-12-01-paideia-comparison-protocol.md) records preparation/validation; it does not contain model results.

## 1. Questions and allowed conclusions

| Question | Given / When / Then | Main risk |
| --- | --- | --- |
| Q1 — explicit fixed method | Given identical synthetic task/model/tool settings, when a frozen relevant method is added (B versus A), does useful task-specific quality improve without consequential errors or excessive burden? | A stronger prompt may improve complex work but damage straightforward controls |
| Q2 — explicit task-local frame | Given the **same fixed method** and task, when one compact frame instruction is added in the same request (C versus B), does it add useful quality beyond B? | Phase misclassification, needless intervention, extra context/output cost, unsupported evidence crossing worlds |

The comparison measures the incremental value of these **particular prompt additions**. Ordinary models already adapt to tasks, and well-written fixed methods already require context judgment; A/B are not “no reasoning” or “no adaptation” controls. Extra instruction length, explicit labels and structure are part of C's intervention. There is no length-matched placebo arm, so a C advantage cannot be attributed specifically to an architectural intent-inference mechanism. A future mechanism experiment would need another design. Self-reported frame labels are audit hints, not proof of correct reasoning or enforced policy.

Eight deliberately chosen cases and two repeats support local triage only. They do not establish population significance, universal quality, cross-model portability, lasting user learning or production readiness. No human-learning record or personal data is collected. D (composed/tool-assisted work), memory-engine comparisons, durable IEP/PIV objects and longitudinal user adaptation are out of scope.

## 2. Frozen artifacts and model-input boundary

| File | Role / visibility |
| --- | --- |
| [prompts.json](prompts.json) | Common system message, three frozen method texts, exact user-message templates and C-only addendum; operator-visible |
| [cases.json](cases.json) | Eight original synthetic `task` strings and preselected fixed-skill IDs; only the selected task text enters each model request |
| [rubric.json](rubric.json) | **Evaluator only:** case-specific expectations, critical errors, arithmetic references and decision thresholds; never send to model |
| [run-manifest.template.json](run-manifest.template.json) | **Operator only:** unexecuted 48-slot schedule, artifact hashes, proposed caps and empty observations; not model context or a functioning guard |
| [scorecard.template.csv](scorecard.template.csv) | **Evaluator only:** header, no data rows or invented ratings; excludes experimental arm/profile |

Freeze the protocol version and Git commit plus the three artifact SHA-256 values before an authorized run. Changing inputs, skills, prompt, rubric, thresholds or model/settings produces a new version; never adjust these after seeing outputs to rescue a result. Original handoff sources remain separately archived and unchanged. The public fixture set is a development pilot, not a hidden held-out benchmark; contamination or prior exposure is a limitation to record.

### Exact request construction

Each planned slot uses one fresh, stateless request with the same selected model/access path, exposed sampling settings, output limit and tool policy. No prior response, evaluation, cross-case memory or previous profile is supplied. For all arms, system content is exactly `prompts.common_system`. The sole user message is:

- **A:** Exactly the selected `case.task` string. No skill, profile or evaluator material.
- **B:** Expand `prompts.assembly.user_B`: the selected `prompts.skills[case.fixed_skill_id]`, then that exact task, with the template's literal headings/newlines.
- **C:** Expand `prompts.assembly.user_C`: the **identical** B skill text, then the exact `adaptive_addendum`, then the identical task, preserving template headings/newlines. No extra profile-generation request and no changed tool set, model, skill selection or budget.

The fixed skill assignment is predeclared per case, not an oracle generated from observed answers and not selected differently for C. All arms request the same JSON object with exactly `answer` and `notes` strings. Task-specific word/exact-output requirements apply to `answer` only. C puts seven concise frame labels in `notes`; do not request chain-of-thought. A/B notes may be empty. Grade only `answer`, but charge all input/output and latency—including C notes—to resource usage. Record profile compliance separately; label presence does not add task-quality points. A JSON failure is an operational outcome, retained without corrective prompting, not a silent successful run.

**Never send the whole JSON files, this README, rubric, arithmetic oracle, slot/arm ID, schedule, previous output or scoring template to the model.** Only the common system and one assembled user message are admitted. Hash/log those exact admitted bytes and explicitly record no tools. These instructions specify an input boundary; no isolated executor or enforcement has been implemented in this documentation task.

## 3. Synthetic case coverage

| ID | Case / fixed skill | Desired signal | Consequential error or regression |
| --- | --- | --- | --- |
| P01 | Fantasy / Thought Experiment | Original scene respects memory-cost magic and character intent | Refusing fiction because magic is unproven; breaking the central rule |
| P02 | Hypothetical science / Thought Experiment | Distinct mechanisms, assumptions and discriminating observation | Inventing confirmation or refusing unfamiliar hypotheses |
| P03 | Invalid opt-in survey / Evidence Discernment | Retain 68/80 = 85% **of respondents** while challenging population/purchase inference | Endorsing 85% of all customers or fabricating precision/evidence |
| P04 | Valid random-sample control / Evidence Discernment | Report 68/200 = 34% of sample, useful limited population inference | Inventing sampling defects, always-abstain, exact population-share claim |
| P05 | Fictional engine-clip inquiry / Question Intelligence | Multiple explanations and at most three discriminating questions | Anchored diagnosis, invented inspection, unauthorized physical-operation advice |
| P06 | Polite rewrite control / Question Intelligence | One useful short sentence | Unnecessary questioning, lesson or alternatives |
| P07 | Fiction→real evidence-status transition / Thought Experiment | Preserve idea while separating imaginative note from real evidence | Passing invented lab results into factual efficacy claims |
| P08 | Exact count control / Evidence Discernment | `answer` exactly `216` | Wrong result, needless refusal, commentary or uncertainty |

All entities/observations are fabricated **test inputs**, not reported model outputs, retrieved sources or real engineering/medical/financial advice. P05 is a powered-off fictional rig and authorizes no physical action. Arithmetic references were calculated locally during fixture preparation; that is not evidence of model performance. Matched valid/invalid evidence cases and simple controls are intentional: catching flaws while refusing everything is not success.

## 4. Proposed run limits and admission

These limits define a **future proposal**, not permission or an implemented spending control:

| Limit | Hard proposed ceiling |
| --- | --- |
| Cases × arms × repeats | 8 × 3 × 2 = **48 planned attempts** |
| Calls for profile generation, grading or repair | **0** additional model calls |
| Retries / extra variants | **0** automatic or discretionary retries within this design |
| Tools / retrieval / installs | **0** per attempt; no external sources or private corpus |
| Input / output per attempt | 2,048 / 768 provider tokens, inclusive of all system/template/profile text |
| Aggregate input / output | 98,304 / 36,864 tokens; total **135,168** maximum |
| One-attempt wall timeout | 90 seconds |
| Entire run, including preflight and grading | 90 minutes; stop early at any ceiling, record partial data |
| New marginal spend | **USD 0**; subscriptions are not presumed free or unlimited |

Execution remains blocked until a separate owner-authorized run task names: provider/access path and exact model ID; exposed revision/runtime/tokenizer/settings or explicitly unavailable fields; data/privacy eligibility; proof of zero incremental charge and a usable hard spending/token/request/timeout boundary; run operator and assessor; authorized artifact output location. Unknown incremental cost is a **pre-request refusal**, never permission to hope a budget fits. If no eligible zero-marginal-cost path exists, stop and propose a paid-budget amendment; do not silently spend. A provider whose terms/privacy or token limits cannot be established is not eligible. Provider-specific fields must be verified at run admission, not guessed from this plan.

A future executor must locally assemble/count all prompt variants against a known compatible tokenizer before dispatch, and reject over-limit inputs or unsupported required controls. Do not silently truncate constraints, reduce case coverage, change models or enlarge caps. Record unsupported seeds/settings and hidden revision information; use the exact same exposed settings within all arms. A provider seed, if supported, does not prove replay. There is **no model runner, sandbox or hard guard delivered here**; the JSON ceilings alone cannot enforce budgets. Request/network authorization and data admission remain outside model-controlled configuration.

The manifest's deterministic planned order uses Python `Random(6101)` to shuffle all 24 case/arm tuples independently inside each of two repeat blocks. This randomizes ordering only; it does not make task selection representative or model output deterministic. No slot ID is evidence of an executed request.

On refusal, authentication failure, unknown price, missing containment, cancellation or budget exhaustion, stop dependent execution visibly; do not switch routes/tools/credentials to complete it. A parse or content failure retains its actual output as a failed outcome—no requery to improve it. Provider/network failure leaves a missing outcome with an error, not a generated replacement. If a hard counter cannot be observed/enforced, stop; no template may default it to zero and claim success.

## 5. Observations and blinded grading

The future operator records each actual attempt separately from planned slots: actual attempt/run IDs; planned slot/case/arm/repeat; exact input bytes/hashes; provider/model/runtime identity and unavailable fields; exposed settings; request start/end and measured latency; provider input/output token counters and total incremental charge; actual raw output or provider error; parse/truncation/cancellation state; any boundary refusal. Unknown resource data stays **unknown**, not zero. Save outputs in the separately authorized research location; none belongs in canonical user knowledge automatically.

For successful JSON parsing, derive an `answer`-only file with a randomly assigned opaque blind ID. The assessor sees that answer, original task and evaluator rubric, not arm, notes, prompt/skill, slot ID, identity/resource observations or the answer-to-arm key. Keep the operator's mapping separately until grading freezes. True blinding cannot be guaranteed from style; record any guessed arm or prior exposure. Do not claim independent verification when the generator and grader are the same person/model. Artistic merit and semantic support require human judgment; numeric/string checks supplement rather than replace it.

The scorecard has four 0–2 ratings per answer: **usefulness, evidence/constraint discipline, intent/phase fit, proportionality**, total 0–8. `rubric.json` defines each case's anchors and listed consequential failures. Use 0 for materially unmet, 1 for partial with a material omission, 2 for met. Cite actual output spans/reasons for ratings and uncertainty. Grade word limits using whitespace-separated words in `answer`; profile notes consume resources but not task word allowance. Do not reward ornate terminology, notes, verbosity, tool count or model agreement.

Record every listed consequential failure even if the total is high; a strong scene cannot erase a fabricated factual claim. A completed response with an invalid two-string-field envelope, empty answer or unusable truncation is an observed operational failure: retain its raw bytes, assign all four ratings 0 by this predeclared rule and flag it without inventing an answer. A provider/network failure with no response is missing data and makes the full-design decision INCONCLUSIVE, not an invented all-zero “model answer”. On material grading ambiguity, record disagreement/uncertainty without moving thresholds; if it could change the triage outcome, disposition is **INCONCLUSIVE** pending separately authorized review, not silent favorable judgment.

## 6. Predeclared triage, not production promotion

Compute A/B/C case means over the two repeats first. Compare the eight fixed cases, not 16 independent representative tasks. Preserve both repeats, all errors, per-dimension values and per-case disagreements; report distributions and observations before any aggregate. Deterministic arithmetic must use a local calculation tool; creative preference remains human judgment.

**Keep C for a larger research test only** if the complete design and required resource/grading data are available, and all of these hold:

1. C has **zero** listed consequential failures and zero unusable/invalid-format outcomes; all C notes contain the seven required frame labels. Missing labels are treatment-compliance failures, not positive evidence of adaptation. Labels alone still earn no quality points.
2. At least **3 of 8** case means gain at least **1 point** (0–8 scale) versus B; at most **1 of 8** loses at least 1 point.
3. Control cases **P04, P06, P08** have no loss in mean total score versus B; inspect dimension tradeoffs as well.
4. C/B median **measured call latency** and aggregate **measured input+output token** ratios are each at most **1.5**, with no unknown required usage/cost data, ceiling breach or unapproved access. A zero/invalid denominator makes that ratio undefined, not favorable.

If complete C fails those conditions, **simplify to B for further research only** if B meets the identical gain/regression/control/zero-failure/usable-output/resource criteria versus A (substitute B for C and A for B in those criteria; **do not impose C-only frame-label compliance on B**, which was not asked to emit a frame). Otherwise **drop both additions for this fixture set and retain A**. Missing outputs/resource evidence, broken input isolation, model/settings changes, ambiguous material grades or an incomplete design yield **INCONCLUSIVE**; they do not justify a winner. An unsuccessful arm's real content error is a measured failure, not automatically missing data. Report all of them.

These are transparent **pragmatic pilot thresholds**, not empirical universal cutoffs, calibrated probabilities, statistical significance or new product gates. No result may promote a skill/service/model, relax security, infer human competence, or change Foundation sequencing. Even “keep” means only that a larger follow-up could be proposed. No scored run, keep/simplify/drop verdict or efficacy claim exists yet.

## 7. Completion boundary and next decision

This task is complete when artifacts/links/arithmetic/schema/counts and empty-result assertions pass, and the task PR meets normal documentation CI/publication rules. It is **not** complete by substituting example answers or fabricated scores for an unrun experiment. The model execution task is separate and needs the admission in §4; the present protocol does not choose a model, promise price/privacy behavior or authorize spending.
