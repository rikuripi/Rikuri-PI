# Build Record — S01.02 sources, conversations and messages, second slice (`rikurid`)

| Field | Value |
| --- | --- |
| Change | `rikurid` and `rikuri` can capture a chat or note, add versions and messages, point at a passage, and list and read them |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Build Rikuri's conversation and message records" |
| Branch | `claude/s01-02-sources-service-17980638651421` |
| Base | `4fc2c07` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.02. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §7, [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md), ADR 0003, ADR 0005; [first slice](2026-12-23-s01-02-sources-and-messages.md) |
| Risk tier | **High-risk**: canonical state, private data, a migration that existing homes receive |
| Status | Done; waiting for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner can put a chat or a note into Rikuri through the running program, read it back, point at an exact passage, and forget it as a whole.
2. **Scope:** Stage Plan S01.02, **second slice**. High-risk.
   - `rikurid` registers migration `sources` v1. From then on version 1 is frozen.
   - Four writes: `source.capture` (with its conversation, for a chat), `source.update` (a new version), `message.add`, `span.create`. Six reads: `source.list`, `source.show`, `source.read`, `message.list`, `message.show`, `span.show`. Forgetting is the existing `content.forget` on the source's deletion unit.
   - Each write: one event, its exact-effect check before the commit, and its part of the ledger replay.
   - `rikuri-sources`: the reads the daemon needs to check itself (every row, a conversation's message count).
   - `rikuri`: `source`, `message` and `span` subcommands.
   - Not included: importers, anything over the 64 KiB request, a whole chat in one write, and recognising a repeated import (S01.03); `idea`, `artifact`, span-to-claim relations; search; backup.
3. **Done when:**
   - Through the real `rikuri` and `rikurid`, a chat with a title, branches and a later version reads back exactly after a restart; a span gives its passage; nothing read back carries instruction authority.
   - After `content.forget` of its unit no text or title of it can be read or found in the home, nothing can be added to it, its rows stay, and other sources are untouched.
   - Neither text nor title, nor a hash of either, reaches the database, ledger, idempotency record or log. A retry with another text or title is a conflict.
   - SIGKILL at each crash point of each write leaves no change or the whole change; the retry gives one effect.
   - A write whose rows, event or answer differ from its spec is refused before the commit; source rows that disagree with the ledger, in either direction, quarantine writes.
   - A problem with the master key stops new source text, as it does for `content.put`.
   - A home made before this change opens, gains the tables and stays healthy.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.02 under AGENTS.md §6, "Continuing work", after the owner merged the first slice (PR 111, 2026-12-23). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

## 2. Build

- Every write goes through the one-transaction path that `content.put` uses: retry check, plan, event, record, exact-effect check, commit. The same crash points apply.
- One event for each write: `source.captured`, `source.updated`, `message.added`, `span.created`. They hold IDs, kind, class, role, times, counts, positions and the importer's tag, and never a text or a title.
- A text and a title are left out of the request hash, because a hash of a short text can be guessed. A retry's words are compared with what is stored.
- The candidate check compares each new row and text with the request. The replay compares source events with source rows and with the encrypted items they stored, in both directions.
- `rikuri` reads text from standard input. A title is an option, so it can stay in the shell's history.

**Rollback:** revert the merge. **It is one-way for a home once a source is captured there.** The build before this one does not know the new events, so it refuses to write in that home (quarantine) and can still read what it knows. Tried with both builds on one home (§4). With nothing captured, the older build opened an upgraded home and wrote in it (tried by the verifier).

## 3. Debug

Mistakes found while testing, all in the tests:

- A fixture gave a space to another owner by changing its ID, which a foreign key refuses. It now gives the space itself to another actor.
- A test looked for an ID's text form in debug output, which prints the number. It now looks for the field. The first full gate found this one.
- **The secret scan stopped the second full gate.** It took a made-up label in a test (`idempotency_key = 'planted-...'`) for a key. No secret was involved. The scan reads history, so changing the line was not enough. An exception in the scan's rules would loosen a control, which is the owner's decision; the work was put in one commit on a new branch from main instead. The first branch, `claude/s01-02-sources-service-179806214111732`, stays on GitHub with nothing unique in it.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence (`apps/rikurid/tests/source_service.rs` unless named) |
| --- | --- | --- |
| Reads back exactly after a restart; spans; no authority | Pass | `a_chat_reads_back_as_it_was_captured`, `a_note_has_no_conversation_and_a_later_version_keeps_the_first`, `the_list_pages_and_shows_the_latest_title`; `source_subcommands_give_the_same_envelopes` (CLI); by hand, below |
| Forget | Pass | `forgetting_a_source_takes_all_its_words_and_nothing_else`; by hand |
| No text, title or hash left | Pass | `no_words_or_hash_of_them_are_stored_anywhere`; by hand |
| Retry and conflict | Pass | `a_retry_gives_the_first_answer_and_other_words_under_its_key_are_a_conflict` |
| Refusals change nothing | Pass | `requests_that_cannot_be_carried_out_change_nothing`, `another_owners_sources_are_not_found` |
| SIGKILL at each crash point | Pass, 16 cells | `s01_02_kill_9_at_every_point_of_every_source_write_then_one_effect` (`tests/crash_matrix.rs`); in-process: `every_crash_point_of_every_write_recovers_with_one_effect` |
| A wrong plan, row, event or answer is refused | Pass | `src/kernel/sources_check_tests.rs`, 3 tests |
| Drift quarantines writes, both directions | Pass | `the_replay_finds_every_kind_of_drift`, `the_replay_names_every_kind_of_lost_row`, `the_replay_finds_events_that_cannot_have_happened` |
| Master key problem | Pass | `a_bad_key_file_stops_new_words_only` |
| Older home | Pass | `an_older_home_gains_sources_and_stays_healthy`; by hand with the older build |

- **By hand,** with the real programs built from `4fc2c07` and from this change, on one home: the older build made the home and stored a text; this build upgraded it (`sources: 1`, all five components healthy), captured a titled chat with two messages and a passage, and read them back after a restart.
  - Search for the words on disk: the first try looked for two letters (`zq`) and one file matched. Repeated 12 times, one run matched too: in the database's log file, at one fixed place, **before any text with those letters was stored**. It is a chance pair. The phrases themselves matched nothing in those 12 runs, and longer words matched nothing in 6 more (running, restarted, and after forgetting; the daemon's log included), while a stored ID was found each time.
  - The older build then refused `task.create` with `quarantined`, and still answered `state.show`.
  - This build opened the home again with no quarantine. `content.forget` erased 4 items; the message answered `invalid_state`; the source's rows stayed with no title; one blob, the unrelated text, was left.
