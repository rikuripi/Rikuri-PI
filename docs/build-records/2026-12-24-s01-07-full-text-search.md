# Build Record — S01.07 Full-text search

| Field | Value |
| --- | --- |
| Change | The owner can search everything they stored by its words, and gets the passage, where it is and who wrote it |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Build Rikuri's full-text search" |
| Branch | `claude/project-thread-p5cnhe` |
| Base | `4acac2c` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.07. Nothing here closes or claims a gate |
| Related ADR / requirement | Architecture §23; [ADR 0018](../architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) §1 and its new clarification; ADR 0017 §2; ADR 0020; PRD PROJ-003 (lexical part) |
| Risk tier | **High-risk**: decrypted private content, forgetting, and the boundary between spaces |
| Status | **NEEDS_OWNER_DECISION**: merge as it is, or first authorize a third, short review round of the last fix |

## 1. Plan — Task Contract

1. **Outcome:** The owner types a few words and finds the message, note or thought that holds them, with a way back to the exact original passage.
2. **Scope:** Stage Plan S01.07. High-risk.
   - `rikuri-search` (new crate): the query, the FTS5 index, and the `VectorIndex` contract, declared only.
   - `rikuri-sources`: one read, which texts are current.
   - `rikuri-api`, `rikurid`, `rikuri-cli`: the read `search.run`, `rikuri search`, the health component `search`, and the forget's step in the index.
   - Not included: a vector backend or its test suite (S01.16), the retrieval corpus and tuning against it (S01.09), the projection (S01.08), task titles, project names, a project's own files, older versions of notes, results by date.
3. **Done when:**
   - `search.run` finds messages, notes, titles, stored texts, concepts and claims, each with its ID, provenance and passage, and a span of that passage opens the same text.
   - Another space's content is not returned, not counted, and does not change the order or the answer (T01.17, for search).
   - After a forget, the text is not found and its words are not in the index (T01.09, for search).
   - An index built anew answers as one kept up to date (T01.08, for this index).
   - Searching writes no file, and no word of a text or query is on disk.
   - Chinese, Japanese and Korean words are found inside a sentence (T01.13, for search).
   - Nothing in a query is an operator. A text that cannot be read is counted, not hidden.
   - The CLI and the in-process adapter give the same answers.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.07 under AGENTS.md §6, "Continuing work", after the owner merged S01.06 (PR 121). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package: FTS5 is part of the SQLite already bundled. One independent check. **The owner merges**, and by merging accepts the clarification of ADR 0018.
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

I will know this works when a note and a chat imported on this machine are found by words inside them, the passage opens as a span, and after `content forget` the same search finds nothing.

## 2. Design

- **In memory only.** FTS5 has no encryption, and its list of words and places is nearly the text itself. On disk it would undo ADR 0020. In memory there is no file to protect, back up or purge. The price is reading every text at the first search after a start.
- **Up to date by comparison.** Each search compares the ledger's newest sequence number with the one the index was built at. If it moved, the index is compared with the canonical rows, and only what differs is read, added or removed. So a missed notification cannot leave it wrong.
- **An index for each space**, each in a database of its own. `bm25` weighs a word by how rare it is among all texts; with one index, others' texts would change the owner's ranking.
- **The index keeps no stored text**, only words and places. A result's text and labels come from the canonical store in the same transaction, so nothing forgotten can be shown. The exception is a concept: its names are short and joined from several rows, so they and their label are kept beside the index, and collected anew whenever canonical state has changed.
- **A concept's label covers every name shown with it**: the strictest class of all concepts merged into it (ADR 0017, PRD SEC-023).
- **A forget** removes the unit's entries after the commit and makes FTS5 rewrite its index, because a deletion alone only marks them.
- **A query** becomes quoted strings, joined by AND. Runs of Chinese, Japanese and Korean are cut by the character, in texts and queries alike.
- **The passage** is FTS5's own best snippet, computed on the canonical text alone, with its place counted in characters as spans count them.
- **`search.run` takes no idempotency key and writes nothing**, so it has no crash points; a killed daemon loses only the index.

Module Contracts: new `rikuri-search`; changed `rikuri-sources`, `rikuri-api`, `rikurid`, `rikuri-cli`.

## 3. Implement

- `SearchIndex` in `crates/rikuri-search/src/index.rs`; the command in `apps/rikurid/src/kernel/search.rs`.
- A failure of the index is not counted against the store's health.
- The client waits ten minutes for a search instead of 30 seconds.
- **Test code changed besides new tests:** the unit test of the client's waiting times covers the new one and has a new name. No assertion was removed.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| Every kind, with ID, provenance and passage; a span opens it | Pass | `every_kind_is_found_with_its_passage_and_origin`, `a_passage_can_be_opened_as_a_span` (`rikuri-search`), `an_answer_says_what_was_found_where_and_from_whom` (`rikurid`) |
| Another space cannot be told from an empty one | Pass | `another_space_cannot_be_told_from_an_empty_one` |
| Forgotten: not found, and no word left | Pass | `a_removed_text_leaves_no_word_behind`, `what_is_forgotten_is_out_at_once_and_stays_out`, `a_forgotten_text_is_out_of_the_index_before_the_answer` (`rikurid`) |
| A rebuilt index answers the same | Pass | `a_rebuilt_index_answers_the_same` (random sequences) |
| No file written, no word on disk | Pass | `searching_changes_no_file` (`rikurid`), `nothing_of_the_index_is_a_file` |
| Words inside a sentence without spaces | Pass | `words_are_found_as_a_person_means_them` |
| No operators; unreadable texts counted | Pass | `a_query_is_only_quoted_strings`, `a_text_that_cannot_be_read_is_counted`, `health_tells_what_search_could_not_read` (`rikurid`) |
| CLI and in-process agree | Pass | `a_search_is_the_same_through_both_adapters` |

