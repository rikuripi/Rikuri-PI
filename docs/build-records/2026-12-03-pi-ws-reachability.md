# Pi standalone ws reachability investigation and conditional upstream fix

## Task Contract

1. **Outcome:** Determine whether the pinned Pi v1.8.0 Linux x64 binary contains or reaches the ws implementation affected by GHSA-37g9-w4hg-h9qr, and prepare a minimal upstream fix if an affected shipped path is confirmed.
2. **Scope:** Foundation-0 S00.12/E2 dependency hold follow-up; high-risk security assessment. First-party static evidence and regression checks, this Build Record, and a narrowly scoped upstream dependency/code patch if warranted. Excludes executing Pi or third-party installers on this VPS, changing host protections or CI controls, lifting the owner hold, publishing releases, provider credentials/calls, and declaring E2 or Stage 00 complete. Preserve quarantined prototypes. Upstream contribution and security-reporting prerequisites must be respected.
3. **Done when:** Exact release asset identity is verified; source-to-artifact evidence distinguishes bundled contents, runtime resolution, reachability and exploitability; affected source/install paths are identified separately. If needed, a minimal patch has a recorded red-to-green regression at the affected seam, with unrun runtime checks explicitly marked Not yet proven. One independent review checks conclusions and any patch. Evidence-only Rikuri changes get link/anchor and whitespace checks plus the PR's required Ubuntu gate. An unmet upstream contribution/test prerequisite is reported as a blocker, not bypassed.
4. **Authority:** Owner request, “Investigate whether the binary is affected. Fix that upstream vulnerable code if found.” Read public GitHub/npm/Bun primary sources and the existing pinned archive; use trusted local static-analysis tools and execute first-party checks only. One Rikuri task branch `audit/pi-ws-reachability`; a separate upstream checkout/patch is permitted only for the explicitly requested upstream component, not unrelated repositories. Commit/push the task's evidence and open its own Rikuri PR. Prepare an upstream contribution only within maintainer contribution/security rules; no unsolicited security disclosure, repo-setting changes, release, merge or live Pi dispatch. One independent verifier; no parallel builders.
5. **Limits:** One investigation plus conditional minimal fix; at most two repair cycles and two review rounds. No Pi/experimental model or provider calls and no new paid infrastructure. The standing independent verifier is allowed by entry 4; its model cost, like the parent agent's cost, is reported as unknown unless measured. Report elapsed time. Stop the affected operation at any permission refusal; existing local namespace refusal remains in force. Do not make a new sandbox platform to rescue verification.

## Initial hypotheses

1. Bun substitutes its built-in `ws` compatibility module in the standalone binary; an npm lock match alone does not identify its runtime implementation.
2. npm ws 8.21.0 is actually bundled and reachable through a Pi WebSocket transport.
3. npm ws 8.21.0 is bundled but is not selected by the release runtime.

## Plan and acceptance

1. Verify the exact Linux release archive and decode its ELF/Bun module table without execution.
2. Trace both Codex and SDK WebSocket selection against immutable release/Bun source; compare the actual published Node package.
3. If affected code is shipped elsewhere, prepare a minimal existing-dependency update and verify its metadata through a real npm read-only entry point.
4. Record unproven runtime checks and upstream contribution prerequisites; run the first-party repository gate once and get the standing independent verifier.

**I will know this works when** the pinned artifact scanner distinguishes the two shipped distributions, rejects a wrong archive before parsing, and the source-lock regression plus npm's virtual dependency tree resolve the proposed fixed ws version without claiming an installation or rebuilt package passed.

**Risk note:** high-risk assessment, but no production execution path, sandbox, CI, quality script, guard, policy, or stage gate changes. The new first-party audit utility therefore gets the existing full repository gate once; the downloaded artifacts and proposed third-party fix are inspected as data only.

## Findings

### Linux x64 standalone candidate

