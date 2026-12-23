# Build Record — S01.01 encrypted content, first slice (library)

| Field | Value |
| --- | --- |
| Change | New crate `rikuri-content`: content encrypted on disk, one key per deletion unit, a key registry, and forgetting. `rikuri-storage` wipes deleted data. ADR 0020 |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Encrypt Rikuri's stored content" |
| Branch | `claude/project-thread-9umj4v` |
| Base | `475cc2d` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.01. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md) (proposed here); Architecture §21.3; Stage Plan S01.01, S01.12, T01.09, T01.10 |
| Risk tier | **High-risk**: private data, deletion, a migration, a new third-party dependency |
| Status | IN PROGRESS |

## 1. Plan — Task Contract

1. **Outcome:** Rikuri has a safe place to keep imported history: unreadable without the master key, and gone when forgotten.
2. **Scope:** Stage Plan S01.01, **first slice, library only**. High-risk.
   - `rikuri-content`: migration `content` v1, `put`, `materialize`, `forget`, `purge`, `orphans`, the cipher adapter, Module Contract.
   - `rikuri-storage`: `secure_delete` on, `Store::clear_log`, the `LogBusy` error.
   - ADR 0020, the dependency review, and numbering notes in the Stage Plan and the ADR Starter Pack, because "ADR 0005" now names another decision.
   - Not included: `rikurid` commands, ledger events, crash points, CLI and where the master key is kept (next slice); master-key change and recovery, backup and restore (S01.10, S01.11); source and tombstone object families (S01.02); removing derived rows and indexes on forget.
3. **Done when:**
   - Stored content reads back; neither its text nor a hash of it is on disk.
   - Any changed, swapped, relabelled or missing file, row or key is refused, and counts against health.
   - A forgotten unit cannot be read or added to, by this crate or by raw SQL; after `purge` its key is in neither the database file nor its log and its files are gone; other units are untouched.
   - A rollback or restart between any two steps leaves content readable or forgotten, never brought back.
   - The cipher reproduces the published test vector.
   - Targeted tests, the full gate, no surviving mutant in a check, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.01 under AGENTS.md §6, "Continuing work"; Owner, 2026-12-22: start Stage 01 in parallel. New dependency: Owner, 2026-12-23, decision card, **"RustCrypto (recommended)"** ("Adds chacha20poly1305 0.11, its 11 helper packages and zeroize, and uses getrandom (already in the build) directly"). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

This contract was agreed with the plan item but written down after the first draft of the code, not before it as AGENTS.md §3 asks.

### Design decisions (for the owner to confirm by merging)

The decisions with consequences are in [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md). In short:

- Each deletion unit has its own key. Forgetting erases the key, so even a copy of the file is useless.
- "Forgotten" is immediate; "erased from this store" is only true after the cleanup step.
- No fingerprint of the original text is kept.
- Leftover files are listed, never deleted automatically.
- One item is at most 64 MiB.

## 2. Build

- `chacha20poly1305`, `getrandom` and `zeroize` join the workspace. The lock file gains 13 packages and changes no existing version.
- The cipher sits behind the `Cipher` trait in `src/cipher.rs`; tests use it to make encryption and randomness fail.
- `secure_delete` applies to every Rikuri database from now on. It makes deletes write slightly more; not measured. Existing databases need no change, and deleted data from before is not wiped retroactively.

**Rollback:** revert the merge. Nothing registers the migration, so no database gains these tables.

## 3. Debug

N/A: no defect of merged code. Writing the tests found gaps in the tests, listed below.

Tests were written with the code, not committed red first. That they notice a break is shown by the mutants instead.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| Reads back; no text or hash on disk | Pass | `what_is_stored_reads_back` (property), `nothing_on_disk_holds_the_text_or_a_hash_of_it`, `content_survives_a_restart_and_needs_the_same_master_key` |
| Changed, swapped, relabelled or missing is refused | Pass | `a_damaged_swapped_or_missing_file_is_refused`, `a_swapped_file_is_refused_even_with_its_row_edited_to_match`, `editing_any_label_makes_content_unreadable_not_relabelled`, and the key tests beside them |
| Forgotten stays forgotten, and is erased by the purge | Pass | `after_a_purge_neither_the_database_nor_its_log_holds_the_key` (120 units, every third forgotten), `raw_sql_cannot_revive_replace_or_delete_a_unit_key_or_item`, `replace_is_refused_on_any_connection` |
| Rollback and restart | Pass in process | `a_rolled_back_put_leaves_only_an_unreadable_orphan_that_is_listed_not_deleted`, `a_rolled_back_forget_forgets_nothing`, `a_purge_interrupted_after_the_forget_finishes_after_a_restart` |
| Published vector | Pass | `the_cipher_matches_the_published_vector_and_refuses_every_changed_byte` |

- **Rust mutants** on the changed lines (`cargo mutants --in-diff`): 111, 75 caught, 26 unviable, 10 missed. Eight are now closed, including one that mattered: a random source that returned zeros went unnoticed. Two stay, because safe Rust cannot observe them: wiping a key from memory on drop, and syncing the directory (seen only in a power cut).
- **Schema and wipe mutants:** 39, each trigger, CHECK and trigger clause removed alone, plus `secure_delete` off and the log not cleared. 4 missed on the first run, all closed.
- **Full gate:** `scripts/quality/full-gate.sh` on this change, in this container: `RESULT: PASS (15 steps)`, exit 0. Afterwards one stray empty scratch file was removed and this record updated; no code changed. CI runs it again on the pull request.
- **Independent verifier:** (pending)
- **Not yet proven:** kill -9 and crash points (no daemon command yet); power loss; the macOS run; timing side channels; speed on the reference machine; T01.09 and T01.10 in full.

## 5. Close Out

(pending)

## Skipped / Deferred / Resequenced — visible, never silent

| Item | Disposition | Reason | Owner | Reactivation |
| --- | --- | --- | --- | --- |
| `rikurid` commands, events, crash points, health, and the master key's home | Deferred | Next slice of S01.01; the key's home is an owner question | Henry Chen | After this merges |
| Master-key change and recovery copy | Deferred | Belongs with backup | Henry Chen | S01.10, before real data is imported |
| Items over 64 MiB | Deferred | Needs a chunked format; no Stage 01 source needs it so far | Henry Chen | A real import that hits the limit |
