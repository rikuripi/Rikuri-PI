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

### Independent verifier, round 1, at `f7e96db`: PASS, no Important finding

It ran the real program for five more cases, among them the original at the place of another folder, a place that can never be read, and an original without its list. Three nits:

- ADR 0014 §4 did not say that the original is only found with its list. Corrected.
- The hint does not name `--drop` for a place that cannot be disconnected. Left as it is: `--drop` said of the original is what this change prevents, and `--copy` always works.
- If a parent of a known place is now an ordinary file, Rikuri says the folder may be there. It errs on the safe side. Left as it is.

Not yet proven: a really failing stick (the read error was made with a directory in the list's place), FAT and exFAT, network folders, systems other than Unix.

## 5. Close Out

- **Outcome:** `--same` for a copy is refused while the original is, or may be, at a place this home knows.
- **Evidence:** both tests, red first; the full gate at `d60a4bb`; the independent check at `f7e96db`; CI on the pull request.
- **Safety:** no live node, no new package, table or file format. A refusal changes nothing in the home or the folder.
- **Limits used:** no repair cycle; one review round.
- **Status:** I2-b is closed. High-risk, so the owner merges it. S01.10 and S01.11 stay open in the Stage Plan until a concept and a claim can be forgotten.
- **Next:** forgetting a concept or a claim.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| `--record-lost` with no record learns folders from newer backups beside it | Deferred | It needs the database of each of those backups; the restore's note warns the owner | If seen in use |
