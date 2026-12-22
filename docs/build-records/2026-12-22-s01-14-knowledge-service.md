# Build Record — S01.14 concept layer, second slice (Knowledge Service and CLI)

| Field | Value |
| --- | --- |
| Change | `rikurid` commands, ledger events, candidate checks and consistency replay for the knowledge tables; `rikuri space`, `concept`, `claim` and `relation` |
| Date | 2026-12-22 |
| Author / agent session | Claude Code project session "Add commands to use Rikuri's knowledge" |
| Branch | `claude/project-thread-u0kz4r` |
| Base | `2fd41b5` (main at start, the merge of the first slice) |
| Stage Gate | Foundation-0 Stage 01, S01.14. Stage 00 is still open; nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md), ADR 0003, ADR 0005; PRD KNOW-012, KNOW-013; Stage Plan S01.14 ("Created through the Knowledge Service and CLI"), T01.17, T01.18 |
| Risk tier | **High-risk**: canonical state, a migration that existing homes receive, private data |
| Status | DONE, waiting for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner can record, look up, connect and correct their knowledge with `rikuri` commands, each applied exactly once and recorded in history.
2. **Scope:** Stage Plan S01.14, **second slice**. High-risk.
   - `rikuri-api`: command names and parameters.
   - `rikurid`: registers the `knowledge` migration; the commands `space.create`, `concept.create`, `concept.accept`, `concept.alias`, `concept.merge`, `concept.unmerge`, `claim.create`, `claim.supersede`, `relation.create`, `relation.review`; the reads `space.show`, `concept.show`, `concept.find`, `concept.list`, `claim.show`, `claim.list`, `relation.show`, `relation.list`; one ledger event per command; each command's candidate spec; the knowledge tables in the ledger-consistency replay.
   - `rikuri-knowledge`: only what the service needs to check itself (rows serialize, the status before a merge is readable, an integrity read for the replay).
   - `rikuri-cli`: the matching subcommands.
   - Not included: correcting a relation's strength or dates (asked 2026-12-22; the owner chose the same day, and it is the next change); storing imported or derived relations and `regenerate_derived` through the daemon (no importer or extractor exists yet); claims asserted by another person (there is no registry of other actors); sources, spans and evidence relations (S01.02); grants (S01.15); forgetting (S01.10, S01.11); search (S01.07).
3. **Done when:**
   - Each command works through the real `rikuri` binary and a real daemon, and the CLI and in-process adapters give byte-identical envelopes.
   - Killing the real daemon with SIGKILL at each Stage 00 crash point of each new command leaves no change or the whole change, and the retry gives one effect.
   - No label, alias, space name or claim text reaches the ledger, an idempotency record or the daemon log.
   - A command whose rows, event or answer differ from its spec is refused before the commit; state that disagrees with the ledger, in either direction, is found by the replay and quarantines writes.
   - A home created before this change opens, gains the tables and stays healthy.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving Rust mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Accepted ADR 0017 and Stage Plan S01.14 (AGENTS.md §6, "Continuing work"); owner, 2026-12-22, decision card "Wrap up Stage 00 and start Stage 01", and the merge of the first slice (PR 99). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges this change.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured; usage is reported at the end.

### Dependencies checked before starting

- First slice on `main` (`2fd41b5`). Kernel, ledger and crash points: Stage 00, on `main`.
- S01.14 names no other item it waits for. Sources (S01.02) are needed only for the evidence relations, which stay refused.

### Design decisions (agent choices, for the owner to confirm by merging)

- **The personal space is created by its own command**, not by `rikuri init`. Homes that are already initialized can then get one, and `system.init` and its checks stay as they are.
- **Every knowledge event carries IDs and small facts only** (the space, a status, a decision). The words stay in the knowledge tables, where they can be forgotten later; the ledger cannot be edited.
- **Privacy is inherited when not given.** A claim about a `local_only` concept is `local_only` without the owner saying so; asking for less is refused, as in the first slice.
- **Every concept, claim and relation gets a deletion unit of its own**, as tasks do. The column cannot be filled in later.
- **The author is always the owner.** The daemon does not accept an author from the caller.
- **Language defaults to `und`** (undetermined), rather than claiming English.
- **The replay reads every knowledge row**, at open and on `system.health`, as it already does for tasks and events. This is linear in the size of the store and is measured under T01.20, not here.

## 2. Build

- `rikuri-knowledge`: rows serialize; a merged concept carries `status_before_merge`, and a row where it and the merge pointer disagree is corrupt; `audit` reads every row of every space for the replay. No schema change.
- `rikuri-api`: eighteen command names, their parameters, and which ten write.
- `rikurid`: registers the migration, so a home gains the tables the next time the daemon opens it. `src/kernel/knowledge.rs` parses requests, carries out writes and answers reads. `src/candidate/knowledge.rs` checks each write before its commit. `src/health/knowledge.rs` replays the knowledge events against the rows.
- `rikuri-cli`: the matching subcommands.
- A `#[cfg(test)]` seam (`kernel::plant`, extended) lets a test make the plan carry out a different write or change what it planned.
- `apps/rikurid/src/kernel.rs` was already over the 1200 lines that need a reason and grew with the dispatch and the seam; the new commands are in a file of their own, and its tests stay inline as before.

**Migration and rollback.** The migration only adds tables. To revert, revert the merge commit. The earlier build then opens an upgraded home, ignores the knowledge tables and their events, stays healthy and keeps working; the later build picks the knowledge up again. Tried with both real builds on one home (section 4). **Schema version 1 is final once this merges**: a later change, including any that correcting a relation needs, is a new migration.