- Exact archive SHA-256: `acb943e33e71fe6f4db786f869724d3f43fa20dccac5d6b6b7e0d7461831a2f0`; ELF SHA-256: `72aa83c6fbfb1ff3bf40a61251180f346cecd2ddff0f89e1da838aed679699bd`.
- Decoding the complete application module table yields three JavaScript modules and one QuickJS WASM file. All four application entries have zero bytecode and module-info bytes. The separate Bun builtin-bytecode flag is present; it is not silently counted as absent.
- No inspected npm ws implementation fingerprints occur in the application JavaScript. Positive evidence, not absence alone: its Codex constructor selects native Bun WebSocket; its embedded Google SDK imports `ws` as a builtin specifier; Bun 1.4.4 at `38afee6c84fcf48c0edb2466aa4b27d287a59c30` maps that specifier to its own implementation even when npm ws is installed. The executable's Bun compatibility code contains the automatic-pong buffering cap.
- **Assessment:** strong static evidence that the clean standalone embedded program uses a different implementation from the npm code affected by this advisory. This is credible candidate-specific component evidence, not a blanket assertion that Pi/Bun is safe, a full SBOM, builtin-bytecode disassembly, native-memory-safety proof, or dynamic exploit test. Arbitrary extensions, preloads, other platform artifacts and external assets are not cleared by it. The owner hold is unchanged.

### Published Node/npm distribution

- npm archive SHA-256: `32b0ba6dc151a4ca3ef46384e7a62835df5a785f74f81ba0cf11d7be2a5db6bc`; registry SHA-512 integrity also verified.
- `package/dist/bundle/chunks/chunk-MEO7B6W3.js` actually ships the unbounded automatic-pong handler, with no pending-pong guard symbol. Its exact hash and signature observation are in the artifact receipt.
- This is stronger than a dependency-lock match: affected code is present in a shipped Node bundle. **Reachability/exploitability through stock Pi remains Not yet proven.** No memory-exhaustion proof of concept was run.
- A dependency override cannot fix those already-bundled bytes in version 1.8.0. A source update must be followed by a rebuilt Node bundle and a new upstream release.

## Conditional source fix

The [proposal patch envelope](evidence/2026-12-03-pi-ws-reachability/upstream-ws-8.23.1-proposal.patch.json) preserves the original context-bearing unified diff and its SHA-256. The raw patch is preserved at `/home/hermes/reviews/pi-ws-audit-20261203/receipts/upstream-ws-8.23.1-proposal.patch`. It targets upstream main `e4fb954553cc2200feea08786542277ca8151cf2` and touches exactly nine JSON files: existing direct ws pins in p2/p3/p4 and Chord; root, coding-agent and installer overrides; root and installer locks. It pins ws 8.23.1 without changing application code, adding a new package, changing CI, or editing a changelog. The root override is needed for transitive exact pins such as miniflare's; their original package metadata is not falsified. Existing Chord peer compatibility is not narrowed.

The MIT license, package metadata, fixed pong-guard code, full six-runtime-file upstream diff and target release notes were reviewed as data. No new dependency or install lifecycle script is added. Buffer/chunk/fragment limits and handshake validation change, so compatibility is not claimed without upstream tests. A GitHub advisory query for the exact proposed version returned no matching known advisory at the recorded check time; this is not a vulnerability-free guarantee.

The uncommitted proposal was prepared in `/home/hermes/.hermes/cache/scratch/pi-ws-upstream-20261203` and is now preserved in `/home/hermes/reviews/pi-ws-audit-20261203/upstream-proposal`. **It is not an adopted runtime or a ready-to-merge upstream fix.** Required npm lock refresh, upstream generator, build, `npm run check`, relevant package checks and `./test.sh` were not run: those would execute a third-party installer/scripts outside an admitted disposable environment on this VPS. The manually prepared lock changes are a proposal awaiting authoritative regeneration, not represented as generated output.

## Verification receipts

