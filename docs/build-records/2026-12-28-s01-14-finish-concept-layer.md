# Build Record — S01.14 concept layer, last slice (retire a concept, privacy after a merge, other people's spaces)

## 1. Plan — Task Contract

- **Stage item:** S01.14, with its tests T01.17 and T01.18 ([ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §2, §3)
- **Date, branch, base:** 2026-12-28, `claude/project-thread-mjlo3f`, `44699dd`
- **Session:** Claude Code project thread "Finish Rikuri's ideas and claims layer"

1. **Outcome:** the owner can retire a concept without forgetting it, a new statement is never less private than the concept it stands under, and another person's space on the same machine changes nothing the owner reads, but for two views of the whole machine (§3).
2. **Scope:** high-risk (canonical state, private data). What S01.14 still lacked:
   - `concept.deprecate`: the status `deprecated` of ADR 0017 §3 is in the schema and nothing could set it. `concept.accept` takes it back.
   - A new claim or relation about a concept that was merged into a more private one inherits that class (deferred in the [second slice](2026-12-22-s01-14-knowledge-service.md), "before forgetting or sharing is built").
   - T01.17 and T01.18 through the whole service. Until now T01.17 was tested there for concepts only, before sources, ideas, files, search and pages existed; and what these tests find.
   - Not included: subject tags (`domain_ids`, ADR 0017 §3), which the owner is asked about; storing derived relations through the daemon, which no extractor needs yet; T01.20 (scale); changing the class of claims that exist when a merge happens.
3. **Done when:** a concept can be deprecated and taken back through the real program, each once and with one event, also after SIGKILL at every crash point; a command whose effect differs is refused and drift is found; with a neighbour's space full of the same words, every read, count, search, page and forget answers as without it (but for the two views in §3, found in the check), and every command answers to the neighbour's IDs as to IDs that do not exist; building everything derived again changes no answer; the full gate passes; one independent check has no Important finding.
4. **Authority:** Stage Plan S01.14 and ADR 0017, accepted by the owner 2026-12-09; owner, 2026-12-26: re-read the documents, then take the next open piece. Cloud container without a live node, made-up data, no new package. One independent check. **The owner merges.**
5. **Limits:** one task; two repair cycles; two review rounds.

**Documents read first,** at `44699dd`: `AGENTS.md`, `REVIEW.md`, the PRD (KNOW-012, KNOW-013), the Stage Plan, Test Strategy §3 to §9 and ADR 0017. `AGENTS.md` last changed on December 24 and the PRD not since December 10. Why this item: S01.01 has no part left to build, only its test T01.09 to settle; S01.09 needs questions from the owner's real history, and S01.16 needs S01.09; S01.12 needs one more ADR.

The contract was written down after the first code of this task, not before it. Its scope did not change.

## 2. Design

- **Deprecated is a status and nothing else.** Nothing is hidden, moved or refused because of it. Whoever looks the concept up sees that it is no longer in use.
- **No command of its own to undo it.** `concept.accept` says what the owner means, and the ledger shows both steps.
- **A merged concept cannot be deprecated,** as it stands for another one. The merge keeps the status from before, which can be `deprecated`.
- **The class of new rows** follows the merges upwards, through every step, as reading does. It does not follow them downwards: what was merged *into* a concept does not make a new claim about it stricter. The check before the commit walks the same way with code of its own.
- **Grants keep the class of what they name.** A grant names one concept and not what it leads to, and does nothing yet.
- **The leaks are closed where the rows are read.** The registry of kept page edits belongs to the whole store, so its one reader for the service now takes the owner's scope.

No schema change and no new package. **It is still one-way for a home that uses it:** an earlier build does not know the event `concept.deprecated` and would stop at it. Going back needs a backup made before the first `concept deprecate`.

## 3. Implement

**Found by the new T01.17 tests, all in code that was already merged.** Rikuri has one user and makes one personal space, so none of this can have happened in a real home; the tests plant the second person's rows.

| Leak | What it did | Fix |
| --- | --- | --- |
| `projection.status` listed and counted kept page edits of everybody | The owner saw that another person had edited a page | The reader takes the scope |
| `content.forget` tripped over another person's kept edit | The owner's own forget failed with `storage_failure` | The same, in the command and in the check before the commit |
| `content.forget` of a unit in another space answered in other words than for one that does not exist | It told that the unit exists | The same answer for both |

**Two views are of the whole machine and stay so** (found by the independent check). `ledger.tail` lists the latest events of the store and `system.health` counts what is in it, whoever's it is. With a second person's space there, the owner sees that person's IDs and counts, never their words. Both are older than spaces (Stage 00) and answer "is this machine sound", which needs every row. They need a scope, or a role that may see them, before a machine has a second user. Projects and tasks belong to no space at all, so T01.17 does not reach them.

Red run at `c5d1ad0`: `another_persons_space_changes_no_answer` and `what_is_another_persons_looks_like_nothing` fail; the first with `stored source row is invalid: source not found in this scope`. Green at `1e558c7`.

**Changes to tests after the red commit:**

- `what_is_another_persons_looks_like_nothing`: `idea.mark` was sent with a field and a value that do not exist (`status`, `accepted`), so it was refused for that and not for the ID. It now sends `state` and `adopted`. `concept.deprecate` was added.
- `KNOWLEDGE` in the crash matrix: one more command, 64 cells for 60.
- `WRITES`, the lifecycle, the drift cases and the property test of `knowledge_service.rs`, and the command-line comparison: the new command joins what they go through.
- Three helper functions of `grant_service.rs` moved, unchanged, into its `support` module: Clippy allows `unwrap` only there.

## 4. Verify

I will know this works when a concept can be retired and taken back through the real program, a new statement about a merged concept is as private as what it leads to, and every answer but the two named in §3 is the same with and without another person's space in the store.

| Case | Test |
| --- | --- |
| Deprecate and take back; only once; not while merged; a merge remembers it; claims and relations stay | `a_deprecated_concept_keeps_everything_and_can_come_back`, `only_a_concept_in_use_is_deprecated_and_accepting_it_undoes_that` |
| Through the command line and in the process, the same answers | `knowledge_subcommands_give_the_same_envelopes` |
| `kill -9` at every crash point, then one effect | `s01_14_kill_9_at_every_point_of_every_knowledge_write_then_one_effect` |
| A planted defect in the plan, and events that cannot have happened | `kernel/knowledge_check_tests.rs`, `the_replay_finds_every_kind_of_drift`, `the_replay_finds_events_that_cannot_have_happened` |
| The class of new claims, relations and corrections through two merges, and after undoing one | `what_is_new_is_as_private_as_what_a_merge_leads_to`, `a_row_about_a_merged_concept_is_as_private_as_what_it_leads_to` |
| **T01.17.** With a second person's space full of the same names and words, every read, count, citation, search and page is as without it, also after three forgets; but `ledger.tail` and `system.health` | `another_persons_space_changes_no_answer` |
| **T01.17.** The two exceptions show IDs and counts, and no words | `the_two_views_of_the_whole_machine_hold_no_words` |
| **T01.17.** Every command that takes an ID, but `grant.revoke` and the `bring_back` of an import, answers to the second person's IDs as to IDs that do not exist, and changes nothing | `what_is_another_persons_looks_like_nothing` |
| **T01.17.** A limit larger than the scope, and the same name in both | `reads_never_cross_spaces_even_with_the_same_label_and_a_huge_limit` |
| **T01.18.** Merge is reversible, redirects and deletes nothing | `merge_is_reversible_redirects_and_deletes_nothing`, `concepts_are_found_by_any_name_and_merges_are_reversible` |
| **T01.18.** Regeneration keeps corrected and rejected rows, and changes no stored row (property) | `regeneration_keeps_human_decisions_and_never_reproposes_a_rejection`, `a_rebuild_never_changes_a_row_or_loses_a_decision` |
| **T01.18.** A superseded claim stays readable with its period; both sides of a contradiction come back with their authors | `rikuri-knowledge`'s `knowledge_contract.rs`, with `opposing_views_come_back_from_both_sides_with_their_authors` |
| **T01.18.** Pages thrown away and the search index lost, then both built again: no stored row and no answer changes | `building_everything_derived_again_changes_nothing` |

- **Mutants** on the changed lines, at `82f22ca`, whole workspace: 54, of which 28 caught, 26 did not compile, none survived.
- **Full gate:** first run at `6f7ad0d` **FAIL** at Clippy (`unwrap` in three test helpers); after the repair, at `b1bca30`: **PASS**, 15 steps. Again after the repair below, at `c0495b3`: **PASS**, 15 steps.

### Independent verifier, round 1, at `f8ff8fa`: FAIL on one claim that was too wide, no defect in the new code

- **Important:** the record and the tick of T01.17 said "every read", but the test left out `ledger.tail` and `system.health` without saying so, and both show or count the other person's rows. **Repair:** the exception is named in the test, in §3 and at the tick, and has a test of its own. No behaviour changed.
- **Nits,** corrected: the two commands the write test leaves out are named; projects and tasks are named; the outcome says "new"; one comment in `kernel/projection.rs`.
- It ran the full gate (PASS, 15 steps), the red commit (both tests fail as recorded), 54 mutants (28 caught, 26 did not compile, none survived) and the real programs.

### Independent verifier, round 2, at `c0495b3`: PASS

Corrections only. Three nits: the new test read only the latest 20 events (it now reads all; the test and Clippy ran again, and CI runs the whole gate on it), the gate result was missing here (added), and the ledger also shows types, times and classes, not only IDs and counts.

### Risk note: protected paths

- **ADR 0017:** a dated clarification of §3. No decision is changed or removed.
- **Stage Plan:** T01.17 and T01.18 ticked, a note at S01.14, ticked after the owner's answer. No gate, order or criterion changes.
- **Not touched:** the guard, its policy, CI, the quality scripts, `REVIEW.md` and `AGENTS.md`.

## 5. Close Out

- **Outcome:** as in §1.
- **Safety:** no live node, no new package, no schema change, nothing sent anywhere.
- **Limits used:** two repair cycles (Clippy; the claim).
- **Status:** done. Merged by the owner on 2026-12-28 ([#140](https://github.com/rikuripi/Rikuri-PI/pull/140), `96df844`); Ubuntu and macOS green on `main`.
- **Next:** the owner chose to leave subject tags for later (2026-12-28), which closes S01.14. A follow-up change of documents only records this and ticks it; it is routine.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Subject tags (`domain_ids`, the registry of domains) | Deferred (owner, 2026-12-28, "Leave tags for later") | In ADR 0017 §3; nothing reads them in Foundation-0 | With the first optional extractor that reads them |
| Claims and relations that exist when their concept is merged into a stricter one | Known limit | They never change; the owner can forget one and write it again | If the owner wants a merge to say so |
| A grant on a merged concept has the class of that concept only | Deferred | It names just that one, and nothing honors a grant | Before Stage 6 honors a grant |
| Derived relations through the daemon | Deferred | There is no extractor yet | With the first extractor |
| `ledger.tail`, `system.health`, projects and tasks have no scope | Deferred | One user for each machine today | **Required** before a second user on one machine |
| T01.08 with the retrieval corpus | Open | Needs the corpus of S01.09 | S01.09 |
