# Build Record — replace yanked pin-project-lite lock entry

| Field | Value |
| --- | --- |
| Date | 2026-12-03 |
| Branch | `fix/pin-project-lite-yanked` |
| Base | `7baf7b6afd89da4bbb9e6d81781a3dc4b8395993` |
| Related failure | PR #49 Ubuntu run `47023793838`, dependency gate |
| Status | LOCALLY VERIFIED — task-PR head CI/merge and PR #49 recheck pending |

## 1. Plan — Task Contract

1. **Outcome:** Restore the unchanged dependency policy's green result by replacing the existing yanked `pin-project-lite 0.2.17` lock entry with the smallest admissible compatible patch, without changing application behavior, dependencies or controls beyond that package's version/checksum.
2. **Scope:** Existing transitive dependency maintenance: `Cargo.lock`, this Build Record and non-executable evidence under `docs/build-records/evidence/2026-12-03-pin-project-lite/`. No Cargo.toml/direct dependency/feature/toolchain/application/schema/control/CI/policy change, new package, Pi execution, isolation workaround, host security change or unrelated update. Initially routine: lock-only existing-package patch and evidence, with exact source/target impact checked before selection; re-tier/stop if the actual candidate changes protected/runtime boundaries beyond this scope.
3. **Done when:** The existing dependency checker is observed red before the fix on the exact yanked version; primary registry/source/checksum/license/dependency review supports the replacement; Cargo changes only that package's version/checksum with the graph otherwise identical; unchanged dependency gate turns green; an independent verifier checks diff/risk/source/targeted tests and runs the full gate once on the final fix; actual task-PR head Ubuntu CI passes; normal eligible merge is read back. PR #49 is rechecked after the dependency fix without mixing its original host-admission task into this fix. No E2 or stage completion is claimed.
4. **Authority:** Owner: “Next, yes” to the explicit dependency-maintenance task. This host has no live node and AGENTS.md permits the gate directly. One task branch, scoped Cargo update/test/review/commit/push/PR and routine eligible merge; one read-only independent verifier, no parallel builders. Approved fetch destinations: official crates.io sparse index/static archives, GitHub upstream source/releases and RustSec advisory data used by the existing gate. Inspect the candidate archive/source before its code is built; no third-party installer or lifecycle hook. Normal trusted workspace Cargo/gate entry points only. No raw secret files, account changes, sudo, containers, namespace retry or deployment. Do not merge any high-risk change or bypass protection.
5. **Limits:** One dependency fix; two repair cycles/two review rounds maximum. No separate time/cost budget configured; preflight `2026-12-03T03:06:33Z`, report actual observed window and resource limits; model-token/monetary use unknown. No experimental model spend. No new Foundation item/optional benchmark starts from completion.

### Investigation and falsifiable hypotheses

1. **Registry yank (highest likelihood):** the unchanged lock pins a now-yanked archive; live sparse index and the local unchanged checker should independently report it. CI already reports exactly `error[yanked]` for 0.2.17.
2. **Stale CI registry/advisory cache:** live index would say not-yanked and a fresh local checker would pass. Reject this hypothesis if the fresh primary index also marks the version yanked.
3. **Checker/configuration regression:** registry and ordinary cargo-deny results would disagree with the wrapper. Trace wrapper execution and verify policy unchanged before changing anything; do not loosen `yanked = "deny"` or add ignores.

### Characterization / impact

- Clean fetched main at base; PR #49 is OPEN and red at dependencies. Exact CI failure already read. Current Rust/cargo 1.98.1, cargo-deny 0.20.2 and gitleaks available. No competing dedicated dependency PR returned.
- `dependency-check.py` normal entry point delegates to `cargo deny --locked check`; deny.toml keeps `yanked = "deny"`, `ignore = []`, one-day advisory freshness. No gate edits necessary or authorized.
- Primary index `https://index.crates.io/pi/n-/pin-project-lite` reports both 0.2.17 and 0.2.18 yanked; 0.2.19 is the first subsequent non-yanked patch. All report Rust 1.37. Candidate 0.2.19 registry checksum: `f120c8d5021b34abd2f2ffd7ee96687cbcd6c54a3e68d86b6169f4a5cd480ffe`. This is candidate metadata, not permission to skip source review.
- Read-only host-policy inspection for the owner's question found `kernel.unprivileged_userns_clone = 1` and `kernel.apparmor_restrict_unprivileged_userns = 1`. The earlier uid-map permission failure is real; these values do not prove its precise cause. No host setting changed or admission retried.

## 2. Build — red phase, before lock edit