## 3. Debug

The new tests found no production defect. The independent verifier found one (I1): the replay compared how many aliases a concept has, not when and by whom each was added, so a replaced alias left health green. Red: `7b3292d`, `the_replay_finds_every_kind_of_drift` fails with no problem reported. Fixed in `97d4903`: `audit` returns each alias's time and author, and the replay compares them with the `concept.alias_added` events. Two refusal messages held an apostrophe that the bounded error text escapes; both were reworded.

Changes to existing tests: none loosened. `crash_matrix.rs`, `t00_09_cli_matches_in_process.rs` and `knowledge_contract.rs` gained tests; the inline list of consequential commands in `rikuri-api` gained the ten writes.

## 4. Verify

Run in this cloud container, which has no live node. Revision `725e97a` unless stated; the gate and the mutation run were repeated on the final code, `a501847` (round 2, below).

| Done when | Result | Evidence |
| --- | --- | --- |
| Each command works through the real binaries; same envelopes as in-process | Pass | `knowledge_subcommands_give_the_same_envelopes` (every subcommand and option through the real `rikuri`); a hand run of the production `rikuri` and `rikurid`, including a daemon restart, health `healthy` |
| SIGKILL at each crash point of each write | Pass | `s01_14_kill_9_at_every_point_of_every_knowledge_write_then_one_effect`: 10 writes at 4 points, 40 cells; the in-process twin also checks where each point sits |
| No words in the ledger, an idempotency record or the log | Pass | `the_owners_words_stay_out_of_history`; each crash-matrix cell searches the ledger and the real daemon's log |
| A write that differs from its spec is refused; drift is found both ways and quarantines | Pass | `src/kernel/knowledge_check_tests.rs` (6 tests); `the_replay_finds_every_kind_of_drift`, `the_replay_finds_events_that_cannot_have_happened` |
| An older home opens, gains the tables and stays healthy | Pass | `an_older_home_gains_the_tables_and_stays_healthy`; the build at `2fd41b5` and this one, alternating on one home: old, new, old, new, healthy each time |
| Full gate | Pass | `scripts/quality/full-gate.sh`: PASS, 15 steps |
| No surviving mutant in a check | Pass after one repair | `cargo mutants` 27.1.0 on the changed lines, whole workspace's tests: 170 mutants, 125 caught, 40 unviable, 5 missed. All 5 were in the candidate check's own preconditions, which had no test. Two tests added; the 17 mutants of that kind rerun: 17 caught |
| Independent verifier | Pass in round 2 | Below |
| `Full gate (Ubuntu)` on the pull request | Not yet proven when this was written | The pull request's checks |

The mutation run used default features: with `crash-injection` on, health is Degraded by design and the parity tests refuse it. The 40 unviable ones replace a function by a `Default` its type does not have.

T01.17 and T01.18 are covered for what exists now (one owner, no sources, nothing derived through the daemon), so neither they nor S01.14 are ticked in the Stage Plan.

### Independent verifier

Round 1, at `07e1181`: **FAIL**, one Important finding (I1, above); every other "Done when" passed, with its own gate run (15 steps, PASS), its own mutation run (170: 130 caught, 40 unviable, 0 missed) and its own run of the real binaries. Four nits: (1) a deletion unit shared with a row the command does not name is not detected: comment corrected, deferred below; (2) "the schema makes those columns immutable" overstated: corrected here and in the README; (3) and (4) deferred below.

Round 2 (corrections only): at `a501847`, **PASS**. I1 found and quarantined in all three forms through the real daemon; no false alarm on a concept with several aliases; full gate PASS (15 steps); mutation run on the final code: 168 mutants, 128 caught, 40 unviable, 0 missed. No Important finding is open.

## 5. Close Out

- Usage: one cloud session; two repair cycles (the missing precondition tests; I1).
- Task artifacts: the scratch homes, the worktree of the earlier build and the mutation output were removed. `gitleaks`, `cargo-deny` and `cargo-mutants` are installed only in this container.
- Next: correcting a relation, as the owner chose; then the next Stage 01 item the plan allows.

## Skipped / Deferred / Resequenced — visible, never silent

| Item | Disposition | Reason | Impact | Owner | Reactivation |
|---|---|---|---|---|---|
| Correcting a relation's strength or period | Decided by the owner 2026-12-22, next change | "Cross out, write beside it": the guess stays, rejected, and the person's version is stored beside it | Until then a relation can be accepted or rejected, not corrected | S01.14, next slice | After this merges; needs schema version 2, since one edge has one row today |
| A deletion unit shared between knowledge rows is not detected | Deferred (verifier nit) | Needs an index or a scan; only a kernel defect could cause it | Forgetting one row could forget another | S01.14, next slice, or S01.10 | With schema version 2 |
| Privacy of a claim about a concept merged into a stricter one | Deferred (verifier nit) | Inheritance looks at the concept named, not the one it was merged into; same rule as the first slice | Such a claim can be less private than the merged idea | Owner's backlog | Before forgetting or sharing is built |
| The idempotency record's request hash is unsalted | Deferred (verifier nit; predates this change) | A short label could be guessed from its hash, even after it is forgotten | Weakens a future forget | S01.10, S01.11 | With forgetting |
| Imported and derived relations through the daemon | Deferred | No importer or extractor exists | None yet | S01.03 to S01.05 | With the first importer |
| Replay cost at scale | Deferred | T01.20 measures it with the E7 harness | Opening and health grow with the store | T01.20 | T01.20 |
