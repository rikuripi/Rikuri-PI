# Build Record — S01.10 and S01.11: backup, restore, and forgetting that lasts

| Field | Value |
| --- | --- |
| Change | `rikurid backup` and `rikurid restore`: an encrypted copy of a Rikuri home, and a way back that brings back nothing forgotten |
| Date | 2026-12-25 |
| Author / agent session | Claude Code project session "Build Rikuri's backup and restore" |
| Branch | `claude/project-thread-52bn7h` |
| Base | `44b22b4` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.10 and S01.11. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0014](../architecture/adr/0014-backup-restore-and-lasting-forgetting.md) (proposed here), [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md) §4, §8; Architecture §39; T01.10, T01.11, T01.14, T01.15 |
| Risk tier | **High-risk**: recovery, deletion and all private content |
| Status | IN PROGRESS |

## 1. Plan — Task Contract

1. **Outcome:** The owner can lose the whole computer and get Rikuri back from a backup and the spare key, and something forgotten stays forgotten even when the backup is older than the forgetting.
2. **Scope:** Stage Plan S01.10 without two parts, and S01.11, which cannot be separated from a restore that is safe to ship. High-risk.
   - `rikuri-backup` (new crate): the backup folder's format, the record of what was forgotten, and the folders the home knows.
   - `rikuri-content`: a key for backups derived from the master key; the encrypted files, out and in. `rikuri-storage`: a snapshot of the database.
   - `rikurid backup FOLDER`, `rikurid backup --drop FOLDER`, `rikurid restore [--verify] BACKUP SPARE`, run while the daemon is stopped; the daemon tells the known folders of each forget, and health says when one could not be told.
   - Not included: the spare key (done, 2026-12-23); **forgetting a concept or a claim**, which is the rest of S01.10 and its own change after this one; a backup while the daemon runs; schedules; sharing files between backups; rich recovery UI.
3. **Done when:**
   - Back up, wipe, restore with the spare: every text, chat, note, concept, claim, project and task reads as before, with the same IDs, and the ledger agrees with the state.
   - T01.10, through the real program: create, back up A, forget X, back up B, wipe; X cannot be read, found or projected after restoring B, nor after restoring A. A without a trustworthy record is refused. Also over random orders of put, forget, backup and restore.
   - A damaged, changed, incomplete or foreign backup is refused, and leaves no home behind. An existing home is never touched.
   - A backup folder holds no readable word, title, name or claim, and not the key.
   - SIGKILL and a failed write at every step of a backup leave no backup that looks complete and is not (T01.14), and at every step of a restore either no home or the whole one.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** The owner's Stage 01 direction (2026-12-22). Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package; one more feature (`serialize`) of `rusqlite`, which is already used. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

I will know this works when a chat is forgotten, a backup from before that is restored on an empty machine, and no file of the restored home holds the chat or its key.

## 2. Design

The decisions are in ADR 0014. Three of them are the owner's to look at when merging:

- **A backup is a directory, not a `tar` file.** The plan's Adopt table names "tar + JSON manifest". A `tar` package would be a new dependency and give nothing here.
- **A restore stops when it cannot know what was forgotten.** `--record-lost` is the one way past it, and health then says so for as long as that home lives.
- **The daemon must be stopped** for a backup and a restore.

How it is built:

- **The restore forgets through `content.forget`,** as the owner would, so the history, the candidate check and the replay see nothing special, and it does so before any text's file is copied.
- **While it is being built, a home knows no backup folder.** Otherwise a trial restore would write to the real ones.
- **The record names the other folders.** Found by a test: a home restored from a backup older than the second folder did not know that folder, and health called everything fine.
- **What a folder lists as forgotten is forgotten here too,** at the start and after each forget, by the same `content.forget`.
- **A record is compared with every directory that has a manifest,** also one the owner renamed.
- **Test hooks.** `Step` is called before each change to the disk. In the library a test makes it fail; in a `crash-injection` build `RIKURI_STOP_AT_STEP` stops the program there for a SIGKILL. The production build has neither the variable nor the wait.

Module Contracts: new `rikuri-backup`; changed `rikurid`, `rikuri-content`, `rikuri-storage`, `rikuri-projection`.

## 3. Implement

