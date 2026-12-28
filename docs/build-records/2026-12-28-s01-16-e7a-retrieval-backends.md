# Build Record — S01.16: E7a, which retrieval index backend passes without the real questions

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-28
- **Stage item:** S01.16, the first of the two parts of experiment E7 ([plan](../../doc/research/retrieval-backend-experiment/README.md) §3), and the `VectorIndex` contract suite
- **Risk tier:** routine: tests, a spike outside the workspace, and documents. Nothing shipped changes.

## 1. Plan — Task Contract

1. **Outcome:** The owner learns which search-by-meaning engines keep the ten rules of [ADR 0018](../architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) and stay fast at 1 million items, so that the real questions are the only thing the choice still waits for.
2. **Scope:** a reusable contract suite for `VectorIndex` in `crates/rikuri-search/tests/`; the throwaway harness `spikes/e7-retrieval/` with sqlite-vec and LanceDB behind that trait; the measurements 1 to 9 and 12 of the plan's §5; their record. Not included: E7b (known answers from the owner's history, S01.09; the image case, which the owner placed on the reference machine), the choice of a backend, any change to what `rikurid` does, T01.20 (a record about the canonical database, not about vectors).
3. **Done when:** the suite passes for an exact index kept in the test, and fails for that index with each planted defect; both candidates have run it; recall, latency, build, insert, kill, isolation, forget and rebuild are recorded with commands, versions and hashes, and what could not be run is named; the full gate passes; one independent check has no Important finding.
4. **Authority:** the owner approved E7, its five days, sqlite-vec and LanceDB for the experiment only, and its evidence plan (ADR 0018, Owner decisions; plan §8a). Repository tools, own branch, commits, push, pull request. Network only to fetch pinned packages and public data; candidates and what they pull in are built and run with the network denied, without secrets, seeing only the spike's folders.
5. **Limits:** one task; two repair cycles; two review rounds. The plan gives E7a 3.5 days.

**Kill criterion, from the register, unchanged:** a candidate that fails the isolation or forget test is disqualified; if FTS5 alone meets the known-answer floor at current scale, FTS5 ships and `VectorIndex` stays declared and unused.

I will know this works when the suite tells a good index from each planted bad one, and says the same thing about a candidate each time it runs.

**Documents read first** (owner, 2026-12-26), at `d96e26a`: `AGENTS.md`, `REVIEW.md`, the Stage Plan (Stage 01, Experiment register), the PRD (KNOW-009, MEM-006, SEC-023), Test Strategy where it speaks of `VectorIndex`, ADR 0018, the E7 plan and the Stage 01 reforecast.

**Why this item, when three earlier records say it waits for S01.09.** They are right about the choice and not about the experiment. The E7 plan (§3, §8) and the reforecast (§5) split it: E7a needs only the schema of S01.14, which is finished, and synthetic data; E7b needs S01.09. The packages were approved on December 9, 2026.