- Auditor red: `python3 -m unittest discover -s spikes/pi-ws-audit -p test_audit.py -v` with both archive environment variables failed `AssertionError: False is not true : missing first-party static artifact auditor` before implementation.
- Source regression red: the targeted `test_source_and_installer_resolve_fixed_ws` on the unmodified checkout failed `AssertionError: None != '8.23.1' : package.json` before the metadata patch.
- The additional SDK import observation was added as a stronger positive origin criterion; it first failed `AssertionError: False is not true` before the scanner emitted that field. No assertion was weakened to obtain green.
- [Final targeted tests](evidence/2026-12-03-pi-ws-reachability/targeted-tests.json): two first-party static tests pass, using the real cached archives and proposed source tree. This is not the upstream test suite.
- [CLI artifact scan](evidence/2026-12-03-pi-ws-reachability/artifact-audit.json): real entry point inspected both pinned archives; no Pi execution or provider calls.
- [CLI refusal](evidence/2026-12-03-pi-ws-reachability/refusal.json): wrong-archive fixture exits 1, emits no success report, and raises `ValueError: archive digest does not match the pinned release` before archive parsing.
- [npm virtual tree](evidence/2026-12-03-pi-ws-reachability/npm-virtual-tree.json): `npm ls ws --all --package-lock-only --ignore-scripts --json` exits 0 and resolves every displayed ws edge to 8.23.1, including the overridden miniflare edge. This uses the installed trusted npm metadata reader, not a package installation or third-party runtime.
- `git diff --check` and `git apply --reverse --check <proposal>` pass in the upstream proposal checkout. No upstream commit or PR was made.
- [Immutable primary sources, provenance and explicit limits](evidence/2026-12-03-pi-ws-reachability/sources-and-limits.json) and [auditor usage](../../spikes/pi-ws-audit/README.md).

Original cached paths are retained in the historical receipts. For future reruns, use the durable binary `/home/hermes/reviews/pi-ws-audit-20261203/assets/pi-linux-x64-1.8.0.tar.gz`, npm archive `/home/hermes/reviews/pi-ws-audit-20261203/receipts/pi-coding-agent-1.8.0.tgz`, and proposal checkout `/home/hermes/reviews/pi-ws-audit-20261203/upstream-proposal`. Set `PI_WS_BINARY_ARCHIVE`, `PI_WS_NPM_ARCHIVE`, and `PI_WS_FIX_ROOT` respectively. Both targeted tests passed again after preservation. The source/code/runtime identity and durable locations are in [review bindings](evidence/2026-12-03-pi-ws-reachability/review-bindings.json). No downloaded third-party code was executed.

## Delivery constraints and status

Upstream CONTRIBUTING requires prior maintainer `lgtm` approval before a PR and requires its checks/tests to pass. No such approval was observed for this account. Its security policy requests private reports with shipped-code and reachability evidence; private reporting is enabled. No upstream public issue/PR was opened and no new exploitable-Pi finding is claimed. The owner explicitly approved a clearly AI-labelled private email to upstream's security contact requesting patch review, contributor approval guidance and upstream validation, conditional on an independent PASS. After that PASS, it was sent on 2026-12-03 at 19:33:46 UTC; the exact Sent message, approved body and attached patch hash were read back and verified. Private approval and delivery receipts are preserved under `/home/hermes/reviews/pi-ws-audit-20261203/receipts/` and are not committed to this public repository. No acceptance or response is claimed.

**Status: BLOCKED for completed upstream fix delivery; investigation and uncommitted source proposal prepared.** A proposed dependency patch and a passing metadata tree are not an upstream release fix. The owner hold, exact Pi execution-profile admission, E2 and Stage 00 remain unchanged. No provider credentials, experimental model calls, live-node access, security relaxation, release, settings change, merge or Pi execution occurred.

## Local gate and review handoff