- The folder, the record and the tables in `crates/rikuri-backup`; the key for backups in `crates/rikuri-content/src/backup.rs`; `Store::snapshot`; the commands in `apps/rikurid/src/backups.rs`; telling the folders, and health, in `apps/rikurid/src/kernel/backup.rs`.
- `rikurid key` and the new commands share how they open a stopped home and refuse a place inside it. Its messages are the same.
- **Test code changed besides new tests:** none.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| Back up, wipe, restore: everything reads as before, with the same IDs, and the ledger agrees | Pass | `everything_comes_back` compares all state, every event, lists, search and kept edits, before and after |
| T01.10 with A, with B, and A without a trustworthy record | Pass | `what_was_forgotten_stays_forgotten`, `a_restore_without_a_trustworthy_record_stops` |
| E3: random orders of put, forget, backup, restore and a folder that is away | Pass | `no_order_of_events_brings_something_forgotten_back` |
| A damaged, changed, incomplete or foreign backup is refused, and leaves no home | Pass | `verify_tries_it_out_and_keeps_nothing` (each file, at several places, and missing), `wrong_keys_names_and_places_are_refused`; `tests/backup_folder.rs` in `rikuri-backup` |
| An existing home is never touched | Pass | `a_restore_never_touches_what_is_there` |
| A backup folder holds no readable word | Pass | `everything_comes_back` searches every file for the texts, titles, labels, a claim, a project's name and SQLite's own header |
| A folder that was away is told later, and health says so until then | Pass | `a_folder_that_was_away_is_told_later`, `one_folder_learns_from_another` |
| T01.14: SIGKILL and a failing disk at every step | Pass | `s01_10_kill_9_at_every_step_of_a_backup_and_a_restore`, `s01_10_kill_9_at_every_point_of_a_forget_and_backups_still_learn_of_it`; `a_write_that_fails_at_any_step_harms_nothing` |
| T01.15: what Rikuri does not claim | Pass | "Back up and restore" in the README, ADR 0014 §4 |

- **Mutants** on the changed lines: a first run of 301 left 38 missed. Tests were added for what they showed: a home in doubt, a text that no longer decrypts, a restore killed while it clears up after another, and a folder that knows more than the home. That last one showed a real gap: a home restored without a record did not forget what another folder later told it. It does now. A second run on the lines of the backup code, 230 mutants, left 8:
  - Two flushes of a directory to disk and the one of the home's parent directory, which only a power loss shows.
  - `step`, twice: it exists in the `crash-injection` build only, which that run did not use. The crash matrix does.
  - The order in which a half-made home is removed. The crash matrix catches it (tried by hand).
  - Removing the trial copy: it is removed a second way when that is skipped.
  - One in health, "still here"; `what_is_known_to_be_forgotten_and_still_here_shows_in_health` was added for it.
- **Full gate, first run** (`3866137`): stopped at `test`, one failure. `failing_reads_turn_the_store_unhealthy_then_critical` showed that the new backup check, a read of its own that succeeds, hid a failing store in health. It is now part of the consistency check's one read.
- **Full gate, second run** (`b217800`): PASS, 15 steps.

### Independent verifier, round 1, at `b217800`: FAIL, four Important findings

Each was repeated here by a test before it was corrected (`56f3e35`: four tests, four failures).

| Finding | Correction | Test |
| --- | --- | --- |
| I1. A backup into a folder without a record first wrote an empty one. Killed there, an older backup's restore trusted it and brought back what was forgotten | A record begins with all that is known | `s01_10_kill_9_while_a_record_is_begun_again_brings_nothing_back` |
| I2. Records were compared by how many things they list. A new one, begun by a home that did not know everything, passed once it was long enough | Each backup holds the list itself; a home restored without a record has a named gap, and vouches only for its own backups | `a_record_begun_again_does_not_vouch_for_older_backups`, `a_record_with_a_gap_vouches_only_for_backups_with_the_same` |
| I3. Two sticks used at one place counted as one folder, so the one in the drawer looked up to date | A folder has an ID of its own | `two_sticks_at_one_place_are_told_apart`, `a_copy_of_a_folder_is_told_apart_and_a_moved_one_is_not` |
| I4. A home with one unreadable text was backed up, and no restore accepted it | Every text is read before a backup is made, and the bad one is named | `a_text_that_cannot_be_read_is_named_and_not_backed_up` |

