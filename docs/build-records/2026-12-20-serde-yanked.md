# Build Record — replace yanked serde 1.0.229 lock entries

| Field | Value |
|---|---|
| Change | `Cargo.lock`: `serde`, `serde_core`, `serde_derive` 1.0.229 → 1.0.230 |
| Date | 2026-12-20 |
| Author / agent session | Claude Code (cloud project thread "Start building the Stage 00 kernel") |
| Branch | `claude/serde-yanked-1220` |
| Base | `c52c9fe` (`main`) |
| Related failure | Full gate `dependencies` step on PR #87 (and on `main`): `error[yanked]` for the three crates |
| Status | COMPLETE — merged in PR #88 (`28fb5ea`), 2026-12-20 |

## Task Contract

1. **Outcome:** the unchanged dependency gate is green again, so PRs (first PR #87) can merge.
2. **Scope:** `Cargo.lock` and this record only. **Routine**: lock-only patch of existing packages (precedent: PR #50, PR #64). No `Cargo.toml`, feature, toolchain, code, policy or CI change; no new package.
3. **Done when:** the unchanged gate is red on 1.0.229 and green on 1.0.230; the lock diff changes only those three versions and checksums; full gate passes locally; `Full gate (Ubuntu)` green on the PR head.
4. **Authority:** owner, 2026-12-20: push branches, open PRs, run CI and merge low-risk changes without asking. Fetches from crates.io only, through Cargo.
5. **Limits:** one task; two repair cycles and two review rounds at most. No budget configured.

## Plan, build, verify

- **Red:** full gate at `9b1ed1f` (PR #87, lock identical to `main`): `GATE dependencies: FAIL`, `error[yanked]` for `serde`, `serde_core`, `serde_derive` 1.0.229 (`advisories FAILED, bans ok, licenses ok, sources ok`). Recorded in [the E1 M1 record](2026-12-20-e1-m1-post-check-tripwire.md#4-verify).
- **CI disagreed (stale cache):** PR #87's `Full gate (Ubuntu)` at `26b8dab`, same lock, reported `advisories ok` ([job 156391351852](https://github.com/rikuripi/Rikuri-PI/actions/runs/50682596302/job/156391351852)). The live crates.io sparse index (`index.crates.io/se/rd/serde`, read 2026-12-20 21:4x UTC) says `1.0.229 yanked: true`, `1.0.230 yanked: false`. This is the warmed-cache false green already recorded as a follow-up in the [pin-project-lite record](2026-12-03-pin-project-lite-yank.md#3-debug); not repaired here. The local fresh-index red stands.
- **Change:** `cargo update -p serde --precise 1.0.230`. Cargo reports exactly three updates; `git diff Cargo.lock` is 6 lines changed: three versions and three checksums. No package added or removed; the graph is otherwise identical.
- **Source look before building:** 1.0.229 → 1.0.230 source diff from the registry archives Cargo fetched: the `build.rs` of `serde` and `serde_core` drops its old-rustc `cfg` probing (MSRV now 1.71; this workspace pins 1.98.1), README badge text, and `serde_derive`'s bundled lockfile no longer lists `syn` 3.0.0. No new dependency, no new build-script behaviour (it does less), licences unchanged (MIT OR Apache-2.0).
- **Green:** full gate at this branch's lock: `RESULT: PASS (15 steps)` including `dependencies` (cargo-deny 0.20.2, fresh index), tests, smoke and crash matrix.
- Independent verifier: N/A for a routine lock-only change with no authored code (AGENTS.md §5 requires it for code and high-risk work); CI on the PR is the second check.

## Skipped / Deferred

None.
