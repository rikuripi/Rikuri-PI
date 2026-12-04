# Build Record — isolated mutation verification CI preparation

| Field | Value |
| --- | --- |
| Date / branch / base | 2026-12-04 / `ci/isolated-mutation-verification` / `13fc89e5bd6a3a9acbdc4c5448ee65d442e63699` |
| Risk / status | High-risk new verification workflow/tool adoption / IN PROGRESS — preparation only |
| Dependency | PR #58 merged at `13fc89e5bd6a3a9acbdc4c5448ee65d442e63699`; mandatory mutation evidence and its correction review remain open |

## 1. Plan — Task Contract

1. **Outcome:** Prepare a pinned disposable, credential-free, network-denied mutation worker capable of running the repository-required cargo-mutants check against the frozen PR #58 target, without executing new third-party tooling on this VPS.
2. **Scope:** One new independent manual `.github/workflows/mutation-verification.yml`; first-party orchestration/admission/strict-result tests and source/runtime/tool review data under `spikes/mutation-runner/`; this record and narrow navigation as needed. Reuse the adopted Docker inspection/admission pattern, not a new sandbox platform. No existing required CI, verifier definition, guard, quality script, branch setting or runtime/model path is changed. No Pi, provider, node/reference-host access, production deployment, cargo-mutants install/execution or container/namespace operation on this VPS. Source artifacts/image layers may be downloaded and inspected strictly as data.
3. **Done when:** Official tool source/provenance/license/dependency graph/side effects and exact binary/image identities are reviewed; fail-closed host entry and exact resource/mount/environment profile require first-party parent/child admission before tool execution. The actual target and base are pinned and checked against PR #58. Dependencies are fetched only as data from named public origins, then the tool and tests run offline in the admitted worker. Reports preserve baseline, all outcomes, unviable/timeouts and logs without manufacturing success; missing/incomplete evidence is not a pass. First-party red/green tests, real ordinary-host refusal, unchanged gate/checks, one independent high-risk review and actual PR-head CI pass. Publish for owner merge, not agent merge.
4. **Authority:** Owner answered **“Approve isolated mutation CI task”** to preparing a separately reviewed pinned GitHub Actions runner and, after owner merge, **one** verification job capped at two hours. This authorizes the new workflow/tool-review preparation, task branch/files/commits/push/PR and one independent Anthropic Claude Opus 5.5 verifier in its own worktree/background process. The one future dispatch is only after owner adoption of the reviewed workflow; no other experiment is released. Named data origins: official sourcefrog/cargo-mutants and Rust/Docker-library GitHub/raw/release assets; Docker registry/auth metadata; static.rust-lang.org and public crates.io/static.crates.io/index.crates.io metadata/archive fetches; official Debian package metadata. No user credential or repository secret enters the worker; checkout credentials are not persisted.
5. **Limits:** One builder, one verifier; two repair cycles/two review rounds. Initial preparation window `2026-12-04T03:40:00Z`–`04:40:00Z`. Owner renewed continuation at the next-step request after merging #58; continuation is bounded to `2026-12-04T04:33:00Z`–`05:33:00Z`. This does not reset repair/review counts. If blocked, retain exact candidate/source evidence and ask rather than invent a runner. Future single standard hosted verification job maximum 120 minutes, no paid VM/larger runner/provider generation; parent/verifier cost unknown. New tool remains unexecuted until admitted CI. Stop on permission refusal, missing pinned candidate or failed admission; no alternate unrestricted-host execution, silent runtime switch or check waiver.

## 2. Build

Owner merged #58 at 2026-12-04T04:25:27Z, then said “Ok let's go to the next step”. Continue this same runner preparation, not a new implementation task: verify the exact merged PR identity and source diff, and require its merge commit to be an ancestor of the adopted workflow checkout. Preserve `BASE=428cc7a80d185d6dadd32bf11cdf3f493f936323` and `TARGET=5fc803a9b632995f4ec3cfed2676672de2477229`; a merge is not a waiver of mutation verification. Update this task branch to the merged main base without altering the fixture. No new experiment dispatch before owner adoption.