- **Mutants** on the corrected lines: 74, of which 10 did not compile, 61 were caught and 3 were missed: the name of an unfinished backup, the hint for an unreadable text, and which of two folders at one place is dropped. Each has a test now.
- The random orders of E3 now also lose the record.
- **Tests changed:** `a_home_in_doubt_is_neither_backed_up_nor_restored` expected the behaviour of I4 and is now `a_home_in_doubt_is_not_backed_up`; `a_record_is_trusted_only_if_no_backup_knows_more` compares lists instead of numbers; one expected message changed with its text.
- **Nits:** an unreadable backup beside the record is now named also when its manifest is missing, and the ADR says what that means; the README says what a cut-off restore leaves. Not changed: health does not notice a record deleted from a folder that is up to date (the next backup says so); the snapshot in memory is not wiped (in the Module Contract's limitations).

- **Full gate, third run** (`b7eb0b3`): PASS, 15 steps.

### Independent verifier, round 2, at `b7eb0b3`: FAIL, two Important findings

I1, I4 and the reported cases of I2 and I3 are confirmed fixed. Open, and with the owner (AGENTS.md §5):

- **R1.** A copied backup folder has the ID of its original. If the copy is used while the original is away, the original is no longer reported as behind, and a plain restore from it brings back what was forgotten since. For a copy at another path this is a regression of the correction of I3.
- **R2.** A home restored from a folder that was behind writes its own date into the record. A later restore of another backup there then names too late a time as "last told", so something forgotten in between can come back under a wrong date. This was so before the corrections too.

The owner chose on 2026-12-25 to have both corrected and checked in a third round, limited to these corrections. Both were repeated by a test first (repair cycle 2 of 2).

| Finding | Correction | Test |
| --- | --- | --- |
| R1 | A folder is recognised only where, and exactly as, the home left it; anything else is a new one, and the old one is missed until it is connected or dropped | `a_copy_does_not_stand_in_for_its_original` |
| R2 | Every record names the times its home could not know about, and every restore says them | `what_a_restored_home_cannot_know_is_said_at_every_later_restore` |

- **Tests changed:** `a_copy_of_a_folder_is_told_apart_and_a_moved_one_is_not` expected a moved folder to be recognised by itself, which is what hid R1; it is now `a_moved_folder_is_missed_until_the_owner_says_so`. The table test no longer moves a known folder.
- **Mutants** on these corrections: 46 with the real program's tests, of which 8 did not compile, 36 were caught and 2 missed: a kill between writing a record and remembering its mark, and which folder the note about a new one names. Both have a check now, and a mutant of each fails it.
- **Nits:** the hint for an unreadable text says that a whole chat is forgotten; E3 now knows for each restore whether it must work or be refused. Not changed: `--drop` drops every folder last used at a place if none is connected there, and says how many; one folder seen through two mounts counts as two.

- **Full gate, fourth run** (`ca36ba0`): PASS, 15 steps.

### Independent verifier, round 3, at `ca36ba0`, R1 and R2 only: FAIL, one Important finding

- **R2** is confirmed fixed. **R1** is fixed as reported, and remains in one form (**V1**): when a write of the record failed (a full stick), or after a restore, the home has no mark for the folder, and takes any copy at its place for it. The original is then not missed, and a plain restore from it brings back what was forgotten. Both repair cycles are used, so it is corrected as a change of its own, after this one; the owner may ask for it first.
- V1 is named as an open limit in ADR 0014 §4, the Module Contract and the README.
- Nits, also named there: the text of a restore does not mention an earlier restore without a record (health does); a changed attribute of the record's file makes the folder count as a copy; two homes with one key join only at a backup.
- Confirmed: no good backup that cannot be restored, no data lost, no health without a way out, no weakened test; 46 mutants, none missed.

Not yet proven:

- **T01.11**, a restore on a clean Ubuntu machine from the documents alone. The commands ran as the README has them, but on the machine that made the backup.
- **T01.12**, a real migration through backup, upgrade and restore. No migration has followed the first backup yet. A restore opens the database with the current program, which migrates it.
- **A power cut.** SIGKILL does not lose what the system has not written yet. The flushes to disk are there, and no test here can show one missing.
- **A real USB stick or network folder.** Every folder here was on the container's own disk.

## 5. Close Out

- **Outcome:** `rikurid backup FOLDER` makes a complete, encrypted backup, and `rikurid restore` builds the home again from it and the spare key, leaving out what was forgotten since, or refusing if it cannot know.
- **Evidence:** the full gate, `RESULT: PASS (15 steps)`, at `ca36ba0`; only documents changed after that. CI runs on the pull request. The third independent check **failed** on V1, which is open and named.
- **Safety:** no live node was involved, no third-party package was added. One new migration component with four small tables. Files are written only in the folder the owner names, all encrypted. To undo, revert the merge; existing backups then wait for the program to return.
- **Limits used:** two repair cycles of two; three review rounds, the third by the owner's word.
- **Status:** done within its contract, with V1 open. High-risk, so the owner merges it. S01.10 and S01.11 stay unticked.
- **Next:** correct V1, then forgetting a concept or a claim.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| V1: a copy passes for its original after a failed write or a restore | Deferred | Both repair cycles are used | The next change |
| `content.forget` for concepts and claims | Deferred | A change of its own | After V1; S01.10 stays open |
| The text of a restore names an earlier restore without a record | Deferred | Health says it | With V1 |
| Health notices a record deleted from an up-to-date folder | Deferred | The next backup says it, and a restore refuses | With V1 |
| Backups on a schedule, beside a running daemon | Deferred | Not in S01.10 | When the owner uses backups |
| Texts shared between backups | Deferred | Space only | A new format version |
| T01.11, T01.12, a power cut, a real USB stick | Not yet proven | See section 4 | T01.12 at the next migration, the others with an install |