- **Full gate** at `8c478ea`: `scripts/quality/full-gate.sh` `RESULT: PASS (15 steps)`, 466 tests, none failed.
- **Rust mutants** on the changed lines at `8c478ea` (`cargo mutants --in-diff`): 143, 109 caught, 34 unviable, none missed, none timed out. Run without the `crash-injection` feature: with it, three CLI tests that expect a healthy daemon fail before any mutant is made, at least one of them older than this change. The crash matrix ran in the gate.
- **Independent verifier, round 1** at `84f4aa7`: **PASS**, no Important finding. It ran its own gate (15 of 15) and mutants (none missed), odd text through the real programs, a SIGKILL, damaged title files, a search of the home for texts, titles and four other kinds of hash, and both builds on one home. Its four nits: titles come back without a provenance label and two reads grow with versions (both now stated in the README, and deferred below), the mutant settings, and a comma. Only documents changed afterwards.
- **Not yet proven:** power loss; the macOS run; a real export; T01.06, T01.13 and T01.17.

## 5. Close Out

- **Outcome:** through the running program, a chat or note can be stored, read back exactly, quoted by passage and forgotten as a whole.
- **Limits used:** no repair cycle of two, one review round of two.
- **Safety:** a home becomes one-way once a source is captured (§2). No live node, real chat or personal data was involved.
- **Artifacts:** scratch copies, test homes and mutation output were outside the repository and removed. The first branch stays (§3); deleting it is the owner's decision.
- **Status:** `DONE`, waiting for the owner's merge.
- **Next:** S01.03, the importer contract, after the merge.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| More than 64 KiB in one text; a whole chat in one write | Deferred | The request limit; importers need their own path | S01.03 |
| Recognising a repeated import | Deferred | Needs its own decision (keyed hashes, ADR 0020 §2) | S01.03 |
| `idea`, `artifact` | Deferred, S01.02 stays unticked | No Stage 01 importer makes them | A later slice of S01.02 |
| Relations from a span to a claim | Deferred | They change the `knowledge` tables | A later slice of S01.02 |
| `message.list` gives no text | Kept | A page of texts would pass the answer limit; `message.show` gives one | If a reader needs it |
| Titles in lists carry no provenance label | Deferred | Nothing gives these lists to a model yet | Before anything does |
| `source.show` has no pages; `source.list` reads every version | Deferred | 301 versions with long titles took 0.47 s and gave 1.3 MB | When imports make many versions |
| The importer's tag is stored in clear | Kept | It names a program, not a person; the README says so | If an importer needs more in it |