- `PATH=/home/hermes/.local/bin:/home/hermes/.cargo/bin:$PATH scripts/quality/full-gate.sh` passed at `67d1b1c2fcffd08169d80e875543869bdfc6c805`: `RESULT: PASS (15 steps)`, including 107 guard tests, smoke and the seven-case crash matrix. Original log path: `/home/hermes/.hermes/cache/scratch/pi-ws-audit-20261203/full-gate.log`; now preserved at `/home/hermes/reviews/pi-ws-audit-20261203/receipts/full-gate.log`; SHA-256 `8b0df4d8e9eefc16b00e8c8f6a1d8d2b1daceeff65af795576d6d5736e73438f`. Existing warning-level dependency/guard-fixture diagnostics remain visible in that log; none was hidden or disabled.
- Eight local Markdown links resolved; all evidence JSON parsed through `python3 -m json.tool`; whitespace checks passed. A line-rendered `read_file` view truncated a long JSON string and was unsuitable for JSON validation; the actual on-disk files were valid.
- One preflight packaging correction: raw unified-diff context lines legitimately contain a leading space followed by source tabs, which the enclosing repository diff flagged. The exact patch was preserved in a SHA-256-bound JSON envelope rather than changing whitespace controls or dropping patch context. The source proposal itself is unchanged, and its reverse-apply check passes.
- The standing independent verifier may read the complete gate log and verify the executable-file diff against `67d1b1c`; the gate has already been run once on those files. Receipt-only documentation updates do not require repeating the unchanged runtime gate (AGENTS §5). Upstream installation/build/tests remain prohibited here and Not yet proven.
- Independent review: **PASS**, `anthropic/claude-opus-5-5`, at `1942c8003da960fbcd24c2eab8c102fb708e264c`, 204 seconds, no Important findings. The [published verifier receipt](https://github.com/rikuripi/Rikuri-PI/pull/54#issuecomment-7389761117) was read back and matches `/home/hermes/reviews/Rikuri-PI/pr54-1942c8003-r1.md`. The verifier independently reproduced the pristine-source red regression, checked patch identity/integrity, fetched the immutable primary sources and exercised legitimate/refused CLI paths.
- Process note: despite the existing builder gate receipt, the verifier also reran the unchanged full gate in its detached checkout and observed PASS. This was redundant; both executions are disclosed and no further local full-gate run is needed for these receipt-only updates. No control was changed to make either run pass.
- Required Ubuntu CI at reviewed head `1942c8003da960fbcd24c2eab8c102fb708e264c`: PASS in 1m42s, [run 47184782397 / job 144533606811](https://github.com/rikuripi/Rikuri-PI/actions/runs/47184782397/job/144533606811). The final receipt-only head's CI is checked separately before handoff. High-risk merge remains the owner's decision.

### Verifier nits and disposition

1. Template A formatting differs from sibling records; all required content is present. Accepted as a formatting nit.
2. Structural `assert` checks disappear with `python -O`; archive digest checks do not. Accepted for this pin-specific read-only utility; no assertion is promoted to a production security boundary, and documented invocations do not use optimization.
3. Bun identity was not emitted by the auditor. Positive ELF string offsets, the full runtime revision and auditor source identity are now preserved in review bindings without changing reviewed executable code.
4. Scratch pruning would remove reproducibility inputs. The task-owned cache/checkout were moved outside automatic scratch pruning, the original candidate archive was copied without moving/deleting the prior task's input, and both tests passed again with the preserved inputs. The gate log is hash-bound to its recorded head in the same bindings.
5. Original refusal paths were not revision-bound. Original stderr was not rewritten; bindings now name the exact audited source hash and reviewed revision. The harmless historical checkout-path distinction remains an accepted nit.

These are non-failing nits, not grounds for a second review round; no runtime code or test assertion changed after the independent pass. One preflight evidence-packaging correction was used; no code-repair cycle or review follow-up was needed. Parent/model cost remains unknown; no Pi/provider usage or new paid infrastructure was used. Close-out is **BLOCKED awaiting upstream review/validation/release**, not a claim that Pi 1.8.0's Node package is fixed.
