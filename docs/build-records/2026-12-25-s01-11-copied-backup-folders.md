# Build Record — S01.11: a copied backup folder never passes for its original

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-25
- **Stage item:** S01.11, the open finding V1 of [S01.10's Build Record](2026-12-25-s01-10-backup-and-restore.md), round 3
- **Risk tier:** high-risk (forgotten content could come back). The owner merges.

## 1. Plan — Task Contract

1. **Outcome:** If a backup folder was copied by hand, Rikuri keeps asking for the original until it was told what was forgotten, also after a full stick or a restore.
2. **Scope:** `rikuri-backup` and `rikurid`: how a home recognises a folder; what a restore says about other folders, and about an earlier restore without a record. Not included: forgetting a concept or a claim; health for a record deleted from an up-to-date folder.
3. **Done when:** both reproductions of V1 fail as tests before the change and pass after it; the tests of S01.10 pass; the full gate passes; one independent check has no Important finding.
4. **Authority:** V1 as named in ADR 0014 when the owner merged S01.10 (pull request 128). No new package, no new table.
5. **Limits:** one task; two repair cycles; two review rounds.

## 2. Design

A home recognises a folder by the change time of its record's file, which no copy keeps. V1 was that a home *without* a noted time accepted anything. It had none after a failed write, because the old time was cleared before the write, and none after a restore.

- **No time, no recognition.** The folder is then named as not told, and a backup to it stops and asks: `--same` or `--copy`.
- **The old time stays until the new one is known.** A write that fails leaves the old record, and its time still fits. A kill in the moment between the two makes the home ask once.
- **A restore notes the time of the folder it reads from,** the only one it sees. It names the others.
- **What any readable record lists is followed,** also where the folder is not recognised: listing is never wrong, only not writing there is safe.

Considered and not taken: a random mark inside the record, noted before the write. It would save the question after such a kill, but needs a new table column, a new format of the record, and leaves a copy made just then unrecognised.

## 3. Implement

- `is_it`, `tell` and `save_backup` in `apps/rikurid/src/kernel/backup.rs`; `known` and `fill` in `apps/rikurid/src/backups.rs`; `writing` is removed from `rikuri-backup`.
- **Tests changed:** `one_folder_learns_from_another` expected a restored home to take the second folder without asking, which is V1; it now gives the answer. So does the SIGKILL test after its kills.

## 4. Verify

- **Red first:** the first commit adds three tests; all three fail there.

| Case | Test |
| --- | --- |
| A full stick, copied to another at the same place | `a_copy_of_a_folder_that_could_not_be_written_is_still_a_copy` |
| A copy, or the original, first seen after a restore; and the way out | `after_a_restore_the_other_folders_are_asked_about` |
| A restore, and `--verify`, after a restore without a record | `a_restore_names_an_earlier_one_without_a_list` |
| SIGKILL at every step of a second backup | `s01_10_kill_9_at_every_step_of_a_backup_and_a_restore` |

- **Mutants** on the changed lines: 19, of which 5 did not compile, 13 were caught and 1 missed: after `--record-lost`, keeping the times that the backup's database holds for other folders. It is harmless: such a time fits only the very file the lost home wrote, never a copy. Dropping them keeps one rule for every restore.

- **Full gate, first run** (`317990e`): PASS, 15 steps.

### Independent verifier, round 1, at `317990e`: FAIL, one Important finding

- **I1.** V1 itself is closed. But the advice printed with it, "back up, then `--drop FOLDER`", names a place and not a folder. With two sticks in one port, or a new place after a restore, it dropped a stick in use, which was then never told.
- **P1**, older: `--record-lost` did not follow the other folders that an untrusted record names.

Repair cycle 1 of 2, each shown by a test first:

- The advice is gone. `--same` takes the folder's ID from its own record, so it can only mean that one, and drops nothing. A backup no longer makes a new folder by itself of one that looks like a copy.
- `--drop` never drops more than one folder; health and the note name it by its ID.
- `--record-lost` joins the folders of the record with those of the backup.

| Case | Test |
| --- | --- |
| Two sticks in one port, before and after a restore; a folder with a new place | `what_rikuri_says_to_do_loses_no_folder` |
| A folder that was moved; `--same` for a certain copy | `a_moved_folder_is_missed_until_the_owner_says_so` |
| P1; a folder that lost its record | `a_restore_without_a_trusted_list_knows_the_folders_it_names` |

- **Tests changed:** those that copied, moved or restored a folder now give the answer Rikuri asks for. The SIGKILL test answers `--same` where a kill fell between writing a record and noting its time.
- **Mutants** on this correction: 53, of which 8 did not compile, 41 were caught and 4 missed: two about which hint is printed and when the note on other folders appears, which have a check now; the harmless one named above; and a hint that would also show for another missing file.

- **Full gate, second run** (`630c4d6`): PASS, 15 steps.

### Independent verifier, round 2, at `630c4d6`: FAIL, two Important findings

I1 and P1 are confirmed fixed. Both new ones need a wrong `--same`, which Rikuri could have noticed. Repair cycle 2 of 2, each shown by a test first:

| Finding | Correction | Test |
| --- | --- | --- |
| I2. After a restore, `--same` for a copy was accepted while the original was connected at its place, because the home had no mark of it | Two with one name are refused, whichever the copy is | `the_same_folder_cannot_be_in_two_places` |
| I3. `--same` for an older copy kept what the original had been told, so a failed write left health healthy | What it was told is what its list says | `a_folder_taken_for_the_same_was_told_what_it_lists` |

- Not changed, for the backlog: with the record gone, `--record-lost` does not learn folders from newer backups beside it; after a restore the listed old entries have no time of a last backup; a full stick is reported as a list that could not be brought up to date.
- **Mutants** on these corrections: 13, of which 1 did not compile, 11 were caught and 1 missed, in the branch for systems other than Unix, which is not compiled here.
- The owner allowed a third round on 2026-12-25, for these two corrections only.

- **Full gate, third run** (`c15658a`): PASS, 15 steps. Only documents changed after that.

### Independent verifier, round 3, at `c15658a`, I2 and I3 only: FAIL, one Important finding

- I3 is confirmed fixed, and I2 as reported.
- **I2-b**, open: `--same` for a copy is accepted while the original is connected at its last place, if its record gives a read error at that moment. The error counts as "not there". What was forgotten later can then come back from the original with health healthy. It needs a wrong answer and a read error at once, and was so before this correction.
- Both repair cycles are used, so it is not corrected here. It is named in ADR 0014 §4, and S01.11 stays open for it.
- Nit: only the place where the folder was last used is looked at, not the places of other known folders.
- Confirmed: no folder that can never be used again, no data lost, no weakened test.

Not yet proven: a really failing stick (the error was injected), FAT and exFAT, network folders, a power cut, systems other than Unix.

## 5. Close Out

- **Outcome:** a copied backup folder no longer passes for its original after a failed write or a restore. Rikuri asks, and the original is missed until it was told.
- **Evidence:** the full gate at `c15658a`; the tests named above, each red first; CI on the pull request. The third independent check **failed** on I2-b, which is open and named.
- **Safety:** no live node, no new package, no new table, no change to the format of a backup or its record.
- **Limits used:** two repair cycles of two; three review rounds, the third by the owner's word.
- **Status:** V1 is closed; I2-b is open. High-risk, so the owner merges it, and may ask for I2-b first.
- **Next:** I2-b, with forgetting a concept or a claim.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| I2-b: a read error counts as an absent folder | Deferred | Both repair cycles are used | The next change; S01.11 stays open |
| `--same` looks at the places of all known folders | Deferred | Narrow, and against the text it prints | With I2-b |
| `--record-lost` with no record learns folders from newer backups beside it | Deferred | Older than this change; the note tells the owner | With I2-b |
| A full stick is reported as full, not as damaged | Deferred | Wording only | If seen in use |