Historical preflight: PR #58 was draft at `5fc803a9b632995f4ec3cfed2676672de2477229`, based on `428cc7a80d185d6dadd32bf11cdf3f493f936323`. Initial tool inventory identifies upstream cargo-mutants v27.1.0, immutable source `8ab1dc786a1f61a4e370416cc6c68b81a704e917`; Linux release asset advertises SHA-256 `dfe6dc37d0342c891d2829b5a695aa57c2d0edecef7e7d0399a30cc6e206411e`. This is metadata, not yet candidate execution/adoption.

**Protected-path risk note:** a new manual verification workflow is the separately authorized controls change. Existing CI/verifier/guard gates are not edited or bypassed. Required mutation scope and all reported outcomes remain visible; no new code path may infer a pass from ordinary CI alone.

## 3. Debug

Vertical first-party red/green witnesses were observed for absent context validation, outcome validation, archive import, fixed-profile constructor, real worker/controller refusal, native-log transport, exact merged-PR binding, failure-safe report/pipe cleanup, ambiguous grant delivery, timestamp completion typing, duplicate/nonfinite JSON, resource exhaustion, public-host capacity, four-way full-workspace sizing, and stopped-init/no-other-PIDs export validation. The sparse PAX fixture initially expanded successfully instead of refusing; it now refuses before writing. Later cases explicitly named characterization were not claimed as separate red runs. Initial missing-module/function errors demonstrate missing APIs, not independent coverage of every internal branch.

Test-definition changes: resource assertions changed from the unadopted serial 4-GiB prototype to the explicit 12-GiB/four-CPU candidate so each mutant still runs the real 45-second integration test inside the two-hour job. This is not a skipped test or narrower mutation scope. Export changed before execution because Docker documents cp cannot export tmpfs: host stops init only, a first-party exec exporter rechecks the envelope and stable process snapshot, then the pinned image's GNU tar streams the evidence. No runtime admission is claimed by these fixtures.

No new tool, installer or container was run here. Review repair cycles zero; review rounds zero. The earlier first-party construction regressions are recorded, not disguised as independent runtime evidence.

## 4. Verify

First-party targeted suite: see `/home/hermes/reviews/Rikuri-PI/mutation-runner-20261204/targeted-final.log` for the actual command output. Real controller and worker ordinary-host entries refuse without network/container/tool operations. The exact 3,233,206-byte release archive passes both archive and ELF hashes through the real data validator; the frozen Git source archive imports 358 regular files / 4,218,880 archive bytes. This is static data processing, not executable admission.

The release source/license/204-package lock graph (391 edges) and all 202 registry package/version advisory queries were inspected; zero query errors, one Windows-specific low-severity atty advisory through nutmeg. This is not a complete native/OS SBOM or universally advisory-free claim. ELF version-needs requires GLIBC 2.39. The verified Trixie layer package database records libc 2.41 and Python 3.13; Bookworm was rejected before execution. Static source/artifact/package evidence remains outside git at `/home/hermes/reviews/Rikuri-PI/mutation-runner-20261204/`; portable inventory/hashes are in `spikes/mutation-runner/preparation-review.json`.

Unchanged full gate, local links, PR-head CI and independent review are recorded below when actually observed. Preparation fixtures are not actual mutation evidence. New image/tool profile must be admitted before its one authorized future run; #58's correction review remains separate. Actual hosted execution/export/ABI/complete-budget qualification is NOT YET PROVEN, intentionally deferred until owner workflow adoption.

- **Pass:** `python3 -I -B -m unittest discover -s spikes/mutation-runner -p 'test_*.py' -v`: 24 tests, exit 0. These include real ordinary-host refusal, positive static-data/fixture validation and the sparse-archive regression, not actual hosted admission.
- **Pass:** unchanged `scripts/quality/full-gate.sh`, once on the staged implementation, exit 0 / 15 steps; log `/home/hermes/reviews/Rikuri-PI/mutation-runner-20261204/full-gate.log` (800 lines). Code/workflow manifest SHA-256 `9aafd9440c961b616e31f576ec80005466811ce6f0e61643988c8a93f04a3118`; per-file manifest stored alongside the log. Only this evidence record changed after the gate.
- **Pass:** 5 local Markdown references resolve; workflow and review JSON parse; `git diff --cached --check` passed. No existing required CI, guard, verifier, quality script, Rust runtime or test was modified.
- **Pending:** actual new PR-head CI and independent preparation review. No merge or dispatch approval is inferred from local checks.

## 5. Close Out

Pending owner high-risk adoption. No cargo-mutants result, PR #58 approval or E2/stage completion is claimed.
