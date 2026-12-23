# Build Record — S01.14 concept layer, third slice (correcting a relation)

| Field | Value |
| --- | --- |
| Change | `relation.correct` and `rikuri relation correct`: a relation that is almost right is crossed out and the owner's version is stored beside it; knowledge schema version 2 |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Add commands to use Rikuri's knowledge" |
| Branch | `claude/relation-correction-17979972397182` (first `claude/project-thread-u0kz4r`, whose remote still holds the merged second slice) |
| Base | `e1d4152` (main at start, the merge of the second slice) |
| Stage Gate | Foundation-0 Stage 01, S01.14. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md); PRD KNOW-012; Stage Plan S01.14, T01.18 ("regenerating derived relations keeps human-corrected and rejected rows") |
| Risk tier | **High-risk**: canonical state, a migration of existing homes |
| Status | DONE, waiting for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner can fix a link's strength or dates without losing what was there before.
2. **Scope:** Stage Plan S01.14, **third slice**. High-risk.
   - `rikuri-knowledge`: migration 2 (a `corrects` pointer on `rel`), `correct_relation`, `correction_of`.
   - `rikuri-api`, `rikurid`, `rikuri-cli`: the `relation.correct` command, its event `relation.corrected`, candidate spec, replay; `relation.show` says what corrected a relation.
   - Not included: changing a relation's type or ends (that is a different relation: reject one, create the other); correcting claims (supersession does that) or concepts; importers and extractors; the deferred items of the [second slice](2026-12-22-s01-14-knowledge-service.md).
3. **Done when:**
   - Correcting a derived, imported or own relation leaves the earlier row readable, rejected and otherwise unchanged, and stores the owner's version beside it, accepted and pointing at it.
   - A rebuild never proposes a corrected edge again, and at most one relation per edge counts at any time, enforced by the schema.
   - The command works through the real `rikuri` binary with the in-process adapter's exact envelope; SIGKILL at each crash point leaves no change or the whole change, and a retry gives one effect.
   - A correction whose rows, event or answer differ from its spec is refused before the commit; drift of the pointer from the ledger is found by the replay and quarantines writes.
   - A home at knowledge schema version 1 with relations in it upgrades with every row unchanged and stays healthy.
   - Targeted tests, the full gate, no surviving mutant in a check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Owner, 2026-12-22, decision card "Choose how you fix a link Rikuri guessed almost right": **"Cross out, write beside it"** ("Rikuri's guess stays visible but crossed out, with your corrected strength or dates next to it. Nothing is lost, and Rikuri won't suggest the old one again."). AGENTS.md §6, "Continuing work". Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges this change.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

### Design decisions (agent choices, for the owner to confirm by merging)

- **Any relation can be corrected, not only a guess.** A relation's strength and dates never change in place, so without this the owner could not fix a slip in their own correction. Each relation is corrected at most once; to fix a correction, correct the correction. The newest one is the one that counts.
- **A corrected relation stays crossed out.** It cannot be accepted again while its correction exists. The correction itself can be rejected.
- **What is not mentioned is kept.** `relation.correct` takes only what changes; `clear` removes a strength or date. A correction that changes nothing is refused.
- **The correction keeps the privacy class** of the relation it corrects, and gets a deletion unit of its own.
- **The ledger event holds the two IDs only**, not the numbers, like the other knowledge events.

## 2. Build

- `rikuri-knowledge`: migration 2 adds `rel.corrects`, lets an edge have one uncorrecting row plus its corrections, and adds the rules above as indexes and triggers. `correct_relation` rejects the old row and inserts the new one; `correction_of` finds it.
- `rikuri-api`: `relation.correct` and its parameters. `rikurid`: the command, its candidate spec (exactly two rows, both compared) and its replay. `rikuri-cli`: `rikuri relation correct`.
- A relation that was already rejected can be corrected too; its review then carries the time of the correction.

**Migration and rollback.** The migration adds one empty column and rebuilds one index; no existing row changes. **It is not undone by reverting the merge.** Once this build has opened a home, an earlier build refuses to open it ("newer than this build supports"), changing nothing. To go back, restore a copy of the home made before the upgrade, or fix forward.

