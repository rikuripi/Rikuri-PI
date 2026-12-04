# Build Record — diagnostics-only mutation-worker preparation

| Field | Value |
| --- | --- |
| Date / branch / base | 2026-12-04 / `fix/e2-mutation-worker-diagnostics` / `807064b652cf721b9cac02e9040d487ba61ba1db` |
| Risk / status | High-risk experimental verification-boundary diagnostics / IN PROGRESS |
| Related evidence | Owner-merged #61 records failed run 47368553336; diagnostics cannot recover its discarded response or retrospectively establish tool start |

## 1. Plan — Task Contract

1. **Outcome:** Prepare bounded, non-authoritative worker stage/error diagnostics and a deterministic first-party reproduction of the lost post-grant response, so a separately authorized future run can reveal its actual failure rather than erase it.
2. **Scope:** Only `spikes/mutation-runner/{controller,worker}.py`, focused first-party tests, the local README/protocol helper only if required for the bounded diagnostic schema, and this Build Record. High risk because it borders the experimental execution/verification boundary. No production Rust/kernel/Pi/provider changes, no workflow, profile, tool arguments, grant semantics, budgets, source/asset pins, admission/security checks, guards, required CI, verifier or quality-script changes. No proposed cache/ABI/compiler fix without actual evidence. No hosted dispatch/re-run, new runtime/tool installation or container/namespace operation on this VPS.
3. **Done when:** A tight first-party loop first reproduces the old loss, then preserves a bounded diagnostic through the actual record-reading/completion path. Distinguish bound worker refusal, unexpected/mismatched response and source-derived legacy unbound refusal; none becomes a successful completion or grants authority. Keep parent start state unknown after ambiguous grant until existing successful validation says otherwise. Worker reports fixed operation stages and bounded exception metadata without environment, file-content, secret or arbitrary payload dumps. Reproduce a safe synthetic filesystem failure with real first-party operations before any tool spawn and preserve its stage/error. Ordinary-host entry still refuses before side effects; all existing tests/security semantics stay intact. Targeted tests, unchanged full gate once on final implementation, exact-head CI and independent high-risk review must pass before owner adoption. Actual original root cause, new admission/export success and mutation evidence remain NOT YET PROVEN.
4. **Authority:** Owner's “Next” follows the explicit recommendation “authorize diagnostics-only preparation”; #61 was confirmed merged at 16:26:30 UTC with merge `807064b652cf721b9cac02e9040d487ba61ba1db`. Authorized: first-party code/tests, private scratch fixtures/logs, existing GitHub metadata and task branch/commits/push/PR; one independent Claude Opus 5.5 evidence/code verifier in its own worktree/background process. Owner merges the high-risk change. No new experiment/job or paid/larger runner is authorized. Previously consumed one-job authorization stays consumed; a later hosted run requires explicit new execution permission after reviewed adoption.
5. **Limits:** One builder / one verifier, two repair cycles and two review rounds for this newly authorized diagnostic task; do not reset the completed preparation or original fixture counters. No new hard preparation time/cost budget is imposed; report actual commands, elapsed work and unknown model costs rather than invent recurring approval windows. Planning estimate reserves time for tests, gate, CI and review. No automatic retry, profile changes, security weakening, original-failure root-cause claim or stage completion. Stop on refusal, out-of-scope finding, two failed repairs or a new Important finding in the follow-up.

## 2. Investigate / Plan

Known evidence: run 47368553336 passed 21 parent + 21 child admission checks, then parent grant delivery was attempted. The parent raised `missing bound completion record`, reported `tool_started: null`, and verified cleanup. No completion/archive/baseline/counts or original post-grant response was retained. Its actual worker failure cannot be reconstructed by guessing.

Ranked, falsifiable hypotheses for the **observability defect**, not the lost underlying worker cause:
1. The controller receives a valid JSON refusal then discards it in its generic non-finished branch. Prediction: a source-derived old-worker refusal over real local pipes reaches that exact branch and loses its reason; preserving a bounded nested diagnostic makes the loop green without accepting completion.
2. EOF/stderr/malformed JSON caused the loss before a response existed. Prediction: the wire reader raises a different error. Reading the actual adopted branch shows the reported reason requires the reader to return a record, so this does not explain the observed generic branch.
3. A finished record with wrong task/run or an unexpected phase was discarded. Prediction: that input must also remain refused but retain only bounded, explicitly untrusted diagnostic context; it must not become a bound success.

