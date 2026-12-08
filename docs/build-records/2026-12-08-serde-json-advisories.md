# Build Record — update serde_json past RUSTSEC-2026-0649 / 0650

| Field | Value |
| --- | --- |
| Date | 2026-12-08 |
| Branch | `fix/serde-json-advisories` |
| Base | `ed9bf14cd9004e84f513e3f200d3eaf004f5d34b` |
| Related failure | PR #63 Ubuntu run `47965478601`, dependency gate |
| Status | VERIFIED (local full gate and independent verifier) — PR CI and merge pending |

## 1. Plan — Task Contract

1. **Outcome:** The unchanged dependency policy passes again. The locked `serde_json 1.0.151`, which is affected by two advisories published 2026-12-06, is replaced with the first patched release, without changing behaviour or controls beyond that package's version and checksum.
2. **Scope:** Maintenance of an existing direct dependency: `Cargo.lock`, this Build Record and JSON evidence under `docs/build-records/evidence/2026-12-08-serde-json/`. The workspace requirement `serde_json = "1.0.151"` in `Cargo.toml` already admits 1.0.157, so the manifest does not change. No new package, feature, toolchain, application code, schema, control, CI or policy change. Routine tier: a lock-only patch of an existing package. Re-tier if the update would pull in a new package or protected-boundary change. It does not (§2).
3. **Done when:**
   - The unchanged checker is red before the fix on a fresh cache.
   - The new archive's checksum, source, licence and dependencies are reviewed before anything is built.
   - The lock changes only `serde_json`'s version and checksum.
   - The unchanged checker is green afterwards.
   - The full gate passes once locally.
   - An independent verifier passes.
   - PR CI is green and the merge is read back.
   - PR #63 is rechecked afterwards.
4. **Authority:** Owner, 2026-12-08: "Yes, update serde_json." Branch, commits, push, PR and routine eligible merge under AGENTS.md §6; one read-only verifier. Network fetches only from the crates.io sparse index and static archives, and RustSec advisory data from GitHub. No ignore entries and no change to policy.
5. **Limits:** One dependency fix; at most two repair cycles and two review rounds. Preflight `2026-12-08T02:37:43Z`. No separate time or cost budget configured.

### Hypotheses

1. **A new advisory against the locked version (most likely).** CI reports RUSTSEC-2026-0649 and RUSTSEC-2026-0650 against `serde_json 1.0.151`. Both advisories mark `>= 1.0.157` as patched. Confirm with an empty Cargo cache.
2. **Stale CI advisory cache.** Rejected if a fresh local run shows the same failure.

## 2. Build

- **Red (before any lock edit):** with an empty task-owned `CARGO_HOME`, the unchanged `python3 scripts/quality/dependency-check.py` returned **exit 1**: `advisories FAILED, bans ok, licenses ok, sources ok`, listing exactly RUSTSEC-2026-0649 and RUSTSEC-2026-0650. [Red capture](evidence/2026-12-08-serde-json/red-fresh-cache.json). Hypothesis 1 confirmed and hypothesis 2 rejected.
- **Source review (before build).** [Receipt](evidence/2026-12-08-serde-json/source-review.json).
  - Both archives were downloaded as data only. Their SHA-256 matches the index checksums. Neither contains absolute or `../` paths.
  - Licence `MIT OR Apache-2.0`, minimum Rust 1.71, both unchanged.
  - The only dependency change is a new *optional* `foldhash` behind `preserve_order`. This workspace does not enable that feature, so no package is added.
  - `build.rs` now writes two generated module files into `OUT_DIR`. It makes no network access, touches no files outside `OUT_DIR` and starts no processes.
  - The workspace does not use `RawValue`, `raw_value` or `preserve_order`.
- **Fix:** `cargo update -p serde_json --precise 1.0.157`. [Lock comparison](evidence/2026-12-08-serde-json/lock-comparison.json): exactly one package version and checksum changed; nothing else was added, removed or altered.
- **Green:** the same unchanged checker on the same fresh cache returned **exit 0**: advisories, bans, licences and sources all ok. [Green capture](evidence/2026-12-08-serde-json/green-fresh-cache.json). The existing unmatched-licence-allowance warnings remain warnings; they were not suppressed.

## 3. Debug

Root cause: upstream disclosure of two vulnerabilities (RawValue validation bypass; stack overflow that bypasses the depth limit) in the locked version, caught by the existing deny-advisories policy. No gate or control change was needed.

## 4. Verify

- **Full gate:** `scripts/quality/full-gate.sh` ran once on head `49f9d00` with the fresh task cache and returned exit 0, `RESULT: PASS (15 steps)`. The steps were tools, gate-selftests, guard, format, build, clippy, test, smoke, crash-matrix, dependencies, secrets, ratchet, contracts, crate-policy and scrap.
- **Independent verifier: PASS**, one read-only pass with no Important findings.
  - The verifier re-checked the lock diff with tomllib: 108 packages on each side, with only `serde_json`'s version and checksum differing.
  - It confirmed the index checksum, the unchanged `Cargo.toml`, `deny.toml`, `scripts/`, `.github` and `.claude`, and that the record's claims match the evidence.
  - It ran the dependency checker (exit 0), `cargo test --workspace --locked` (exit 0, 246 passed) and the guard tests (exit 0).
  - Nit 1: the red commit `6bdede1` already carried the finished record text, with links to green evidence that only lands in `49f9d00`. HEAD is consistent; the history is left as it is. Future records should commit the red-phase text alone.
  - Nit 2: the Status was set before this section was filled in. Repaired by this edit, which changes text only; `Cargo.lock` and every executable input are the reviewed snapshot, so the full gate was not re-run.
- **Mutation testing:** N/A, because no Rust source changed.
- **PR CI:** [#64](https://github.com/rikuripi/Rikuri-PI/pull/64). The `Full gate (Ubuntu)` result on the PR head is recorded on the PR.

## 5. Close Out

Merge state and the PR #63 recheck are recorded on PR #64. No ignore entry, policy, control or manifest change. Preflight `2026-12-08T02:37:43Z`; model-token and monetary use unknown.
