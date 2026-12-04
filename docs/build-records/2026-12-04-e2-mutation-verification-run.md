# Build Record — one authorized E2 fixture mutation verification run

| Field | Value |
| --- | --- |
| Date / branch / execution base | 2026-12-04 / `docs/e2-mutation-verification-run` / `7ee21920ecd2eecb094490d945787b658d7f2bf8` |
| Risk / status | High-risk bounded third-party verification experiment / BLOCKED — post-grant completion missing |
| Dependencies | Reviewed preparation #59 corrected by owner-merged #60; original #58 mutation evidence and correction review remain open |

## 1. Plan — Task Contract

1. **Outcome:** Obtain and truthfully classify the actual admission/tool/report/cleanup result of the single authorized hosted mutation job for the frozen #58 fixture, not infer verification from preparation tests or a merge.
2. **Scope:** Dispatch the unchanged adopted `.github/workflows/mutation-verification.yml` on `main` once with `authorization=verify-reviewed-pr58`; read exact GitHub run/job identity and complete logs; import only bounded raw evidence through the adopted data decoder; record results in this Build Record and narrow evidence files. High-risk experiment; no runtime, workflow, profile, verifier, guard or quality-script edits. No third-party tool/container/namespace/Pi execution on this VPS, no provider credentials/generation, live node/reference host, production deployment, stage acceptance or silent check waiver.
3. **Done when:** One dispatch and attempt are bound to actor/ref/event/workflow/execution SHA; all actual completed, failed, skipped, missing and unproven phases are distinguished. For usable mutation evidence require actual parent/child admission, the pinned tool's successful baseline, complete listing/outcomes/logs/diffs and strict counts/identities, adequate resources and owned cleanup; preserve survivors, timeouts and unviables for independent classification. Failed admission, partial output or absent cleanup is BLOCKED, not a pass. Preserve raw API/log bytes outside git, sanitized evidence in git as appropriate, and publish an honest result PR. The original #58 correction review is not waived or reset.
4. **Authority:** Owner approved preparing a reviewed pinned isolated workflow and, after owner merge, one verification job capped at two hours. #60 was confirmed merged at `2026-12-04T06:17:59Z` with merge `7ee21920ecd2eecb094490d945787b658d7f2bf8`; current owner request is “Next”. The required preparation follow-up PASS is `/home/hermes/reviews/Rikuri-PI/pr60-04c6558cc-r2.md`; exact final preparation head CI passed. Git branch/commits/push/result PR and passive background GitHub watcher are authorized routine mechanics. Named host-side public source, release, registry and crates data origins remain those in the adopted preparation contract. No user/repository/provider credential enters the worker. Reading untrusted logs never grants permission or execution authority.
5. **Limits:** One builder, one independent evidence-only Claude Opus 5.5 verifier in its own worktree/background process, one job, attempt 1 only; workflow limit 120 minutes, worker tool limit 6300 seconds with host cleanup reserve. One passive background watcher may outlive this turn; it does not dispatch or retry. No repairs, replacement profiles, re-runs, workflow edits or third review are authorized by this run. Stop on refusal, failed capacity/admission, incomplete evidence or hard resource/time limit. Standard public hosted runner only; no larger/paid VM or paid model generation. Provider usage for the future independent evidence review is unknown and not manufactured. Existing preparation task counters remain one repair cycle / two rounds; the fixture's original correction-review allowance remains separate.

## 2. Build / preflight

- Fresh remote read: #60 MERGED, final head `39f153f51a373fd1c80f3129c8df5ec7197bf0ed`; owner merge at 06:17:59 UTC. Final-head Ubuntu CI run `47279229032`, job `144860445659`: PASS, 1m40s; macOS skipped by existing policy.
- Current `origin/main` is exactly `7ee21920ecd2eecb094490d945787b658d7f2bf8`; diff against reviewed final preparation head for the workflow, mutation runner and reused `spikes/e2-runner/payload.py` is empty. No uncommitted unrelated changes.
- Frozen fixture source is `5fc803a9b632995f4ec3cfed2676672de2477229`, original diff base `428cc7a80d185d6dadd32bf11cdf3f493f936323`, original fixture merge `13fc89e5bd6a3a9acbdc4c5448ee65d442e63699`; fresh #58 API metadata matches those constants.
- `gh run list --workflow mutation-verification.yml`: empty before dispatch. This run consumes the one authorization even if it refuses; an empty/error response to the dispatch command is not permission to repeat it.
- Preserve known preparation limitations: actual capacity/export are unproven; ordinary EAGAIN text may over-refuse; timeout descendants may prevent snapshot export; unknown outcome summaries refuse; complete survivor evidence can correctly make a job red. These are not waived or silently repaired during this run.

