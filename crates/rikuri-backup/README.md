# rikuri-backup — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan items S01.10 and S01.11. `rikurid` calls it.

## Purpose

Keeps encrypted backups of a Rikuri home in a folder, and beside them one record of everything that was forgotten, so that a restore from an old backup does not bring it back ([ADR 0014](../../docs/architecture/adr/0014-backup-restore-and-lasting-forgetting.md)).

## Owns

- The format of a backup folder: `forgotten.rikuri`, and one directory for each backup with `manifest.rikuri`, `database-NNNN` and `content-NNNN`.
- When a backup is finished: written under `.unfinished`, read back, renamed. What an interrupted one left is removed by the next.
- When a record can be trusted for a backup (`trusted_record`): authentic, listing all that each readable backup beside it knew, and with the same gap.
- What tells a folder from another (the ID in its record) and from a copy of itself (`mark`, the change time of the record's file).
- The tables of the `backup` component: the folders a home knows, how much each was told and the mark it left there, when something may have been forgotten unheard, what was forgotten that this database never held, and the backup the home came from.

## Must not own

- The backup key and its cipher, the encrypted files and what is forgotten (`rikuri-content`); the snapshot (`rikuri-storage`).
- The commands, the order of a restore, telling the folders after a forget, and health (`rikurid`).
- Forgetting itself. It carries IDs, and never deletes a stored text.

## Trust level / boundary

Trusted kernel code over an untrusted folder. Nothing read there is used before it is opened with the backup key and matches what it should be. No length from outside the sealed manifest decides how much is read into memory.

## Canonical data touched

`backup_folder`, `backup_forgotten` (only grows, by trigger), `backup_unheard` and `backup_origin`. Outside the home, only files in the folder the owner named.

## Public contracts / interfaces

- `BackupFolder::new(dir, key, step)` with `begin_record`, `record`, `trusted_record`, `heard`, `mark`, `is`, `write_record`, `backups`, `save`; `Forgotten`, `OtherFolder`, `Heard`, `Trusted`, `NewBackup`, `RECORD`.
- `Backup::open(dir, key)` with `manifest`, `database`, `content`, `check`; `Manifest`, `ContentFile`, `Each`, `MANIFEST`, `PART_BYTES`.
- `Step`: called before each change to the disk, so that tests can stop or fail there.
- `MIGRATIONS`; `folders`, `know_folder`, `drop_folder`, `found_at`, `set_told`, `set_saved`, `forgotten_elsewhere`, `remember_forgotten`, `unheard`, `remember_unheard`, `origin`, `set_origin`; `KnownFolder`, `Origin`.

## Allowed dependencies

`rikuri-content`, `rikuri-domain`, `rikuri-storage`, `blake3`, `serde`, `serde_json`, `thiserror`, `zeroize`. Test-only: `rikuri-testkit`, `tempfile`.

## Forbidden dependencies

`rikurid`, any network, async or model crate, any archive or compression crate.

## Failure and degraded behavior

- A write that fails leaves the record as it was, or whole and new, and no backup that looks finished.
- `Missing`, `Damaged`, `OtherKey`, `TooNew`, `RecordTooOld` and `RecordBegunAgain` say apart what is wrong, with the path. `NotRecognised` and `Twice` are for the owner to answer.
- A damaged record is moved aside, never deleted, and only when a home that knows everything it forgot writes a new one.

## Health / last-success signal

None of its own. `rikurid` reports the component `backup` from `folders` and `origin`.

## Architecture / ADR links

Architecture §39; ADR 0014; [ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md) §4, §8.

## Threat / control links

- Threat: an old copy of the record, or none, brings something forgotten back. Control: each backup holds what the record listed when it was made, and a record begun by a home with a gap says so. Tests: `a_record_is_trusted_only_if_no_backup_knows_more`, `a_record_with_a_gap_vouches_only_for_backups_with_the_same`.
- Threat: a copy is taken for the folder it was copied from, which then is never told. Control: the ID counts only at the place the home left it, and with the mark it noted there; a folder without a mark is not recognised. Tests: `a_copy_does_not_stand_in_for_its_original`, `a_copy_of_a_folder_that_could_not_be_written_is_still_a_copy`, `after_a_restore_the_other_folders_are_asked_about` (`rikurid`).
- Threat: a home that does not know everything dates a record later than it may. Control: the record names the times that home cannot know about. Test: `what_a_restored_home_cannot_know_is_said_at_every_later_restore` (`rikurid`).
- Threat: a backup is changed, or put together from two. Control: each part is bound to its place and its backup. Tests: `a_backup_gives_back_what_went_in`, `parts_of_two_backups_do_not_mix`, `a_changed_manifest_entry_is_found`.
- Threat: a full disk or a power cut leaves a backup that only looks good. Control: read back before it gets its name. Test: `a_write_that_fails_at_any_step_harms_nothing`.
- Threat: clearing up deletes something of the owner's. Control: only directories named `rikuri-….unfinished`. Test: `only_finished_backups_count_and_only_unfinished_ones_are_cleared`.
- Threat: a backup folder gives private words away. Control: everything is sealed. Test: `everything_comes_back` (`rikurid`).

## Required tests

- [x] format, damage, trust, a failure at every step, tables — `tests/backup_folder.rs`
- [x] through the real program, T01.10, E3's random orders — `apps/rikurid/tests/backup_service.rs`, `apps/rikurid/tests/backup_service/orders.rs`; SIGKILL at every step, T01.14 — `apps/rikurid/tests/crash_matrix.rs`
- [x] T01.12, a real migration through backup, upgrade and restore — once by hand with the programs before and after it ([Build Record](../../docs/build-records/2026-12-26-s01-02-evidence-links.md) §4)

## Documentation / help entry points

"Back up and restore" in the [README](../../README.md#back-up-and-restore); this file; rustdoc; the [Build Record](../../docs/build-records/2026-12-25-s01-10-backup-and-restore.md).

## Known limitations / explicit debt

- A record that is older than the last forget but newer than every backup looks current (ADR 0014 §4). `as_of` says when it was written, and `unheard` what its home could not know.
- `mark` does not tell an image of a whole disk apart, nor, on FAT and exFAT, a copy that keeps the times (ADR 0014 §4).
- Each backup is a full copy, and none is ever deleted by Rikuri.
- The snapshot, and each part, is held in memory while it is written or read. The plain copy that is encrypted is not wiped afterwards.
- The time in `as_of` is the computer's clock.
- The names and sizes of the files show how many backups there are, from which days, and about how much they hold.
