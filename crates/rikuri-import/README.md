# rikuri-import — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan items S01.03, the library, S01.04, the ChatGPT importer, and S01.05, the Markdown importer. `rikurid` runs importers through it (`import.run`).

## Purpose

Turns the files of an export into checked candidates for sources. It is the one door for imported chats and notes, and it opens inwards only: bytes in, values out ([ADR 0021](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md)).

## Owns

- The `Importer` trait: `tag`, `kind`, `inspect`, `parse`, and `updated_at`, by which `Checked::is_older` tells an older chat from a stored one.
- What a candidate is, and the rules it must keep: an external ID that is unique in the export, a title Rikuri can store, a body of the importer's kind, messages that come after the one they follow, and the size limits.
- The stable codes of a refused import.
- The importers themselves: `ChatGpt` (`chatgpt/1`) and `Markdown` (`markdown/1`).

## Must not own

- Storing anything, or deciding what is new: `rikuri-sources`.
- Opening files or archives, clocks, or who is importing: the caller.
- Encryption, marks and forgetting: `rikuri-content`.

## Trust level / boundary

Trusted code that reads untrusted bytes. Its output is not trusted either: `read` checks it, and `Checked` cannot be made any other way. Imported text is data and is never interpreted as an instruction.

## Canonical data touched

None.

## Public contracts / interfaces

- `Importer`; `read(importer, files)` → `Checked` or `ImportError`.
- `ChatGpt`: the JSON files of a ChatGPT export ([ADR 0021 §6](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md)).
- `Markdown`: the notes of a folder, each with a path that begins with the folder's name ([ADR 0021 §7](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md)).
  A page that Rikuri generated is refused ([ADR 0022 §4](../../docs/architecture/adr/0022-two-one-way-markdown-flows.md#4-what-went-out-does-not-come-in)).
- `SnapshotFile`, `Candidate`, `Body`, `CandidateMessage`, and `LeftOut`, the numbers of what a chat has and its messages here do not. Their `Debug` leaves out text, titles, IDs and paths.
- `ImportError { code, reason, item }`, `ImportErrorCode`: `not_recognized`, `unsupported_format`, `malformed`, `invalid_candidate`, `too_large`.
- `MAX_CANDIDATES`, `MAX_MESSAGES`, `MAX_TEXT_BYTES`, `MAX_EXTERNAL_ID_BYTES`.

## Allowed dependencies

`rikuri-domain`, `serde`, `serde_json`, `thiserror`. A test holds the list.

## Forbidden dependencies

Every crate that can reach the store, content, ledger, files or network.

## Failure and degraded behavior

All or nothing: one bad item refuses the whole export. The error names the item by number and has a fixed reason. An importer must not panic on any input.

## Health / last-success signal

N/A: a library with no state. The caller reports the outcome of an import.

## Architecture / ADR links

Architecture §20.1, §41.7, §42; ADR 0021.

## Threat / control links

- Threat: a parser writes canonical data. Control: no dependency can reach the store. Test: `an_importer_has_nothing_to_write_with`.
- Threat: an importer's mistake reaches the store. Control: `Checked`. Test: `every_broken_rule_is_refused_with_its_code_and_place`.
- Threat: imported text leaks through errors or logs. Control: fixed reasons, `Debug` without text. Test: `debug_output_never_shows_what_was_imported`.
- Threat: a page Rikuri wrote comes in as a note, so that a forget does not reach its words, and it looks like evidence from outside. Control: refused by its `generator` property. Tests: `a_generated_page_is_refused_and_a_note_about_one_is_not`; in `rikurid`, `a_generated_page_does_not_come_back_as_a_note`.

## Required tests

- [x] contract rules — `tests/contract.rs`
- [x] the suite every importer passes (T01.01), with ChatGPT's, Markdown's and two small stand-in importers — `keeps_the_contract` in `crates/rikuri-sources/tests/import_contract.rs`
- [x] T01.03 and the rules of the ChatGPT importer, with made-up exports — `tests/chatgpt.rs`
- [x] the rules of the Markdown importer, with a made-up vault — `tests/markdown.rs`
- [ ] T01.02, a real ChatGPT export

## Documentation / help entry points

This file; ADR 0021; rustdoc; the [Build Record](../../docs/build-records/2026-12-23-s01-03-importer-contract.md).

## Known limitations / explicit debt

- The whole export and its candidates are in memory at once, and are not wiped when dropped.
- ChatGPT's format is known from public descriptions only. No real export has been read yet.
- Links and properties (frontmatter) of a note are not parsed. The mark of a generated page is looked for as a line, `generator: rikuri-projection/`, so another spelling of it is missed, and a note that begins with a `---` rule and has such a line before the next one is refused. They are in the stored note.
- A file of an export that the owner did not name is not missed: `export_manifest.json` is not read.
