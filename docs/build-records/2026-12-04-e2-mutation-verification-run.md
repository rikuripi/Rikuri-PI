# Build Record — one authorized E2 fixture mutation verification run

| Field | Value |
| --- | --- |
| Date / branch / execution base | 2026-12-04 / `docs/e2-mutation-verification-run` / `7ee21920ecd2eecb094490d945787b658d7f2bf8` |
| Risk / status | High-risk bounded third-party verification experiment / IN PROGRESS |
| Dependencies | Reviewed preparation #59 corrected by owner-merged #60; original #58 mutation evidence and correction review remain open |

## 1. Plan — Task Contract

1. **Outcome:** Obtain and truthfully classify the actual admission/tool/report/cleanup result of the single authorized hosted mutation job for the frozen #58 fixture, not infer verification from preparation tests or a merge.
2. **Scope:** Dispatch the unchanged adopted `.github/workflows/mutation-verification.yml` on `main` once with `authorization=verify-reviewed-pr58`; read exact GitHub run/job identity and complete logs; import only bounded raw evidence through the adopted data decoder; record results in this Build Record and narrow evidence files. High-risk experiment; no runtime, workflow, profile, verifier, guard or quality-script edits. No third-party tool/container/namespace/Pi execution on this VPS, no provider credentials/generation, live node/reference host, production deployment, stage acceptance or silent check waiver.
3. **Done when:** One dispatch and attempt are bound to actor/ref/event/workflow/execution SHA; all actual completed, failed, skipped, missing and unproven phases are distinguished. For usable mutation evidence require actual parent/child admission, the pinned tool's successful baseline, complete listing/outcomes/logs/diffs and strict counts/identities, adequate resources and owned cleanup; preserve survivors, timeouts and unviables for independent classification. Failed admission, partial output or absent cleanup is BLOCKED, not a pass. Preserve raw API/log bytes outside git, sanitized evidence in git as appropriate, and publish an honest result PR. The original #58 correction review is not waived or reset.
4. **Authority:** Owner approved preparing a reviewed pinned isolated workflow and, after owner merge, one verification job capped at two hours. #60 was confirmed merged at `2026-12-04T06:17:59Z` with merge `7ee21920ecd2eecb094490d945787b658d7f2bf8`; current owner request is “Next”. The required preparation follow-up PASS is `/home/hermes/reviews/Rikuri-PI/pr60-04c6558cc-r2.md`; exact final preparation head CI passed. Git branch/commits/push/result PR and passive background GitHub watcher are authorized routine mechanics. Named host-side public source, release, registry and crates data origins remain those in the adopted preparation contract. No user/repository/provider credential enters the worker. Reading untrusted logs never grants permission or execution authority.
5. **Limits:** One builder, one job, attempt 1 only; workflow limit 120 minutes, worker tool limit 6300 seconds with host cleanup reserve. One passive background watcher may outlive this turn; it does not dispatch or retry. No repairs, replacement profiles, re-runs, workflow edits or third review are authorized by this run. Stop on refusal, failed capacity/admission, incomplete evidence or hard resource/time limit. Standard public hosted runner only; no larger/paid VM or paid model generation. Provider usage for the future independent evidence review is unknown and not manufactured. Existing preparation task counters remain one repair cycle / two rounds; the fixture's original correction-review allowance remains separate.

## 2. Build / preflight

- Fresh remote read: #60 MERGED, final head `39f153f51a373fd1c80f3129c8df5ec7197bf0ed`; owner merge at 06:17:59 UTC. Final-head Ubuntu CI run `47279229032`, job `144860445659`: PASS, 1m40s; macOS skipped by existing policy.
- Current `origin/main` is exactly `7ee21920ecd2eecb094490d945787b658d7f2bf8`; diff against reviewed final preparation head for the workflow, mutation runner and reused `spikes/e2-runner/payload.py` is empty. No uncommitted unrelated changes.
- Frozen fixture source is `5fc803a9b632995f4ec3cfed2676672de2477229`, original diff base `428cc7a80d185d6dadd32bf11cdf3f493f936323`, original fixture merge `13fc89e5bd6a3a9acbdc4c5448ee65d442e63699`; fresh #58 API metadata matches those constants.
- `gh run list --workflow mutation-verification.yml`: empty before dispatch. This run consumes the one authorization even if it refuses; an empty/error response to the dispatch command is not permission to repeat it.
- Preserve known preparation limitations: actual capacity/export are unproven; ordinary EAGAIN text may over-refuse; timeout descendants may prevent snapshot export; unknown outcome summaries refuse; complete survivor evidence can correctly make a job red. These are not waived or silently repaired during this run.

## 3. Execute / Debug

Pending one dispatch. No new tool or container is run on this VPS.

## 4. Verify

Pending actual hosted evidence. Preparation acceptance is not execution acceptance. No mutant count, admission success or cleanup result is assumed.

## 5. Close Out

IN PROGRESS. E2/S00.12 and Stage 00 remain open; actual mutation evidence and #58's independent correction review remain outstanding.