- **Time and memory**, measured once here (4 cores, release build, made-up messages of 170 words, files already in the system's cache):

| Messages | First search | Next, nothing changed | Next, after a change | Forget one chat of 50 | Memory of the process |
| --- | --- | --- | --- | --- | --- |
| 10,000 | 0.5 s | 10 ms | 26 ms | 45 ms | 21 MB |
| 100,000 | 5.8 s | 62 ms | 0.24 s | 0.36 s | 99 MB |

  The word searched for was in many of them. These are not the scale record of T01.20 and do not show what a real archive on a slow disk takes.

- **By hand** with the built `rikurid` and `rikuri`: two notes imported from a folder; `search '"blue suitcase" piano'` and `search 东京` gave the note with its passage; after `content forget` the same words gave nothing; `!!` was refused with exit 3; the daemon's log named the command and never the words.
- **Mutants** on the changed lines, before the review: 137, of which 24 did not compile, 105 were caught and 8 missed. Tests were added for all eight (an original that is not text, wrong labels, a wrong key, the index right after a forget), and a second run of the functions concerned caught them. Each mutant ran against the inline tests and the test files that reach search, a part of the full suite.

### Review round 1 (independent verifier, at `824630a`): Fail, one Important

- **I1, Important, fixed.** After a merge, a `secret` or `local_only` concept's name was returned under the surviving concept's label, for instance `normal`. Nothing passes results to a model or the cloud yet, so nothing leaked. Now the strictest class of all merged concepts is given, and the origin is the owner's only if every name is. Red run first: `a_merged_concept_keeps_the_strictest_label` failed with `Normal` instead of `Private` (commit `6631a81`), and passes with the fix (`8cc7dc6`).
- **Nit, fixed.** A passage longer than 600 characters was cut from its start, so it could miss the match. Red run: the new case in `one_endless_word_does_not_make_an_endless_passage`, same commits. That case was then rewritten to three, because mutation showed the first fix's condition was not tested; the fix became one formula without the condition.
- **Nits, recorded.** With a damaged text among the best results, a limited answer can be short once (README). Korean stored as separate letters is not matched by syllables (README). The sentence on what the index keeps, above, and the risk note, below, are corrected.
- The verifier's own run of the full gate passed, and its 137 mutants left none missed.
- **Mutants of the repair:** 16, of which 5 did not compile and 11 were caught.
- This was repair cycle 1 of 2.

### Review round 2 (corrections only, at `f9eb7ec`): Fail, the rest of I1

- **I1, second half, fixed.** A result states the class twice: in `provenance`, corrected after round 1, and beside it from the surviving concept's own row, still `normal`. Round 1 named only the first, and the fix did not look for a second. Now both are written from the same value, for every kind of result. Red run first: `a_result_has_one_privacy_label` failed with `normal` instead of `private` (commit `4902e12`).
- Everything else of round 1 was confirmed as corrected or recorded; no new finding.
- This was repair cycle 2 of 2. A third review round is the owner's to authorize (AGENTS.md §4, §5), so **no independent check has seen this last fix yet**.

### Risk note for protected paths

The change edits two protected documents. ADR 0018 gets a dated clarification, that the full-text index lives in memory only and one for each space; no accepted rule is removed or loosened. The Stage Plan gets the tick of S01.07 and nothing else. No control, CI, guard or quality script is changed.

### Final state

- **By hand after the last fix**, with the built programs: a `secret` and a `local_only` concept, each merged with a `normal` one in both directions and taken apart again; both labels were the strict one while merged, and each concept's own afterwards.
- **Full gate:** `scripts/quality/full-gate.sh`: `RESULT: PASS (15 steps)` at `824630a`, `f9eb7ec` and, after the last fix, `9e73a4c`. Only this record changed after that.
- **Not yet proven:** an independent check of the last fix (`9e73a4c`); a real archive on the owner's machine; the macOS run; CI, which runs on the pull request.

## 5. Close Out

- **Outcome:** `rikuri search` finds what the owner stored by its words, with the passage, its place and its origin.
- **Limits used:** two repair cycles of two, two review rounds of two.
- **Safety:** no live node was involved, no third-party package was added, no migration, no new file in the home. To undo, revert the merge; nothing stored is affected.
- **Artifacts:** scratch homes, mutation output and the measuring program were outside the repository and are removed.
- **Next:** S01.08, the projection, after the owner merges this.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| A vector backend | Deferred | The owner chooses after the experiment | E7, S01.16 |
| Ranking quality; looser matching; newer first | Deferred | Needs texts to judge by | S01.09 |
| Task titles, project names, a project's files, older versions of notes | Deferred | Not in S01.07 | When the owner needs them |
| A limited answer that is short once beside a damaged text | Deferred | It says so, and the next search is complete | If seen in use |
| Korean and kana stored as separate parts | Deferred | Needs text normalization, a dependency | When the owner has such text |
