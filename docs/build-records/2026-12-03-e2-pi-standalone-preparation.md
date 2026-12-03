# Build Record — resume pinned standalone Pi E2 preparation

| Field | Value |
| --- | --- |
| Change | Prepare the exact reviewed standalone candidate's contained E2 harness |
| Date | 2026-12-03 |
| Author / agent session | Hermes; one builder plus the standing independent verifier |
| Branch / base | `spike/e2-pi-standalone` / `fcb59cb71c8e5febdc97f09f7c60b7f261fa01f7` |
| Stage Gate | Foundation-0 Stage 00, S00.12 / E2 preparation only |
| Related requirement | Architecture §13.1; existing E2 runner admission and PR #54 artifact assessment |
| Status | DONE — preparation published and independently verified; awaiting owner merge; execution not authorized |

## 1. Plan — Task Contract

1. **Outcome:** Give the owner a complete, test-backed, manual-only harness for actual pinned Pi tool/result/cancellation verification after admission of its exact contained profile.
2. **Scope:** High-risk experiment preparation: `spikes/e2-pi/` first-party archive reader, bounded broker, admission payload, RPC worker, controlled provider/tool extension and tests; a separate manual `.github/workflows/e2-pi.yml`; this record and a Stage 00 progress note. Existing required CI, Python smoke profile, guards/quality scripts and production crates remain unchanged. The old hold evidence and quarantined prototypes remain intact. No Node/npm distribution adoption or source dependency override; no Pi/Bun/third-party package execution, installer, Docker/socket or namespace operation on this VPS; no merge, dispatch, paid generation/provider credential, live node, reference-host qualification or stage closure.
3. **Done when:** Verify PR #54 owner merge and exact unchanged binary identity; record the owner's narrow reactivation. Implement a real fail-closed manual entry point with exact image/profile inspection before startup and first-party parent/child admission before Pi execution. Keep Pi, extension and children inside the same no-network envelope. Use a controller-owned Unix socket with peer/task/run binding, at most three synthetic model responses plus one cancellation acknowledgement, finite bytes/connections/deadlines and no provider key. Prepare actual Pi RPC tool/result trace, abort propagation and idle/shutdown checks without counting fixtures as live Pi evidence. Observe first-party red/green tests, real ordinary-host refusal, syntax/static checks, the unchanged repository gate, one independent review and required PR-head Ubuntu CI. Publish for owner merge; live profile/Pi/E2 results remain Not yet proven.
4. **Authority:** Owner: “Merged. Resume standalone preparation.” Verified PR #54 merged at `2026-12-03T20:16:01Z`. This lifts the advisory hold only for preparing archive SHA-256 `acb943e33e71fe6f4db786f869724d3f43fa20dccac5d6b6b7e0d7461831a2f0`; Node/npm remains held. Read public GitHub/raw/release assets, official runtime metadata and advisory data as data; named download destinations GitHub/raw/release-assets, registry.npmjs.org and official Docker metadata endpoints. First-party local unit/socket fixtures and preinstalled syntax tools, own commits/push/PR, and one independent verifier (which may run in its own task-owned worktree/background process) are authorized. No parallel builders. Proposed manual workflow preparation is authorized; its high-risk merge/adoption and later dispatch/Pi execution remain separate owner decisions. No host-security change or retry of the refused local namespace operation.
5. **Limits:** Fresh ninety-minute preparation window from `2026-12-03T20:17:23Z` to `2026-12-03T21:47:23Z`, inside the original E2 experiment bound. At most two repair cycles/two review rounds. No new paid runner/VM or experimental generation; parent/verifier cost unknown. Proposed standard hosted job ≤10 minutes; fixed UID/GID 65532, no network, read-only root/source/release, dropped capabilities, no-new-privileges, default seccomp/AppArmor, bounded CPU/memory/PIDs/tmpfs. No artifact/cache upload of worker data. Stop on permission refusal, failed safety checks or exhausted budget; never substitute fake Pi results.

### Acceptance and architecture check