- Existing shared cache initially made the unchanged checker pass. `cargo deny fetch index` returned 0 but that cached sparse entry still marked 0.2.17/0.2.18 not-yanked and lacked 0.2.19. Those passes are retained as stale-cache observations, not current-registry acceptance: [initial check](evidence/2026-12-03-pin-project-lite/initial-cache-dependencies.json), [after nominal refresh](evidence/2026-12-03-pin-project-lite/warm-cache-after-refresh.json).
- Prepared one task-owned **empty public Cargo cache**, without deleting/changing another cache. With `CARGO_HOME=/home/hermes/.hermes/cache/scratch/pin-project-lite-fresh-cargo-20261203`, the unchanged `python3 scripts/quality/dependency-check.py` returned **exit 1**, `error[yanked]`, exactly `pin-project-lite 0.2.17`; bans/licenses/sources were ok. [Real red output](evidence/2026-12-03-pin-project-lite/red-fresh-cache.json). Registry/cache comparison confirms the source of the discrepancy: [metadata receipt](evidence/2026-12-03-pin-project-lite/registry-and-cache.json). This fresh cache is used for subsequent verification; no gate or policy is weakened.
- Downloaded official 0.2.17/0.2.19 archives **as data only**, checked complete archive SHA-256 against primary registry checksums, rejected archive symlinks/path traversal and inspected manifests, license, change log and library source diff before any build. Both are Apache-2.0 OR MIT, Rust 1.37, no build.rs/proc-macro/normal dependency addition. Upstream commit identities and archive paths in [source review](evidence/2026-12-03-pin-project-lite/source-review.json).
- Upstream 0.2.19, dated December 2, fixes pin-projection/drop parsing checks (including incompatible PinnedDrop/project_replace and cfg-disabled/unsized cases); 0.2.18 is also yanked. No code copied from upstream into the application and no upstream test/dev-dependency runner/install script executed.
- `cargo tree --locked --target all -i pin-project-lite` places the package under futures-util → js-sys, reached through sqlite-wasm-rs and web-time. On the current Linux target, `cargo tree --locked -i pin-project-lite` says “nothing to print.” This is a target-wide lock policy failure, not evidence of a Linux runtime pin-projection execution. The routine lock-only tier remains: no protected contract/code change, no new package, schema or behavior on the reference target. The independent verifier checks this classification.
- The first staged whitespace check rejected cargo diagnostic line-art trailing spaces. Repair cycle 1 wraps the captured output in JSON rather than stripping evidence or weakening whitespace policy; no test code/baseline changed.
- No lock edit has occurred at this red checkpoint; commit the real red evidence before the separate fix commit. Existing gate is the regression oracle; no new test/policy or expected baseline needs modification.

### Minimal fix / green phase

- Red evidence committed separately at `ec478b2d25a0f7ca0711b25f884fcd1bdf882820` before the lockfile repair.
- `CARGO_HOME=<same fresh task cache> cargo update -p pin-project-lite --precise 0.2.19` changed only `pin-project-lite` version/checksum. [Semantic lock comparison](evidence/2026-12-03-pin-project-lite/lock-comparison.json) proves every other package/field identical; no new package/direct dependency or feature/toolchain change.
- The **same unchanged checker and same fresh cache** now return exit 0: advisories, bans, licenses and sources ok. [Green capture](evidence/2026-12-03-pin-project-lite/green-fresh-cache.json). Existing unmatched license allowances and duplicate hashbrown warnings remain warnings; they were not suppressed.
- No test/control/baseline changes. Independent local verification subsequently passed (below); current-head PR CI and merge remain pending. Targeted green alone was not treated as completion.

## 3. Debug

Confirmed root cause: registry withdrawal of the exact locked 0.2.17 selection under the existing deny-yanked policy. Fresh-index checker and CI agree. A separate stale-cache observation explains the first local false-green; a nominal index fetch did not refresh its cached entry. No cache-freshness control is changed here. The old-version refusal remains intact; no ignore entry or exclusion is introduced. The larger warmed-cache freshness issue is separately owned follow-up, not authorization to redesign the gate in this task.

## 4. Verify

- **Pass:** live primary registry/archive integrity/license/source/target review, fresh-cache red before fix and fresh-cache green after fix, and parsed lock-graph identity except the intended version/checksum.
- **Fail (expected red):** old 0.2.17 under the unchanged deny-yanked gate, both PR #49 CI and the fresh local cache. Warm-cache green is explicitly not accepted as evidence of current-registry health.
- Independent verifier: one pass per `.claude/agents/verifier.md`/REVIEW.md; run full gate once with `CARGO_HOME=/home/hermes/.hermes/cache/scratch/pin-project-lite-fresh-cargo-20261203`, direct on this no-node host. Mutation testing N/A: no authored Rust or protected-branch condition changes. No test/baseline changes need justification because none occurred.
- **Independent PASS:** one read-only verifier pass, no Important findings. [Durable full report and complete gate capture](evidence/2026-12-03-pin-project-lite/independent-verification.json). The actual existing local full gate ran exactly once under the named fresh cache and returned exit **0**, `RESULT: PASS (15 steps)`, including guard tests, both clippy configurations, workspace tests, smoke, crash matrix, current dependency policy, secrets and scrap. Parent read the report and complete log markers; all 15 gate PASS markers verified. Mutation testing remains N/A because no Rust source/conditions changed. The warmed-cache Nit is separately recorded, not repaired here.
- Final post-review edits are receipt/Build Record text only; Cargo.lock and all executable inputs remain the reviewed snapshot. Therefore no duplicate local full-gate run. The actual PR head's Ubuntu gate must also pass before eligible merge. Any remaining failure is reported, never skipped. Closure receipts are recorded on the PR without an evidence-commit loop.

## 5. Close Out

Local fix and independent verification complete; remote head CI/merge and PR #49 recheck still pending. E2 remains blocked on its separate host-isolation prerequisite. A dependency fix does not qualify a worker, alter Pi placement, close Stage 00 or authorize host changes. Task-owned initial plaintext logs were replaced by JSON captures solely to preserve diagnostic whitespace under the existing whitespace gate; no user data or unrelated cache was deleted. No experimental model spend; parent/reviewer token use and monetary cost unknown. Preflight was `2026-12-03T03:06:33Z`; final observed duration is reported in the PR receipt.

### Separately owned follow-up, not started

The existing warmed sparse-index cache still described yanked old versions as non-yanked even after a nominal fetch. Owner: product owner / build-maintenance owner; proposed admission: a separate current Stage 00 gate-cache freshness task if selected, with its own control-change authority and tests. No such gate/control work is authorized or started here. This patch is verified against fresh primary data and actual PR CI, not that misleading warmed cache.
