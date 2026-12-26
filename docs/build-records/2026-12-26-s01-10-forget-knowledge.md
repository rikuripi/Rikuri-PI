# Build Record — S01.10: forgetting a concept or a claim

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-26
- **Stage item:** S01.10, `forget <id>` for concepts and claims, which [the backup slice](2026-12-25-s01-10-backup-and-restore.md) left open
- **Risk tier:** high-risk (erases the owner's data for good; forgotten content must not come back). The owner merges.

## 1. Plan — Task Contract

1. **Outcome:** The owner can forget a concept or a claim, and its words are then gone from Rikuri, its database file, its pages and its search, and no managed restore brings them back.
2. **Scope:** `rikuri-knowledge`, `rikuri-storage` (erasing), `rikurid` (command, check, replay, pages, search, restore), `rikuri-api`, `rikuri-cli`. Not included: forgetting a task or a project; a relation by itself (rejecting it exists); a whole space.
3. **Done when:** after a forget, no file of the home holds the words, or a hash of them that would confirm a guess; T01.10 passes for a concept and a claim; a crash at every point leaves one effect; the full gate passes; one independent check has no Important finding.
4. **Authority:** the next open part of S01.10. What a forgotten concept takes with it is the owner's choice (asked and answered 2026-12-26, §2). No new package.
5. **Limits:** one task; two repair cycles; two review rounds.

## 2. Design

- **Words are not in the history's request hash.** The records of past commands are never deleted. For a concept, another name and a claim they held a hash of the request with its words, which would confirm a guess after a forget. The words are left out, as for texts (ADR 0020 §2), and a retry is compared with the stored row instead.
- **The database file is written anew after such a forget** (`Store::rewrite`). Names and claims are plain text in the database. `secure_delete` zeroes a deleted row, but a row that SQLite had moved can leave a copy in unused page space (found on 2026-12-23 for keys). Rewriting drops those too. It takes a copy of the file in time and memory. A system-call trace showed no temporary file.

**The owner's choice** (decision card, 2026-12-26 02:32 UTC, "Forget those only about it"): forget "Anna", and notes only about Anna go too. A note about Anna and Bob stays, loses its link to Anna, and Rikuri lists it. Recorded in ADR 0017 §9.

- **What goes** (`rikuri-knowledge`, `forget.rs`): the concept, all concepts merged into it, their aliases and relations, and the claims whose subjects all go. A claim goes with its relations. An older claim it had replaced is replaced by the next one, or holds again: otherwise it would point at nothing.
- **One transaction, one event.** `concept.forgotten` or `claim.forgotten` names every row that went (the asked one first), every row that stays and was changed, and every deletion unit. The rows are deleted, not emptied. Each unit gets the tombstone that a forgotten text gets, so the purge, the backup record and the restore are the ones that exist. A row without a deletion unit is refused, since no backup would know of it.
- **Check before the commit** (`candidate/knowledge.rs`): each row that goes is tested against the rule, each row that stays is compared in full, each tombstone too, and the number of changed rows must be exactly theirs. A row the search missed would still point at one that is gone, which the foreign keys refuse.
- **Replay** (`health/knowledge.rs`, `health/content.rs`): from the event alone, with the rule tested again.
- **Pages.** A page of something else can name what was forgotten, for example in a link. The manifest says which pages do. If there are any, all pages are built again, after the owner's own changes on them are kept as edits as at any build. A kept edit of another page that names it stays, and is listed.
- **Restore and other homes.** The record holds the units, not the rule. A home that still has some of the rows deletes exactly those, with the relations that touch them (`knowledge.forgotten`). A backup from when another concept was still merged into it does not take that one along, because the record does not list it.
- **Homes of earlier builds** hold hashes with the words in them. Ledger migration 3 takes them out once, when the home is opened. The requests are not stored, so they cannot be hashed again: a retry of such an old command is refused as a conflict.
- **An index** on `claim.superseded_by` (knowledge migration 3), since each deleted claim is looked for there. It is a one-way upgrade of the home.

## 3. Implement

- `rikuri-knowledge`: `forget.rs`, migration 3. `rikuri-storage`: `Store::rewrite`. `rikuri-content`: `purge` uses it for units that never had a key. `rikuri-ledger`: `of_types`, migration 3. `rikuri-projection`: `showing`, and a link to a page counts as a trace of it.
- `rikurid`: `kernel/forget.rs`, and the parts of the check, the replay, the pages, the search and the restore named above. `rikuri-api`, `rikuri-cli`: `concept forget`, `claim forget`.

**Defect found on the way** (in this change): a page that had named the concept was moved aside by the build, and the same build then named it as a file that may still hold the words, so health said Degraded. The build now clears it. Test: `a_forgotten_concept_is_gone_from_every_page`.

**Changes to existing tests:**

- `the_replay_finds_events_that_cannot_have_happened` used `concept.forgotten` as an event that does not exist. It exists now, so the test names `concept.vanished`; a bad `concept.forgotten` has its own test.
- `an_older_home_gains_the_tables_and_stays_healthy` and the contract test of `rikuri-knowledge` expect schema version 3.
- `s01_14_kill_9…` has two more commands, so 52 cells instead of 44. `s01_10_kill_9_at_every_point_of_a_forget…` runs for a text and for a claim. The backup property makes every other thing a claim.
- The same property expected a forget to say "behind" only if the folder's list is gone. After a restore that did not trust that list, the home may also not recognise the folder, and says so, which is the safe answer. The review found an order of steps that failed for this, on `main` too. The test now allows it after such a restore.
- The contract test of `rikuri-ledger` expects schema version 3.

## 4. Verify

- **Red first** for the hash of the words in the history: the first commit adds both tests, and both fail there.

| Case | Test |
| --- | --- |
| The owner's choice; what is listed; a retry | `a_forgotten_concept_takes_only_what_is_about_nothing_else` |
| An older claim after its successor goes; a merged concept | `a_forgotten_claim_leaves_what_it_replaced`, `a_forgotten_merged_concept_leaves_the_survivor` |
| No file of the home has the words, or a hash of them | `no_file_holds_the_forgotten_words`, `no_hash_of_the_owners_words_is_kept` |
| Any order of commands, crashes and retries | `any_sequence_leaves_state_that_agrees_with_history`; for the rule, `exactly_what_the_rule_says_goes` |
| T01.10 for a concept and a claim, also from a backup in which they hung together differently | `a_forgotten_concept_or_claim_stays_forgotten`, `no_order_of_events_brings_something_forgotten_back` |
| SIGKILL at every crash point, and at every step of a restore | `s01_14_kill_9…`, `s01_10_kill_9…` |
| Pages, kept edits, search | five tests in `projection_service.rs`, one in `search_service.rs` |
| A defect in the plan, the event or the answer; a changed event | `a_forget_that_differs_from_its_spec_is_refused`, `the_replay_finds_a_forget_that_does_not_add_up` |

- **Mutants** on the changed lines: 236 in the first run, of which 24 survived. Cases were added, and the parts they were in ran again (96 mutants, 3 survived), and two more cases caught two of those by hand, the second after the review (I2, I3 below). What is left:
  - `forget_all` of the search does nothing: every search compares with the stored rows first, so it finds the same. The call only takes the words out of memory sooner.
  - The check does not look for a relation listed by itself: one never is without one of its ends.
  - One that only costs time: looking for units when none is unknown.
  - In the content replay, a guard that only matters for a `content.*` event that does not exist.
- **Cost:** 2,000 claims forgotten with one concept, in a home of 6,000: 1.5 s (release build).
- **Full gate** (`9956496`): PASS, 15 steps. An earlier run stopped at a lint in the crash matrix, which only the gate builds with that feature. Again after the review's repairs (`d81c0cf`): PASS, 15 steps. Only documents changed after that.

### Independent verifier, round 1, at `40e47d2`: FAIL, three Important findings

It tried the real programs: 12 homes with 70 random commands each against its own model of the rule, 60 kills at random moments, old and new builds, damaged folders. The feature held up in all of them. It found:

- **I1: a home of an earlier build kept hashes of the forgotten words.** Leaving the words out helped new commands only. Fixed with ledger migration 3, red test first (`an_older_homes_hashes_of_the_words_are_gone_too`).
- **I2, I3: two mutants in the replay survived**, and this record gave a wrong reason why that did no harm. The line is the only one that finds a forget that kept a claim it should have taken. The code was right, the test was missing: added to `the_replay_finds_a_forget_that_does_not_add_up`, which fails with either mutant.
- **Nits:** a claim that only a second home with the same key has stays there, about nothing, and is not listed: now said in ADR 0014 §4 and ADR 0017 §9. The chance failure of the backup property: corrected for the order it found, see §3. The unlisted mutant: listed above.

### Independent verifier, round 2, at `d81c0cf`: PASS, no Important finding

It checked the corrections only. The build on `main` wrote a home with 107 hashes of words. After the upgrade and the forgets, none of them was in any file, also after 30 kills during the upgrade, 30 during a forget, and a restore of a backup that the old build made. Both mutants fail now. Five nits:

- ADR 0003 named a test for the refused retry that does not retry, and said elsewhere that rows are never rewritten. Both corrected. The refusal was checked by hand; no test covers it.
- The README of `rikurid` said that only `claim.list` shows a claim left about nothing. Corrected: search and the pages show it too.
- The backup property can still fail by chance in another order, on `main` too. Deferred, below.
- The second full gate was not recorded. It is now.

Not yet proven: that nothing can be recovered from the disk itself. An SSD or a file system with snapshots may keep old blocks, as for everything Rikuri forgets.

## 5. Close Out

- **Outcome:** the owner can forget a concept or a claim. The words, and hashes that would confirm a guess, are gone from the home's files, and a managed restore does not bring them back.
- **Evidence:** the tests in §4; the full gate at `d81c0cf`; two independent checks.
- **Safety:** no live node, no new package. A forget cannot be undone. Opening a home upgrades the knowledge and the ledger schema to version 3, and an older build then refuses it.
- **Limits used:** one repair cycle; two review rounds.
- **Status:** done. The owner merged it as pull request 131 (`68dd7cb`), at exactly the revision that the gate and round 2 checked, while round 2 was still running. S01.10 and S01.11 are complete. The corrections from round 2 are in documents only and follow in their own pull request.
- **Next:** the next open item of Stage 01.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| The names of spaces, projects and tasks are still in the hashes of their commands | Deferred | None of these can be forgotten yet | With the command that forgets one |
| The backup property fails by chance when `--drop` names a path where two folders were last used | Deferred | The refusal is right, the test does not expect it; rare, and older than this change | Next change to `backup_service.rs` |
| `--record-lost` with no record learns folders from newer backups beside it | Deferred | As in the record of S01.11 | If seen in use |