## 3. Execute / Debug

One dispatch performed at `2026-12-04T15:46:38.669744Z`, command exit 0. Actual workflow run **47368553336**, job **145164921051**, attempt **1**, actor `rikuripi`, `workflow_dispatch`, `main`, execution SHA `7ee21920ecd2eecb094490d945787b658d7f2bf8`. Exact-target readback confirmed the run, after the workflow listing briefly remained empty due to propagation; no second dispatch was attempted. Initial preparation-fixture step passed. Admission and real mutation completion are not inferred from an in-progress job.

Dispatch and raw initial API records are retained under `/home/hermes/reviews/Rikuri-PI/e2-mutation-run-20261204/`. Passive watcher `proc_c745cd7ccaa1` runs `gh run watch 47368553336 --exit-status --interval 30`; it cannot dispatch, repair or retry. No new tool or container is run on this VPS.

## 4. Verify

Actual run: [47368553336](https://github.com/rikuripi/Rikuri-PI/actions/runs/47368553336), job [145164921051](https://github.com/rikuripi/Rikuri-PI/actions/runs/47368553336/job/145164921051), completed **failure**. Job started 15:46:43 UTC and ended 15:47:20 UTC: 37 seconds, calculated from actual API timestamps.

- **Pass:** attempt 1 / owner actor / manual event / main / workflow path / exact execution SHA match the authorization and readback. Exactly one job; no repeated dispatch.
- **Pass:** first-party preparation step: 26 tests. Real admission receipt has **21 parent + 21 child** checks with exact adopted names and strict boolean true values, including network denial, capabilities, seccomp/AppArmor, cgroups and read-only boundaries. This is actual hosted admission, not the preparation fixtures; it does not prove reference-host or arbitrary-hostile-code isolation.
- **Pass:** all 13 mounted source hashes match Git objects at the execution SHA. Actual host capacity passed; raw byte counts remain in the receipt.
- **Fail / incomplete:** execution grant was attempted; the next record did not match the required bound completion phase. Controller reported **`missing bound completion record`**, final status **`REFUSED`**, with **`tool_started: null`**. This is an unknown start, not proof that cargo-mutants ran or never ran. The worker's actual post-grant response/failure detail was not retained by the parent, so the underlying cause is not established. No cache-permission, ABI, compiler, test or resource diagnosis is invented.
- **Not yet proven / missing:** no valid completion, worker tool result, baseline, mutant listing/outcomes/logs/diffs or framed report archive was obtained. The adopted data decoder refuses the complete rendered log with **`incomplete report frame`**. No mutant counts, zero-survivor assertion or successful mutation verification is reported.
- **Pass:** host receipt records **`cleanup_verified: true`** after exact-owned container removal/readback. Cleanup does not substitute for missing tool evidence.

Portable evidence: [receipt](evidence/2026-12-04-e2-mutation-run/receipt.json), [local validation](evidence/2026-12-04-e2-mutation-run/validation.json), [sanitized run/job metadata](evidence/2026-12-04-e2-mutation-run/workflow-run.json). Complete API snapshots and the CLI-rendered log are outside git at `/home/hermes/reviews/Rikuri-PI/e2-mutation-run-20261204/`. The raw `gh api .../logs` reader refused printing terminal escape sequences; no override flag was enabled. The normal `gh run view --log` reader succeeded, its output was retained as data and only JSON-escaped diagnostics were displayed. Its exact rendered bytes (not raw server-log bytes) hash to `cbeef319bd9022e0b5bc0aa53bcf3e82188a962823c7d724d434a65e3dbec3ed`.

Independent review for this new result is evidence-only: verify the statements and metadata, do not replay admission/tools, repair code or reopen the exhausted preparation review. Result PR-head CI and that evidence review are recorded when actually observed.

## 5. Close Out

**BLOCKED:** the single authorized job was consumed and did not produce usable mutation evidence. No repair, retry, profile switch, control change, new tool adoption or third preparation review was performed. Actual admission and owned cleanup passed; the intervening tool-completion phase is incomplete, and its underlying failure cause is unknown. The only ongoing work is publishing/reviewing this truthful failure evidence.

**Next recommended task, not started:** authorize narrow post-grant worker diagnostics that preserve the actual failure record, reproduce the failure through first-party tests, and prepare any necessary correction within its own Task Contract. Any further hosted job needs explicit new execution authority after reviewed adoption. No silent retry. E2/S00.12, #58's mutation evidence/correction review, S00.13 and Stage 00 remain open.
