# rikuri-search — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.07. `rikurid` calls it.

## Purpose

Finds what the owner stored by its words: messages, notes, titles, stored texts, ideas, the names of artifacts, concepts and claims, each with its ID, the passage that matched and where it came from.

## Owns

- `SearchIndex`: one SQLite FTS5 index for each space, in memory only. It is built from the canonical rows at the first search and brought up to date before every answer.
- What a query is: words that must all be there, and phrases in quotes. Nothing typed is an operator.
- How text is cut into words: without capitals and accents, English words by their stem, and Chinese, Japanese and Korean by the character, so that a word inside a sentence is found.
- The order of results: FTS5's `bm25`, then the ID, so a rebuilt index answers the same.
- The `VectorIndex` contract ([ADR 0018](../../docs/architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) §1): declared, with no implementation and no caller (E7, S01.16).

## Must not own

- Anything canonical. It reads; it writes no row, file, event or log.
- Which text is current or forgotten (`rikuri-sources`, `rikuri-content`), what a concept or claim is (`rikuri-knowledge`), which ideas and artifacts there are (`rikurid`, which gives them as `objects`), who may see a space (`SpaceScope`).
- The command, its answer's form and health (`rikurid`).

## Trust level / boundary

Trusted kernel code. The query and every stored text are untrusted data: a query reaches FTS5 only as quoted strings in a bound parameter, and a found text keeps the origin it had, without authority to instruct.

## Canonical data touched

None is changed. The index holds the words of decrypted text and their places, in the daemon's memory, and is gone when it stops.

## Public contracts / interfaces

- `Query::parse(text)`, `MAX_QUERY_CHARS`.
- `SearchIndex::search(View { tx, scope, content, objects, state }, query, limit)` → `Found { hits, truncated, unreadable }`; a `Hit` is an `Item` (kind and ID), a `Passage` (text, and `start`/`end` in characters, as a span counts them) and its `Provenance`.
- `state` is a number that changes whenever canonical state does; the caller gives the ledger's newest sequence number.
- `SearchIndex::forget(unit)`, to call after a forget commits; `status()`.
- `VectorIndex`, `Generation`, `VectorRecord`, `VectorHit`, `Modality`, `Metric`, `VectorError`.

## Allowed dependencies

`rikuri-content`, `rikuri-domain`, `rikuri-knowledge`, `rikuri-sources`, `rikuri-storage` (for `Tx` and SQLite), `thiserror`. Test-only: `proptest`, `rikuri-testkit`, `tempfile`.

## Forbidden dependencies

`rikurid`, `rikuri-ledger`, any network, model or async crate, any vector backend before the owner chooses one.

## Failure and degraded behavior

- A text that cannot be read does not stop a search: it is left out, counted in `unreadable`, and tried again at the next search.
- If the index itself fails, the search fails with `Index`, and the index is dropped; the next search builds a new one.
- A failing store fails the search with its own error.

## Health / last-success signal

`status()`: how many items the index holds and how many texts could not be read. `rikurid` reports it as the component `search`.

## Architecture / ADR links

Architecture §22, §23; ADR 0018, with the clarification of 2026-12-24 on where the full-text index is; [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §2; [ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md).

## Threat / control links

- Threat: private words reach the disk in the clear through the index. Control: memory only, temporary tables too. Tests: `nothing_of_the_index_is_a_file`, `searching_changes_no_file` (`rikurid`).
- Threat: a forgotten text is still found, or stays in the index. Control: taken out and the index rewritten at the forget; every search compares with the canonical rows first; a result's text is read from the canonical store. Tests: `what_is_forgotten_is_out_at_once_and_stays_out`, `a_removed_text_leaves_no_word_behind`.
- Threat: another space's texts are found, counted, or guessed from the order of results. Control: an index of its own for each space. Test: `another_space_cannot_be_told_from_an_empty_one`.
- Threat: a query is run as FTS5 syntax. Control: quoted strings only. Tests: `a_query_is_only_quoted_strings`, `words_are_found_as_a_person_means_them`.
- Threat: a found text acts as an instruction. Control: provenance from the record, never the text. Test: `every_kind_is_found_with_its_passage_and_origin`.
- Threat: a merge makes a private name look public. Control: a concept's result carries the strictest class of all concepts merged into it (PRD SEC-023). Test: `a_merged_concept_keeps_the_strictest_label`.

## Required tests

- [x] contract, and T01.08's property for this index — `tests/search.rs`; query and index internals — `src/`
- [x] through `rikurid` — `apps/rikurid/tests/search_service.rs`; through the CLI — `apps/rikuri-cli/tests/t00_09_cli_matches_in_process.rs`
- [ ] T01.06, T01.07 — need the retrieval corpus (S01.09)
- [x] the `VectorIndex` suite — `tests/vector_contract/`, tried in `tests/vector_index.rs` on an exact index and on planted defects; a backend, once chosen, runs it in its own test (S01.16)

## Documentation / help entry points

This file; rustdoc; the [Build Record](../../docs/build-records/2026-12-24-s01-07-full-text-search.md).

## Known limitations / explicit debt

- The first search after the daemon starts decrypts every text. Measured in the Build Record; it grows with the number of texts, and other requests wait meanwhile.
- After any change to canonical state, the next search lists all rows of the space again (not their text).
- Memory that held the index is not wiped when the daemon stops, and the operating system may write memory to its swap space, as for any text Rikuri has open.
- All words must be there: a question typed as a sentence finds only a text with each of its words. Whether to loosen this, and whether newer texts should come first, is for the retrieval corpus to show (S01.09).
- A text is one item however long; only its best passage is shown.
- Only the latest version of a note is searched. A chat's messages stay found when a later version no longer has them.
- The languages written without spaces that are cut by the character are Chinese, Japanese and Korean; Thai and others are not. A kana accent, or a Korean syllable, stored as several characters does not match the one-character form, and full-width Latin letters do not match ordinary ones.
- A text found damaged while an answer is put together is left out of that answer without the next best taking its place; `unreadable` says so, and the next search is complete.
- Texts of every privacy class are found, `secret` ones too; the result says which it is, for a concept the strictest class among those whose names it carries. Whoever passes results on must look at that.
- Task titles, project names and a project's own files are not searched.
- Ranks from several spaces are compared as they are. A scope holds one space today.