Worker causes such as source/cache copy failure, tool spawn, runtime ABI or resource-receipt failure remain possible but unranked by actual evidence. Tests using synthetic exceptions/paths must be labelled fixtures, never reconstructed run output. A stage label explains the attempted operation, not proof it completed.

## 3. Build / Debug

**Confirmed observability cause:** extracting the adopted completion branch without changing its condition and feeding a source-derived old refusal over real OS pipes reproduced the loss at the exact assertion: `worker_response not found ... the decoded worker refusal was discarded`. The earlier missing-helper error is only an API absence, not that symptom reproduction. The actual original response remains lost; this synthetic record is not fabricated run output. EOF/stderr are not substituted for the observed returned-record failure.

**Vertical red/green slices:** (1) preserve the exact legacy three-field refusal with a bounded reason and explicit unbound classification, retaining the old refusal result; (2) a real collision in a fresh test-owned workspace produces FileExistsError/errno 17, stage `copy_seed`, then a bounded context-bearing refusal; (3) the real completion reader initially classified that new producer record as `unexpected_record`, then preserved its matching IDs/stage/error as diagnostic data; (4) wrong-task finished input initially lacked safe phase/match metadata, then retained only phase labels and match booleans, not the untrusted identity. Each functional slice was tested red before its implementation. The filesystem-collision test initially failed on missing helper APIs, not a claim to reproduce the original job's unknown failure.

Characterization cases first passed after implementation and are not claimed as independent red runs: unchanged finished-record behavior, malformed/mismatched/extra-field refusal, no environment/approval echo, bounded JSON-escaped messages, successful first-party workspace copies, real main-handler admission-error serialization with no process spawn, and reported-spawn metadata never promoting parent start/completion. Individual stage labels outside the injected examples were traced in source, not all induced in a real admitted worker. The test admission hook only raises a synthetic refusal; no admission approval is forged, and no foreign program executes.

Implementation: worker stage/error reporting and unchanged workspace operations; parent retains only a strict diagnostic allowlist, a canonical record digest and safe context indicators. Bound means task/run fields matched, not new authentication/approval. Parent `tool_started` stays unknown after ambiguous grant. A valid completion returns unchanged; every refusal still raises the existing completion error and reaches unchanged owned cleanup. No exception reason, stage or reported local spawn flag supplies mutation evidence or a permission.

**Protected-boundary risk note:** diagnostics sit beside experimental grant/completion validation, hence high-risk independent review. No admission check, security profile, grant, source/tool pin, tool command, resource/time limit, existing outcome/log validation, cleanup, workflow, guard or quality script is loosened. Old/new AST comparison confirmed unchanged worker `run_checks`, `emit`, `command`, `validate_snapshot` and controller wire/grant/log/export/cleanup/source validators; five safety/config paths are byte-unchanged. Receipt: `/home/hermes/reviews/Rikuri-PI/mutation-diagnostics-20261204/safety-path-comparison.json`.

No actual tool/container/namespace execution occurred here. No hosted workflow was dispatched or retried. Review repair cycles zero / review rounds zero for this new task.

## 4. Verify

Targeted first-party suite: **PASS**, 36 tests, exit 0. Command `python3 -I -B -m unittest discover -s spikes/mutation-runner -p test_*.py -v`; actual output `/home/hermes/reviews/Rikuri-PI/mutation-diagnostics-20261204/targeted.log`. Existing tests remain unmodified; the new diagnostic cases are in `test_diagnostics.py`. No real mutation execution is asserted.

Unchanged full gate: **PASS**, 15 steps, exit 0; command `. "$HOME/.cargo/env" && scripts/quality/full-gate.sh`; actual 797-line log `/home/hermes/reviews/Rikuri-PI/mutation-diagnostics-20261204/full-gate.log`. Untracked test/record dispositions from the scrap sweep: both are task-owned additions included in this PR. Local links and whitespace checks pass. Exact PR-head CI and independent review remain pending. Preparation fixtures cannot prove the original failure cause or authorize another run.

## 5. Close Out

IN PROGRESS — diagnostics-only preparation. The prior experiment remains BLOCKED; E2, #58 mutation/correction review, S00.13 and Stage 00 remain open. No next hosted job has been authorized or started.
