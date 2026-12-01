# Build Record — first Paideia comparison protocol

| Field | Value |
| --- | --- |
| Date | 2026-12-01 |
| Branch | `docs/paideia-comparison-protocol-v1` |
| Base | `f118bfdd121c7dc3e0f5d9628037ccc814cd10c0` |
| Owner request | “Next”, following the recommended bounded-comparison definition task |
| Status | LOCAL CHECKS PASS — model experiment NOT RUN; final CI/merge receipt on task PR |

## 1. Plan — Task Contract

1. **Outcome:** Provide one reviewable, predeclared comparison package with synthetic inputs, exact A/B/C prompt construction, task-specific grading, stopping rules and proposed resource limits, without running models.
2. **Scope:** Routine research documentation/data only: this Build Record; `doc/research/paideia/comparison-v1/` containing README, prompts JSON, eight-case inputs JSON, evaluator-only rubric JSON, planned-run/empty-results manifest template JSON and header-only scorecard CSV; a navigation entry in `doc/research/paideia/README.md`. No production/runner code, new skill installation, dependency, control, API/schema, Foundation item, source archive, PRD/Architecture change, model selection/invocation, experiment result or expenditure.
3. **Done when:** All eight material cases and three exact arm definitions exist; fixed skills are identical between B/C; evaluator keys stay out of model inputs; cases, rubric and run schedule agree; budget arithmetic and oracle calculations are independently checked; templates contain no invented observations/scores; JSON/CSV, prompt/schema/link/anchor/scope/whitespace/secret checks pass; task PR final-head Ubuntu gate and merge state are verified. Preparing/validating fixtures is not conducting the model experiment.
4. **Authority:** The user authorized the named definition task, not execution. Read/write scoped docs/data; run local standard-library fixture/checker code outside the repository; Git fetch/task branch/commit/push/PR and routine merge under AGENTS.md §6. No external model or paid API calls, private corpus access, install, node, deploy, security/control change or parallel worker. Routine documentation/data uses existing documentation review rules; no independent verifier or runner implementation in this task.
5. **Limits:** One task; two repair cycles/two review rounds maximum. Planning has no separately configured time/cost ceiling; preflight UTC `2026-12-01T06:16:41Z`, report observed duration, model-token/monetary cost unknown. Proposed future-run limits do not authorize a run. Stop after the package is published/verified; no pilot or next Foundation item starts.

### Characterization and risk

- Fetched clean `main` at base; no competing open task PR returned. Read AGENTS.md, REVIEW.md, accepted ADR 0008 research/decision sections and handoff experiment/skill design. The spike skill is relevant to bounding a future comparison, but no spike execution is authorized in this task.
- PR #47 final-head Ubuntu gate had passed. Post-merge main run `46588414565` remains pending with no jobs when inspected; older main run is queued. No red check was observed. Do not conflate this queue with a passed post-merge gate or modify CI to bypass it. New task's PR needs its own current-head gate.
- Single comparison question pair: fixed method versus task-only, and additional explicit task-frame guidance versus the same fixed method. No D arm, tool composition, new model runtime or cross-model/longitudinal claim.
- Risk is routine: local static research documents and synthetic fixture data, no application execution/boundary behavior change or user record. Evaluator truth keys are not model inputs; profile notes are self-reported configuration, not evidence or chain-of-thought. Budget limits in a manifest are not an implemented spending guard.
- Entry point: Paideia research README → comparison README → exact prompts/input cases → evaluator rubric and empty templates. This is one bounded experiment specification, not a new delivery roadmap, production schema or Foundation gate.

## 2. Build

- Defined Q1 fixed skill versus task-only and Q2 additional explicit task frame versus the identical fixed skill. The README explicitly limits causal interpretation: A/B already involve task judgment; C also adds instruction/label length and structure, with no length-matched placebo.
- Created exact common-system/A/B/C message templates, three short frozen method texts and eight synthetic cases covering fantasy, hypothetical science, flawed/valid survey contrast, diagnostic questioning, simple rewrite, phase transition and exact arithmetic. No fourth/composed/tool arm or actual external sources.
- Predeclared four 0–2 task-specific criteria, independently flagged consequential failures, handling of operational failures versus missing provider responses, blinded answer-only grading and C-only frame-compliance audit. B is not subjected to a C-only label requirement when applying simplify criteria.
- Defined eight cases × three arms × two repeats, 48 planned slots, no retries/extra profile/grader calls, zero tools, per-attempt/total token caps, timeout/global time cap and zero new marginal spend. Unknown price/control/privacy or missing execution authorization blocks future dispatch; static ceilings do not implement enforcement.
- Kept the run manifest `NOT_RUN`, `execution_authorized=false`, provider/model null, observations/output/score arrays empty and scorecard header-only. Added artifact SHA-256 pins and research-index navigation. None of the schedule/input data is represented as execution output.

## 3. Debug

N/A: definition task, not a defect fix.

## 4. Verify

- **Pass:** `python3 /home/hermes/.hermes/cache/scratch/check-paideia-comparison-protocol.py` on base plus this task diff: eight expected documentation/static-data paths; eight ordered case/rubric IDs; three frozen methods; four score dimensions; 48 unique deterministic planned slots with two repeats; budget arithmetic; Fraction-based survey oracles 85%/34% and stock reference 216; artifact SHA-256, unauthorized/empty-result/null-model and header-only CSV assertions; 24 locally assembled case/arm prompt variants with identical B/C methods and no evaluator fields; 12 new/added local Markdown path/anchor references; tracked/new whitespace checks.
- Maximum assembled system-plus-user text was 2,348 UTF-8 bytes. This is **not** a provider-token count or confirmation that future selected-model prompts meet its tokenizer cap; that remains run preflight. No assembled request was sent.
- **Pass:** Redacted Gitleaks directory scans of the package and Build Record found no leaks. Staged diff/whitespace/pre-commit scans are checked again before publication.
- Scoped documentation review checked bugs, security/boundaries and compliance: clarified completed-invalid-response zero scoring versus missing-provider-data INCONCLUSIVE, and excluded C-only labels from B-vs-A simplify criteria before freezing. No failed local check or open Important finding. Documentation/static synthetic data only; no independent verifier required by the routine-documentation risk rule.
- Final-head Ubuntu full gate is observed on the PR after push, not inferred from the preceding PR. Model correctness, latency, token usage, costs, adaptation benefit, artistic merit and keep/simplify/drop outcome remain **Not yet proven**; no model or human-scoring result exists.

## 5. Close Out

Definition artifacts and static checks complete; publication/final CI and merge receipts are recorded on the task PR after execution. Observed preflight-to-local-check window: `2026-12-01T06:16:41Z` to `2026-12-01T06:30:21Z`, 820 seconds, with publication/CI adding time. Planning token and monetary cost are unknown; no additional experimental model/API invocation, installation or budget expenditure was made. No experiment, deployment, stage closure or subsequent task started. Future execution requires its own contract/model/access/price/privacy/control eligibility and explicit authority; approving or merging these documents alone does not start it.
