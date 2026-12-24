# rikuri-import — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.03, the library. `rikurid` runs importers through it (`import.run`). No real importer exists yet.

## Purpose

Turns the files of an export into checked candidates for sources. It is the one door for imported chats and notes, and it opens inwards only: bytes in, values out ([ADR 0021](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md)).

## Owns

- The `Importer` trait: `tag`, `kind`, `inspect`, `parse`.
- What a candidate is, and the rules it must keep: an external ID that is unique in the export, a title Rikuri can store, a body of the importer's kind, messages that come after the one they follow, and the size limits.
- The stable codes of a refused import.
- The importers themselves, when they exist (S01.04, S01.05).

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
- `SnapshotFile`, `Candidate`, `Body`, `CandidateMessage`. Their `Debug` leaves out text, titles, IDs and paths.
- `ImportError { code, reason, item }`, `ImportErrorCode`: `not_recognized`, `unsupported_format`, `malformed`, `invalid_candidate`, `too_large`.
- `MAX_CANDIDATES`, `MAX_MESSAGES`, `MAX_TEXT_BYTES`, `MAX_EXTERNAL_ID_BYTES`.

## Allowed dependencies

`rikuri-domain`, `serde`, `thiserror`, and later the parsers the Stage Plan names. A test holds the list.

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

## Required tests

- [x] contract rules — `tests/contract.rs`
- [x] the suite every importer passes (T01.01), with two small stand-in importers — `keeps_the_contract` in `crates/rikuri-sources/tests/import_contract.rs`
- [ ] T01.01–T01.04 with the real importers — S01.04, S01.05

## Documentation / help entry points

This file; ADR 0021; rustdoc; the [Build Record](../../docs/build-records/2026-12-23-s01-03-importer-contract.md).

## Known limitations / explicit debt

- The whole export and its candidates are in memory at once, and are not wiped when dropped.
- An importer has no way yet to report what it left out, such as images. S01.04 needs one.