- [x] Current behavior: Python-only hosted smoke passed; Pi never ran; PR #54 supplies candidate-specific static evidence, not runtime admission.
- [x] Placement for this experiment: full Pi and every child inside the envelope. No claim that flags alone remove its capabilities or qualify production placement.
- [x] Canonical state, auth/money, production interfaces, deletion/recovery and later-stage scope unchanged. Controlled model data and RPC records are synthetic fixture data only; grants cannot be escalated by prompt/model output.
- [x] Existing mechanism reused: pinned Python base, Docker restrictions and trusted first-party admission pattern; no new sandbox platform or host workaround.
- [x] First-party implementation complete; typed profile/data/trace validation, real fixture deadlines and budgets tested.
- [x] Real ordinary-host refusal and first-party allowed protocol/failure/cleanup fixtures exercised; hosted positive path remains execution-deferred.
- [x] Independent check and reviewed-head required CI pass; owner merge/dispatch boundary visible. Final receipt-only head CI is checked on the PR before handoff.

**I will know preparation works when** the real CLI refuses an ordinary host before temporary files, downloads, sockets or Docker; first-party fixture tests catch invalid profiles, wire data, grant/sequence/budget violations and RPC cancellation mistakes; and the complete future hosted path gates actual Pi execution on admission rather than containing a preparation stub or manufactured pass.

## 2. Build

Implemented a real future hosted path, not a controller stub: pinned bounded archive data reader; exact inspect-before-start profile; first-party parent/child admission and host execution acknowledgement before Pi; bounded JSON-lines RPC driver; one explicit credential-free provider/tool extension; and a peer/task/run/sequence/budget-bound host Unix socket fixture. Three synthetic model responses plus one observed-abort acknowledgement are the entire grant. Actual tool/abort event records are sanitized into a five-event trace; host validation requires the trace, four broker receipts, idle/zero-exit/non-OOM shutdown and owned-resource cleanup readback. The final future receipt explicitly does not close E2 or admit the reference host.

`runtime_profile.py` is deliberately not named `profile.py`, avoiding collision with Python's standard-library module. Existing admitted Python smoke code/profile and all required CI/guard/quality files remain unchanged. The original quarantine and historical review inputs remain intact. `preparation-review.json` binds fourteen freshly rechecked immutable Pi source files, the real archive reader's 235-member positive inspection and unchanged ELF SHA-256 `72aa83c6fbfb1ff3bf40a61251180f346cecd2ddff0f89e1da838aed679699bd`. The archive was not extracted/executed during reactivation.

**Protected-path risk note:** `.github/workflows/e2-pi.yml` is a new independent manual-only high-risk experiment workflow, explicitly in this Task Contract. It grants only contents read, disables checkout credential persistence, has a do-not-run default and owner/main/ref/manual-input guards, no artifact/cache uploads and a ten-minute job limit. It does not edit existing CI or relax its checks. Its adoption and actual dispatch remain owner decisions; no workflow has been dispatched here.

## 3. Debug

Not a production defect fix. New behavior used first-party red/green slices: missing controller/archive/profile/broker/RPC/worker/extension/workflow assertions failed before implementation; wrong-command acceptance, unowned-path deletion, non-stopping connection budget, cleanup after wire-close failure, duplicate model response acceptance, integer-as-boolean profile acceptance and missing actual trace each had observed failing regressions before correction. Cancellation acknowledgement was included in the combined ownership/sequence test; its initial red stopped at the ownership assertion, so that acknowledgement branch was first exercised on green. No separate acknowledgement red run is claimed. A missing test-only socket import and direct-test probe import dependency were corrected during initial construction. No failing test or control was weakened. Repair count before the frozen gate/review: zero.

Test changes after the initial slices added stricter negative cases, actual bounded trace assertions and a deadline/command-budget characterization; they do not replace live Pi evidence. The broker policy unit now registers cleanup for its never-started socket, eliminating a ResourceWarning. Admission validation accepts the required check set explicitly, rather than depending on the test loader's module path. Runtime-profile test references changed with the collision-avoiding file rename, without changing the independent inspection fixture's expected restrictions.

## 4. Verify

