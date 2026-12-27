# rikuri-sources — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.02, first slice: the library. `rikurid` calls it.

## Purpose

Keeps what Rikuri was given: the original of a conversation or note as captured, its messages in order, and spans that point at an exact passage. Everything else (search, claims, citations) refers back to these records.

## Owns

- The `imports` table, `source_identity`: which source an external ID belongs to, as a keyed mark and an encrypted ID ([ADR 0021](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md)). What an import does with a new, known, changed or forgotten one.
- The `sources` tables: `source`, `source_version`, `conversation`, `message`, `source_span`.
- What a source is: one conversation or one note, with one deletion unit and one privacy class for everything captured from it ([ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §7, clarification).
- Version history: each capture is kept byte for byte and numbered; a title belongs to its version, so a rename is a version and not a new source.
- Conversation order and branches: messages are numbered in the order added, and a parent makes an edited question or a second answer a branch.
- The text locator, and checking that a span is a real passage.
- Provenance of what it reads: a user's message is `user_authored`, an assistant's `model_output`, a tool's `tool_output`, everything else `imported`. None carries instruction authority.

- What a relation of `rikuri-knowledge` may name as evidence: a source or span that exists, in the relation's space, no more private than the relation (trigger `rel_evidence` on its table `rel`, schema version 2). The same for a source or span that a grant names (trigger `grant_object_evidence` on `grant_object`, schema version 3).

## Must not own

- Encryption, keys and forgetting (`rikuri-content`). It never stores text or a hash of text itself.
- Who the caller is (`rikurid`), or spaces and scopes (`rikuri-knowledge`).
- Reading a file format (`rikuri-import`).
- Ledger events, idempotency, commands (`rikurid`).
- Search, projection, backup.

## Trust level / boundary

Trusted kernel code. Imported text is untrusted data: it is stored and returned, never interpreted. A stored row that does not decode, or whose content carries other labels than its source, is `Corrupt`.

## Canonical data touched

Its five tables. Rows are written once; the schema refuses any change or deletion. Text goes through `rikuri-content`. The migration refers to the tables of `knowledge` and `content`, so all three are registered together. The `imports` component is separate. `rikurid` registers both, so versions 1 and 2 of `sources` and version 1 of `imports` are frozen: a change needs a new version.

## Public contracts / interfaces

- `Writer { tx, scope, content, ids, now }`: `capture_source`, `capture_version`, `create_conversation`, `add_message`, `create_span`.
- `Writer::import(ImportRequest, Checked)` → one `Imported` (source ID and `ImportOutcome`) for each candidate. The one transaction is the caller's: roll back on an error.
- `Reader { tx, scope, content }`: `read_original`, `read_title`, `read_message`, `read_span`, `read_external_id` → `Opened` (bytes and `Provenance`, wiped from memory when dropped).
- Rows, without text: `get_source`, `list_sources`, `get_version`, `versions`, `get_conversation`, `conversation_of`, `list_conversations`, `get_message`, `list_messages`, `message_count`, `get_span`, `spans_of`; `audit` gives every row of every space, for the daemon's check of state against history. `current_texts` names every text of a space that is current and not forgotten, for search, without reading it; what belongs to an object, such as a kept edit of a page (S01.08), is not one. `source_of_unit`: whose text a deletion unit holds.
- `MIGRATIONS`, `IMPORT_MIGRATIONS`, `Reader::{find_import, is_older}`, `identity` and `audit_identities` (which source has which external ID), `SourceIdentity`, `SourceError`, the row and input types, `SourceKind`, `MessageRole`, `MAX_TITLE_CHARS`, `MAX_IMPORTER_CHARS`.

All run inside the caller's transaction. As with `rikuri-content`, the caller checks the master key file before a write and purges after a forget.

## Allowed dependencies

`rikuri-content`, `rikuri-domain`, `rikuri-import` (for checked candidates), `rikuri-knowledge` (for `SpaceScope`), `rikuri-storage`, `serde`, `thiserror`, `zeroize`.

## Forbidden dependencies

`rikurid`, `rikuri-ledger`, any network, async runtime, parser or provider crate.

## Failure and degraded behavior

- `NotFound` for a missing row and for a row outside the scope, with the same words. `Invalid` for a request that breaks a rule. `Content(Forgotten)` for reading or adding to a forgotten source.
- A refused or failed write leaves no row when the caller's transaction rolls back. Encrypted files already written stay as orphans (`rikuri-content`).

## Health / last-success signal

Operations run in the store's transactions, so failures of the store, the content or a stored row count in `Store::health()`, and refusals do not.

## Architecture / ADR links

Architecture §19.1, §20.1, §20.3.1, §21–22; ADR 0017 §2 and §7; [ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md).

## Threat / control links

- Threat: imported text acts as an instruction. Control: provenance from the role, never from the text. Test: `every_role_keeps_its_name_and_none_has_authority`.
- Threat: private text or a title in the clear. Control: only content IDs in rows. Tests: `no_imported_text_is_in_the_database_or_its_log`, `debug_output_never_shows_text`.
- Threat: part of a conversation survives a forget. Control: one deletion unit per source, held by the schema. Tests: `forgetting_a_source_takes_all_its_text_and_nothing_else`, `the_schema_refuses_links_that_do_not_belong_together`.
- Threat: another space's records are seen or counted. Control: scope on every call, before the limit. Tests: `another_space_looks_exactly_like_nothing`, `lists_apply_the_scope_before_the_limit_and_page_by_id`.
- Threat: a claim rests on something that does not exist, or shows that a more private source does. Control: `rel_evidence`. Test: `evidence_must_exist_in_the_same_space_and_be_no_more_private`; for a grant, `grant_object_evidence` and `a_grant_names_sources_of_its_own_space_and_is_no_less_private`.
- Threat: history is rewritten. Control: write-once rows. Tests: `no_row_can_be_changed_deleted_or_replaced`, `replace_is_refused_on_any_connection`.
- Threat: an import duplicates, or brings back what was forgotten. Control: one live source for each mark, held by the schema; forgotten marks are skipped. Tests: `a_repeated_import_never_adds_anything`, `what_was_forgotten_stays_forgotten_until_asked_for`, `bringing_one_back_leaves_the_others_forgotten`, `the_order_of_an_export_does_not_matter`, `the_schema_keeps_the_identities_on_any_connection`.
- Threat: part of a failed import stays. Control: one transaction. Test: `a_failed_import_leaves_no_row`.
- Threat: an external ID, or a hash of one, is readable. Control: encrypted ID, keyed mark. Test: `no_external_id_is_readable_on_disk_or_after_a_forget`.
- Threat: text is shown under a wrong label after an edit of the database. Control: labels compared with the encrypted content's. Test: `an_edited_row_is_reported_as_damage`.

## Required tests

- [x] contract and property — `tests/sources_contract.rs`
- [x] through `rikurid`, with events, crash points and kill -9 — `apps/rikurid/tests/{source_service,import_service,crash_matrix}.rs`
- [x] imports — `tests/import_contract.rs`
- [ ] T01.06, T01.13 — need the retrieval corpus and the projection

## Documentation / help entry points

This file; rustdoc; the Build Records on [sources](../../docs/build-records/2026-12-23-s01-02-sources-and-messages.md), [evidence](../../docs/build-records/2026-12-26-s01-02-evidence-links.md) and [grants](../../docs/build-records/2026-12-27-s01-15-inert-grants.md).

## Known limitations / explicit debt

- A keyed mark of the external ID stays after a forget (ADR 0021 §3).
- An import holds the write transaction until all its files are written; a failed one leaves its encrypted files as orphans. Measure both with a real export (T01.02).
- A chat from an older export is left alone as a whole (ADR 0021 §6), so a message only that export has is not added.
- While a changed chat is imported, all its stored messages are decrypted in memory, and those copies are not wiped.
- A single message cannot be forgotten alone.
- IDs, roles, times, sizes and the number of messages are not encrypted, and stay after a forget.
- Some edits of the database file by another program are not noticed here: two messages of one source swapped, a changed role (which changes the reported origin, never the authority), a span moved. The daemon's check against the ledger covers them.
- That only a chat holds a conversation, and that a forgotten source gets no new conversation, is checked by the operations and not by the schema.
- Each message is one encrypted file, so a long conversation writes many small files. Measure it with T01.02.
- Making or reading a span decrypts the whole text it points into.
