# rikuri-content — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.01.

## Purpose

Keeps sensitive content encrypted on disk, one key per deletion unit, and makes forgetting a unit real by erasing that key ([ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md)).

## Owns

- The `content` tables: `content_space_key`, `content_unit_key` (the wrapped unit keys, in rows that never move), `content_unit` (a forgotten unit's row is its tombstone) and `content_item`.
- The encrypted content directory: one owner-only ciphertext file per item, named `<content ID>.blob`.
- The key hierarchy (master key → space key → deletion-unit key), wrapping, nonces, and what each ciphertext is bound to.
- The lifecycle: `put`, `materialize`, `forget`, `purge`.
- The master key's file: made once, owner-only, read and checked at each start (ADR 0020 §7). The caller says where it is.
- The spare of that key (ADR 0020 §8): its text form, checking it, and putting the key back from it.

## Must not own

- Where the owner keeps a spare, or changing the master key.
- Who may read or forget. The caller decides; this crate checks only that the content belongs to the space the caller names.
- Ledger events, idempotency, the command boundary (`rikurid`).
- Removing indexes, projections, claims or other rows made from the content (their owners).
- Backups and restore (`rikuri-backup`, ADR 0014). It gives them a key derived from the master key (`BackupKey`) and its encrypted files.

## Trust level / boundary

Trusted kernel code inside `rikurid`. It does not trust what is on disk: a file, row or wrapped key that is not exactly what was stored is `Corrupt`. Decrypted content is data and carries no authority.

## Canonical data touched

Its four tables and its directory. Migration `content` v1, registered by `rikurid`: from now on it changes only by a new version.

## Public contracts / interfaces

- `ContentStore::open(dir, master key)`; `open_with` takes another `Cipher`, for tests.
- `put(tx, ids, now, NewContent, bytes)` → `ContentRef`. Makes the space's and unit's keys on first use. At most 64 MiB.
- `materialize(tx, space, content ID)` → `Plaintext` (bytes, author, privacy class).
- `forget(tx, now, space, unit)` → `Forgotten { at, items, newly }`. Repeatable. A unit that never held content gets a tombstone too; the caller checks that the ID is a real unit.
- `mark(tx, space, bytes)`: a keyed fingerprint that recognises the same bytes in the same space. It outlives a forget (ADR 0021 §3), so the caller decides what may be marked.
- `purge(store)` → `Purged { units, failed }`. Call it after a forget commits and once at start. A forgotten unit that never had a key was one of the caller's own rows, such as a claim, whose words were in the database itself: then the whole database file is written anew (`Store::rewrite`), not only its log.
- `pending_purge(tx)`, `orphans(tx)`; `missing(tx)` → how many items should be readable, and those whose file is gone; `check_keys(tx)`: the master key opens every space's key; `check_files(key file)`: that file still holds the key in use, and it and the content directory are the owner's alone. Call it before each `put`.
- `master_key(path, store)`: reads the key file, or makes it if the store protects nothing yet. A missing file for a store that has content is `MasterKeyMissing`; one that others can read, is a link or is not exactly a key is `MasterKeyFile`. Neither is ever replaced.
- `BackupKey` (`ContentStore::backup_key`, `BackupKey::from_spare`): seals and opens the parts of a backup. `ContentStore::{live, forgotten, sealed_file, put_back}`: what a backup takes out and a restore puts back, each file checked against its recorded hash. `place_spare` puts the key into a restored home that has none.
- `save_spare`, `check_spare`, `restore_spare` → `Restored`, `spare_was_saved`: for a stopped daemon; the caller's open store is the proof. A spare counts only if it opens every space's key. Saving creates a new file; restoring moves aside what is in the key file's place. `SpareKey` says what is wrong with a spare, never what is in it.
- `unit`, `items`, `item`, `has_space_key`, `audit` → `UnitRow`, `ItemRow`, `AuditRow`: the rows without keys or hashes, for the daemon's own checks.
- `MIGRATIONS`, `ContentError`, `Cipher`, `XChaCha`, `SecretKey`.

`put`, `materialize` and `forget` take the caller's `Tx`, so they commit with the caller's state and event.

## Allowed dependencies

`rikuri-domain`, `rikuri-storage`, `blake3`, `chacha20poly1305`, `getrandom`, `zeroize` (approved by the owner 2026-12-23, [review](../../docs/build-records/evidence/2026-12-23-s01-01/dependency-review.md)), `serde` (naming the fields that differ), `thiserror`. Only `src/cipher.rs` uses the cipher and random source.

## Forbidden dependencies

`rikurid`, `rikuri-ledger`, `rikuri-knowledge`, any network, async runtime or provider crate.

## Failure and degraded behavior

- Every failure is a typed `ContentError` with no content or key in it.
- A crash or rollback after a file is written leaves an orphan file: encrypted, unreferenced, listed by `orphans`, never deleted.
- A crash between `forget` and the end of `purge` leaves the unit in `pending_purge`. Its content is already unreadable; the next purge finishes.
- A file that cannot be deleted keeps its unit pending and does not stop the others.
- Another process reading the database during a purge gives `LogBusy`; nothing is marked purged.
- The wrong master key is `WrongMasterKey`, not `Corrupt`.

## Health / last-success signal

Operations run in the store's transactions, so failures of the disk, keys, randomness or stored data count in `Store::health()`, and refusals do not. `pending_purge` not emptying means something forgotten is still on disk. A log that could not be emptied (`LogBusy`) counts as a failed write. File deletion happens outside a transaction, so its failures are reported only by `Purged::failed` and `pending_purge`. `rikurid` shows both in its `content` health component.

## Architecture / ADR links

- Architecture §8, §21, §21.3. [ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md), [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §2, [ADR 0004](../../docs/architecture/adr/0004-foundation-threat-model-assumptions.md) rule 8.

## Threat / control links

- Threat: content read from a copied disk or database. Control: encryption, no plaintext hash. Test: `nothing_on_disk_holds_the_text_or_a_hash_of_it`.
- Threat: a file or row is changed, swapped or relabelled. Control: authenticated labels, ciphertext hash. Tests: `a_damaged_swapped_or_missing_file_is_refused`, `a_swapped_file_is_refused_even_with_its_row_edited_to_match`, `editing_any_label_makes_content_unreadable_not_relabelled`, `an_edited_space_is_damage_whoever_asks`, `a_unit_key_moved_to_another_unit_or_space_does_not_unwrap`.
- Threat: a mark confirms a guess. Control: keyed under the space's key. Test: `a_mark_depends_on_the_bytes_the_space_and_the_key`.
- Threat: a forgotten key survives in the database's free space or log. Control: keys in rows that never move and are zeroed in place, `secure_delete`, `Store::clear_log`. Tests: `after_a_purge_neither_the_database_nor_its_log_holds_the_key`, `mixed_puts_and_forgets_never_leave_a_second_copy_of_a_key`, `a_large_key_table_never_holds_a_second_copy_either`, `a_unit_whose_key_is_still_there_cannot_be_marked_purged`; for the caller's rows, `the_purge_of_a_unit_without_content_leaves_no_word_in_the_database`.
- Threat: forgotten content comes back. Control: one-way schema triggers. Tests: `raw_sql_cannot_revive_replace_or_delete_a_unit_key_or_item`, `a_forgotten_unit_cannot_be_read_or_added_to_and_others_are_untouched`.
- Threat: a crash half-forgets. Control: one transaction, then a repeatable purge. Tests: `a_rolled_back_forget_forgets_nothing`, `a_purge_interrupted_after_the_forget_finishes_after_a_restart`.
- Threat: a new master key is made over content the old one protects, or the key is readable by others. Control: made only for a store that protects nothing, never replaced, owner-only. Tests: `tests/master_key.rs`.
- Threat: content of another space is read or revealed. Control: the space is part of every lookup. Test: `another_space_cannot_read_add_to_or_forget_a_unit`.

## Required tests

- [x] unit and contract — `tests/content_contract.rs`
- [x] published cipher vector — `the_cipher_matches_the_published_vector_and_refuses_every_changed_byte`
- [x] property — `what_is_stored_reads_back`
- [x] the master key file — `tests/master_key.rs`
- [x] the spare key — `apps/rikurid/tests/spare_key.rs`, through the real program
- [x] through `rikurid`, with crash points and kill -9 — `apps/rikurid/tests/content_service.rs`, `apps/rikurid/tests/crash_matrix.rs`
- [x] T01.10 — `apps/rikurid/tests/backup_service.rs`
- [x] T01.09, every kind of thing and every place — `apps/rikurid/tests/forget_everywhere.rs`

## Documentation / help entry points

This file; ADR 0020; rustdoc.

## Known limitations / explicit debt

- **Losing both the master key file and its spare loses the content.** `spare_was_saved` knows that a spare was made, not that it still exists.
- No master-key change (rotation). The schema refuses it; it needs a migration, and backups made with the old key keep needing the old spare.
- Memory wiping is best effort: keys and plaintext are wiped when dropped, but copies the compiler or the operating system made (registers, swap) are not.
- A deleted item row cannot be told from one that never existed; its file shows up in `orphans`. An edited space on a unit already forgotten reads as not found, because no key is left to prove it.
- Erasing keys in place depends on how the bundled SQLite stores rows. The raw-file tests must pass after every SQLite update.
- Out of reach of `purge`: filesystem snapshots, disk blocks freed by deleting a file or emptying the log, blocks an SSD has retired, copies outside Rikuri (ADR 0020 §5).
- Owner-only permissions are enforced on Unix only, as in `rikuri-storage`.