- `python3 -I -B spikes/e2-pi/test_e2.py -v`: **Pass**, 15 tests, 0.655 s at 2026-12-03T21:02:43Z. Includes the real ordinary-host controller/probe/worker refusal, real first-party subprocess/socket fixtures, strict profile/data/trace checks and cleanup failure handling. The Node fixture invoked by this suite passed its two tests. Subsequent final frozen-code checks are recorded below.
- `node --check` on all three first-party `.mjs` files: **Pass**; syntax only, not a Pi dependency import or runtime compatibility test.
- Verified PR #54 owner merge by readback: `MERGED`, `2026-12-03T20:16:01Z`, merge `fcb59cb71c8e5febdc97f09f7c60b7f261fa01f7`.
- Real pinned archive inspected by the first-party reader: **Pass**, 235 members, exact archive and ELF hashes. Fourteen public Pi source contents re-fetched from immutable commit and compared byte-for-byte: **Pass**; hashes in `spikes/e2-pi/preparation-review.json`.
- Frozen executable revision `12ac0427bafba0167a52c56de5e5ccac6aa55e0a`: `scripts/quality/full-gate.sh` **Pass**, 15 steps, exit 0; durable raw log `/home/hermes/reviews/Rikuri-PI/pr55-preparation/builder-gate.log` (787 lines; SHA-256 in sibling `manifest.json`). `git diff --check`, JSON/syntax checks and 52 local documentation link/anchor checks **Pass**. Final targeted suite: 15/15 in 0.735 s, no warnings. Independent verification and CI evidence follow below. The repository gate does not establish upstream/Pi behavior.
- Exact live Pi-profile admission, Pi tool/result/cancellation, production placement, S00.13 and Stage 00 closure: **Not yet proven**. No Pi/provider execution or manual dispatch occurred.

## 5. Close Out

**DONE: preparation only.** [PR #55](https://github.com/rikuripi/Rikuri-PI/pull/55) is published for the owner's high-risk merge. No dispatch, actual Pi execution or stage closure is authorized. Reverting it removes its new experiment files and restores its README/progress notes, without changing prior evidence or any deployed runtime.

Independent verifier: **PASS**, no Important finding, Claude Opus 5.5 (`anthropic`), 230 seconds, reviewed head `db846ef12d390fe1999a90dd3f8dca6da22d16b4`. Durable report `/home/hermes/reviews/Rikuri-PI/pr55-db846ef12-r1.md`; [posted report read back](https://github.com/rikuripi/Rikuri-PI/pull/55#issuecomment-7392443793). The verifier observed all 15 preparation tests, two Node tests, 107 guard tests, syntax, 52 documentation links/anchors and the real host refusal under syscall tracing. It independently repeated the full gate (Pass, 15 steps); the builder did not rerun it. Both full logs are now durable under `/home/hermes/reviews/Rikuri-PI/pr55-preparation/`, checksum-bound by `manifest.json`.

Reviewed-head required CI: **Pass**, Full gate (Ubuntu), 1m32s, [run 47203415992 / job 144600948893](https://github.com/rikuripi/Rikuri-PI/actions/runs/47203415992/job/144600948893); macOS skipped. The receipt-only follow-up changes no executable/profile/workflow files; its own final PR-head CI must also be observed green before handoff.

Non-blocking verifier notes and dispositions (no repair/review follow-up required):

1. New harness tests are not in required CI; the manual workflow runs them before execution. Kept explicit because changing required CI is outside scope; owner owns any later controls task.
2. Pi and worker share UID, so Pi could forge worker output via `/proc`. This is a driveability probe, not tamper-resistant measurement; host broker receipts and container state are independent but not proof of honest Pi internals. README now states this limit. Production measurement/placement needs its own approved design.
3. Scratch gate logs were non-durable: addressed by checksum-verified durable copies and the CI/report links above.
4. Socket/noexec/Bun/RPC compatibility remains live-unproven: retained as explicit stop conditions for the separately authorized run, not waived.

No new third-party dependency, provider credential, experimental generation, Docker/Pi/namespace operation on this VPS, host-security change or live-node access occurred. Parent/verifier cost is unknown; no experimental model spending was authorized. Preparation remains within its stated window; repair cycles zero, review rounds one. The next task, not started, is owner adoption followed by a separate explicit decision about one exact-profile hosted admission/Pi run.

## Skipped / Deferred / Resequenced

| Item | Disposition | Reason | Dependency impact | Owner | Reactivation / acceptance |
| --- | --- | --- | --- | --- | --- |
| Actual profile admission and Pi execution | DEFERRED | User authorized preparation only | E2 remains open | Owner | Reviewed owner merge plus explicit manual dispatch/execution authorization |
| Pi provider/model service and production placement | DEFERRED | This is a bounded synthetic controller-owned endpoint, not production `rikurid` | No production integration claim | Owner | Later approved implementation and live evidence |
| Upstream Node/npm repair/release | HELD | Separate affected distribution; private proposal already sent | Not used by this candidate | Upstream/owner | Upstream validation and new release |
| S00.13 / Stage 00 closure | DEFERRED | Separate reference-host/backend acceptance | Unchanged | Owner | Its own qualified probe, drill and owner decision |
