# Build Record — S01.11: an original that cannot be read is not absent

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-26
- **Stage item:** S01.11, the open finding I2-b of [the copied-folder correction](2026-12-25-s01-11-copied-backup-folders.md), round 3
- **Risk tier:** high-risk (forgotten content could come back). The owner merges.

## 1. Plan — Task Contract

1. **Outcome:** `rikurid backup --same` for a copy is refused while the original is connected at a place this home knows, also if the original cannot be read at that moment.
2. **Scope:** `same_folder` in `apps/rikurid/src/kernel/backup.rs`, one error in `rikuri-backup`, its hint, and the documents that name the open case. Not included: `--record-lost` learning folders from newer backups when the record is gone; forgetting a concept or a claim.
3. **Done when:** a test for a read error and one for the places of other known folders fail before the change and pass after it; the tests of S01.10 and S01.11 pass; the full gate passes; one independent check has no Important finding.
4. **Authority:** I2-b as named in ADR 0014 §4 when the owner merged pull request 129. No new package, table or file format.
5. **Limits:** one task; two repair cycles; two review rounds.

## 2. Design

Before it takes a folder for one it knows, the home looks at every place where it knows a folder to be. At each place there are four answers:

- **It is the folder that was named,** by another path: no matter.
- **The original's list is there:** refused, as before.
- **No list, or the list of another folder:** the original is not there.
- **Anything else** (a read error, a damaged list): it may be there. Refused, with the place and the reason.

The way out is always open: disconnect what is at that place, or say `--copy`, which looks nowhere and forgets nothing.

## 3. Implement

- `same_folder` in `apps/rikurid/src/kernel/backup.rs` looks at the place of every known folder. A place that holds the original is named before one that cannot be read.
- `BackupError::MaybeTwice` names the place and the reason; `BackupFolder::at` looks at another place with the same key.
- ADR 0014 §4 no longer names the case as open.
- No existing test was changed.

## 4. Verify

- **Red first:** the first commit adds both tests, and both fail there.

| Case | Test |
| --- | --- |
| The original's list gives a read error, or is damaged; the way out with `--copy`; the original is told afterwards | `an_original_that_cannot_be_read_is_not_given_up` |
| The original at the place of another known folder, readable or not | `the_original_is_looked_for_at_every_known_place` |

- After the fix: `backup_service` 31 passed, `rikuri-backup` 14 passed.
- **Mutants** on the changed lines: 9, of which 2 did not compile and 7 were caught.
- **Full gate** (`d60a4bb`): PASS, 15 steps. Only documents changed after that.