## 3. Debug

Testing found one defect in this change, before review: the replay of an impossible `relation.corrected` event, one naming the same relation twice, rewrote its own picture of the row and so reported a second, misleading problem. It already quarantined. The red run was in the working tree and is not a commit of its own (`left: 2, right: 1` problems); the fix is in `37497ce` with the tests. The replay now refuses such an event before it changes anything (`the_replay_finds_events_that_cannot_have_happened`).

Changes to existing tests: the schema version two tests expect is now 2; the raw-SQL drift cases name the relation they change, because the shared test home now holds three; the count of crash cells went from 40 to 44, and of tried `rel` columns from 17 to 18. None was loosened.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| The earlier row stays, rejected and otherwise unchanged, the owner's beside it | Pass | `a_corrected_guess_stays_crossed_out_beside_the_correction`, `a_correction_stands_beside_the_relation_it_corrects` |
| Never proposed again; one relation per edge counts, by schema | Pass | The first test above; `correction_rules`, `the_schema_refuses_a_malformed_correction` |
| Real binary, same envelopes; SIGKILL leaves none or all, a retry gives one effect | Pass | `knowledge_subcommands_give_the_same_envelopes`; `s01_14_kill_9_at_every_point_of_every_knowledge_write_then_one_effect`, 11 writes at 4 points |
| A differing correction is refused; drift is found and quarantines | Pass | `a_correction_that_differs_from_its_spec_is_refused`; the two `the_replay_finds_…` tests |
| A version 1 home with relations upgrades unchanged | Pass | `a_version_1_store_upgrades_with_its_relations_unchanged`; by hand with real binaries: a home made by `e1d4152`, a relation in it corrected by this build, health `healthy`; `e1d4152` then refused to open it and this build opened it again, healthy |
| No surviving mutant on the changed lines | Pass after one added test | `cargo mutants`, whole workspace's tests: 59 mutants, 37 caught, 21 unviable, 1 missed (the correction's author in the replay). `the_replay_gives_a_correction_its_own_author` added; the 11 mutants of that function rerun: 11 caught |
| Full gate | Pass | `scripts/quality/full-gate.sh`: PASS, 15 steps, at `dafdc44`; after it only a doc comment and this record changed |
| Independent verifier | Pass in round 1 | Below |
| `Full gate (Ubuntu)` on the pull request | Not yet proven when this was written | The pull request's checks |

### Independent verifier

Round 1, at `dafdc44`: **PASS**, no Important finding. It ran the full gate (15 steps) and the mutation run (59 mutants, 38 caught, 21 unviable, 0 missed) itself, and tried the real binaries: a home from `e1d4152` upgraded with its four relations unchanged; 60 SIGKILLs during the first open all reopened healthy; 12 parallel corrections of one relation gave one success. Three nits:

1. An explicit `null` in a request means "not mentioned", so the value is kept. Now stated in the `RelationCorrect` comment.
2. The defect in section 3 has no red commit. Stated there.
3. `crates/rikuri-knowledge/src/ops.rs` is over 1200 lines. It was before this change; its operations share private helpers and row decoding, and splitting it would hide this diff. Left as it is.

## 5. Close Out

- Usage: one cloud session, no repair cycle after the change was ready, one review round.
- Task artifacts: scratch homes, the worktree of the earlier build and the mutation output were removed.
- Next: the next Stage 01 item the plan allows.

## Skipped / Deferred / Resequenced — visible, never silent

| Item | Disposition | Reason | Impact | Owner | Reactivation |
|---|---|---|---|---|---|
| Forgetting a relation that has a correction | Deferred | Forgetting does not exist yet | It has to delete the correction first | S01.10 | With forgetting |
| A deletion unit shared between knowledge rows is not detected in general | Still deferred | Needs an index or a scan; this change checks the new row against the relation it corrects only | Forgetting one row could forget another, after a kernel defect | S01.10 | With forgetting |
| The other deferred items of the second slice | Unchanged | See its record | Unchanged | Unchanged | Unchanged |
