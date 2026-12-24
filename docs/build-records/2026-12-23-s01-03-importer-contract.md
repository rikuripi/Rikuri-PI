# Build Record — S01.03 importer contract, first slice (library)

| Field | Value |
| --- | --- |
| Change | New crate `rikuri-import`: what an importer is and what it may return. `rikuri-sources` stores a checked import in one transaction and recognises what it already has |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Build Rikuri's chat importer groundwork" |
| Branch | `claude/project-thread-7qf5ty` (PR 114, first version); `claude/import-fixes-179808113525753` (the review's fixes) |
| Base | `6abe600` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.03. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) (proposed here), [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md) §2 (changed here), [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §7; Architecture §20.1, §41.7; F2 |
| Risk tier | **High-risk**: canonical state, private data, a migration, a trace that outlives a forget |
| Status | Slice built and reviewed (round 2 passed). PR 114 merged the first version (`63897d4`, squashed as `1d5524c`) on 2026-12-24, before the fixes for the two review findings were in it. A follow-up PR carries the fixes and waits for the owner's merge. S01.03 stays open |

## 1. Plan — Task Contract

1. **Outcome:** Rikuri has one safe way in for exported chats and notes: importing the same export again adds nothing, a damaged one leaves nothing, and a forgotten chat stays forgotten.
2. **Scope:** Stage Plan S01.03, **first slice, library only**. High-risk.
   - `rikuri-import` (new): the `Importer` trait, candidates, their checks, stable error codes.
   - `rikuri-sources`: component `imports` v1 (`source_identity`), `Writer::import`, `Reader::read_external_id`.
   - `rikuri-content`: `ContentStore::mark`, a keyed fingerprint.
   - `rikuri-domain`: `SourceKind`, `MessageRole` and the title and tag rules move here from `rikuri-sources`, which still exports them.
   - ADR 0021; a dated change to ADR 0020 §2.
   - Not included: `rikurid` commands, events, crash points, audit and CLI, and how a large export gets past the 64 KiB request (next slice); the ChatGPT and Markdown importers (S01.04, S01.05).
3. **Done when:**
   - One suite, run for two different small importers, shows: refusals with stable codes; no panic on a file cut at any byte; the same candidates every time; stored as given, with the importer's tag and no authority; a second import writes no row; a changed item becomes a version and the first stays.
   - Any candidate that breaks a rule is refused before anything is stored.
   - An import that fails at any point leaves no row.
   - A forgotten source is skipped and reported, and comes back only when asked for by name, as a new source.
   - Another space neither sees nor affects an import.
   - No external ID, nor a plain hash of one, is on disk. The ID is gone after a forget.
   - The schema allows one live source for each external ID and refuses changes, also on a connection without helpful settings.
   - Property: after any history of exports, importing the last one again adds nothing (T01.05 for the stand-in importer).
   - Targeted tests, the full gate, no surviving mutant in a check, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.03 under AGENTS.md §6, "Continuing work", after the owner merged S01.02 (PR 111, PR 112). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

### The owner's decision

Asked on 2026-12-23 with a decision card: when an export holds a chat that was forgotten, does it stay forgotten or come back? **The owner chose "Keep it forgotten"** (2026-12-23). The card said that a scrambled mark stays, which can be checked only with the owner's key and the chat's ID, and that a chat can be brought back on purpose.

## 2. Build

- An importer gets bytes and returns values. Its crate depends on `rikuri-domain`, `serde` and `thiserror` only, and a test holds that list. This is how "a parser cannot write the canonical database" is kept.
- `Checked` has private fields and one maker, `read`. `Writer::import` takes nothing else.
- What is the same is decided by comparing bytes with the decrypted last version. No hash of a text is stored.
- Messages are matched by what they follow, who wrote them, when, and what they say, so they need no stored ID.
- `imports` is its own component, so the frozen `sources` v1 is untouched. **Nothing registers it: no home changes with this slice.**

**Rollback:** revert the merge.

**Protected path:** ADR 0020 §2 gets a dated change. Risk: it lets a keyed mark of a source's external ID outlive a forget, which §2 had ruled out. What the mark can reveal is in ADR 0021 §3.

## 3. Debug

One test failed on its first run by expecting the wrong one of two schema rules that both refuse the same insert; the case now has a source that breaks only the one it names. No defect in the code was found by it.

The mutation runs found two weak tests and one repeated rule:

- `a_failed_import_leaves_no_row` tries until the import succeeds, so code that can never succeed made it run forever. It now stops at 100 tries and shows the error.
- The largest text size was compared only with itself. It is now tied to the content store's limit when compiled, and written out in a test.
- Two rules about `external_content_id` repeated what the rule on its source already holds. They were removed. A test for the hidden row number was added.

### Review round 1: two Important findings (repair cycle 1 of 2)

1. **Asking for one forgotten chat brought back every forgotten chat in the export.** One switch covered the whole import. *Red run:* the reviewer's probe through the public API: chats a and b forgotten, "import again" gave `a -> Created, b -> Created`. The fix changes the request itself, so no test could fail before it; `bringing_one_back_leaves_the_others_forgotten` holds it now. The request names the sources to bring back, a name that does not fit refuses the import, and a source never returns less restricted than it was.
2. **A reply could be stored twice, and a message with the wrong time,** when an export listed the newer of two equal questions first. *Red first:* `ee28e64`, two tests. The time is now part of what makes a message the same one, so the order does not matter.

- **Class:** a choice made per import or per item in turn, where the right answer needs the one item or all of them. The rest of `Writer::import` was read again for it; the lookup of sources is by exact mark and is not affected.
- **Test changes after the red commit:** the case "a changed time alone is the same message" is reversed, because that rule was the defect. The "import again" case names its source; that a second such request is refused is new.
- **Nits:** ADR 0021 says what the mark shows without the key, that forgetting is for one space, and how far "cannot write" reaches. Leftover scratch files are removed.

Nothing calls this code yet, so no data was affected.

## 4. Verify

Run in this cloud container, which has no live node. Tests are in `crates/rikuri-sources/tests/import_contract.rs` unless named.

| Done when | Result | Evidence |
| --- | --- | --- |
| The shared suite, two importers | Pass | `every_importer_keeps_the_contract` |
| Broken rules refused | Pass | `every_broken_rule_is_refused_with_its_code_and_place`, `the_limits_themselves_are_allowed` (`crates/rikuri-import/tests/contract.rs`) |
| A failed import leaves no row | Pass | `a_failed_import_leaves_no_row`: stopped after every possible number of IDs, and by a refusal in a later item |
| Versions and messages | Pass | `a_later_export_adds_only_what_is_new`, `a_rename_is_a_version_and_a_message_that_left_the_export_stays`, `messages_are_told_apart_by_time_and_role_and_counted`, `a_question_sent_again_is_one_new_message_in_any_order`, `the_order_of_an_export_does_not_matter` (property) |
| Forgotten | Pass | `what_was_forgotten_stays_forgotten_until_asked_for`, `bringing_one_back_leaves_the_others_forgotten` |
| Another space | Pass | `another_space_neither_sees_nor_blocks` |
| No ID on disk | Pass | `no_external_id_is_readable_on_disk_or_after_a_forget`, `a_mark_depends_on_the_bytes_the_space_and_the_key` (`rikuri-content`) |
| Schema | Pass | `the_schema_keeps_the_identities_on_any_connection`, `a_mark_moved_to_another_source_is_damage` |
| Repeats add nothing, after a restart too | Pass | `a_repeated_import_never_adds_anything` (property), `an_import_is_recognised_after_a_restart` |
| An importer cannot write | Pass | `an_importer_has_nothing_to_write_with` |

- **Rust mutants** on the changed lines (`cargo mutants --in-diff`): 99 on the first version, none missed (20 did not compile). After the fix the 35 in `rikuri-sources` were run again: 27 caught, 8 did not compile, none missed. Run in parts, each with the tests of the crates it touches.
- **Schema mutants:** each trigger, CHECK, foreign key, `WITHOUT ROWID` and trigger clause of `source_identity` removed alone. One survives: the space in the "one live source" rule. A mark already differs between spaces, so the clause changes nothing a caller can reach; it lets the rule use the index.
- **Full gate:** `scripts/quality/full-gate.sh` `RESULT: PASS (15 steps)`, 490 tests, at `63897d4` (first version). After the fix, at `9c91ff1`: `RESULT: PASS (15 steps)`, 493 tests. Only this record changed afterwards.
- **Independent verifier, round 1** at `63897d4`: **FAIL**, the two findings in §3. Everything else in "Done when" held; its own gate passed 15 of 15 and its 99 mutants left none missed.
- **Independent verifier, round 2:** at `9c91ff1`: **PASS**, both findings resolved, no new Important finding. Its own probe tried every pair of privacy classes, wrong names and both message orders; it saw the red commit fail as recorded; 35 mutants, none missed. One nit is left: a test in `rikuri-import` is still named "nothing to write with", which ADR 0021 now words more exactly.
- **Not yet proven:** use through `rikurid`, kill -9 and crash points; a real export and its speed; T01.01–T01.05 with the real importers; the macOS run.

## 5. Close Out

- **Outcome:** a library through which an importer can hand over chats and notes, all or nothing, without duplicates. Nothing calls it yet.
- **Limits used:** one repair cycle of two, two review rounds of two.
- **Safety:** no home changes and no real chat was used. No live node was involved.
- **Artifacts:** mutation output and scratch files were outside the repository and removed.
- **Next:** the `rikurid` slice of S01.03, after the owner merges the fixes.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| `rikurid` command, event, crash points, audit, CLI, large exports | Deferred; S01.03 stays unticked | Next slice | After the owner merges the fixes |
| An older export imported after a newer one becomes the latest version | Deferred | Needs the chat's own update time; nothing is lost meanwhile | S01.04 |
| Reporting what an importer left out (images, files) | Deferred | No importer leaves anything out yet | S01.04 |
| How two vaults with the same paths are told apart | Deferred | The Markdown importer chooses its external ID | S01.05 |
| A better version of an importer does not reread an unchanged original | Deferred | No second version exists | When one does |
| Speed and leftover files of a large import | Deferred | Needs a real export (ADR 0020, Consequences) | S01.04 |
