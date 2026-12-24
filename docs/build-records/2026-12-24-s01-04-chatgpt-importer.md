# Build Record — S01.04 ChatGPT importer

| Field | Value |
| --- | --- |
| Change | `rikuri import chatgpt FILE...` reads a ChatGPT export: every chat, every branch, all or nothing |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Import ChatGPT exports into Rikuri" |
| Branch | `claude/project-thread-htn6q8` |
| Base | `f570c8f` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.04. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) (section 6 added here); Architecture §20.1, §41.7; F2; [the import command](2026-12-24-s01-03-import-command.md) |
| Risk tier | **High-risk**: private data, untrusted input, and which version of a stored chat is the last one |
| Status | `DONE`, waiting for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner can import their own ChatGPT history with one command, is told what it leaves out, and an old export never undoes a newer one.
2. **Scope:** Stage Plan S01.04. High-risk.
   - `rikuri-import`: the importer `chatgpt/1`; what a chat leaves out, in numbers; whether a chat is older than a stored one.
   - `rikuri-sources` and `rikurid`: a chat from an older export is left alone and counted (`older`); the answer says what was left out (`left_out`); `rikurid` has the importer.
   - `rikuri import` takes several files, because newer exports have several.
   - `rikuri-testkit`: made-up exports: minimum, representative, later, changed schema.
   - Not included: reading zip files (needs a new third-party package, so the owner's decision), storing pictures and other files, folders (S01.05), a faster first import, a real export (T01.02, on the owner's machine).
3. **Done when:**
   - The importer passes the suite that every importer passes, with the made-up exports (its half of T01.01, T01.04, T01.05).
   - Changed schemas are refused with a stable code and nothing stored (T01.03); one strange message does not stop the rest and is counted.
   - All branches arrive, in an order that does not depend on the file's; times are read the same way every time.
   - An older export after a newer one adds only the chats that are new, and the same exports in any order and number add nothing more. A retry of it gives the first answer; another export under its key is still a conflict. *Changed after the review, round 1: except one whose older chats differ only in what they say (ADR 0021 §6), since nothing of them is stored to compare with. The owner accepts this by merging.*
   - The planted-defect tests refuse a wrong `older` count before the commit.
   - `rikuri import chatgpt` works through the real binaries, with one file and with several.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.04 under AGENTS.md §6, "Continuing work", after the owner merged S01.03 (PR 118). Tools: Rust toolchain in this cloud container (no live node), web pages about the export format, GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured. No real chat enters the repository or this container.

## 2. Design

[ADR 0021 §6](../architecture/adr/0021-import-identity-and-repeated-imports.md) has the decisions and what was not chosen. The format was taken from public descriptions read on 2026-12-24, which disagree in places: [a schema write-up](https://github.com/xuy/docs-for-agents/blob/main/ChatGPT_export_schema.md), [an importer's issue on exports of several parts](https://github.com/Superkikim/nexus-ai-chat-importer/issues/90), [a parser's README](https://github.com/temnoon/openai_export_parser), [a forum thread](https://community.openai.com/t/decoding-exported-data-by-parsing-conversations-json-and-or-chat-html/403144?page=2), and the [reforecast note](../../doc/research/stage-01-reforecast/README.md). So the importer reads as little as it can: only `parent` links (a report says `children` is gone), any of the fields known to hold words, and any file names.

Module Contracts changed: `rikuri-import`, `rikuri-sources`, `rikurid`, `rikuri-cli`, `rikuri-testkit`.

`serde_json`, already used across the workspace, is now also a dependency of `rikuri-import`, with its `raw_value` feature, which keeps each chat's original bytes. No package was added to the lockfile.

## 3. Implement

- **Test code changed besides new tests:** `contract.rs` lists `serde_json` as an allowed dependency and its candidates have `left_out`. In `import_service.rs` the importer that does not exist is now called `claude`, the list of known importers has `chatgpt/1`, `import.completed` has `older`, and `a_new_daemon_has_no_importer_yet` became `a_daemon_without_importers_says_so`, since the daemon has one. No check was loosened.
- **Order of work:** the first draft of the importer was written just before the Task Contract above, which AGENTS.md §3 asks for first. No test had run by then.

## 4. Verify

Run in this cloud container, which has no live node. Importer tests are in `crates/rikuri-import/tests/chatgpt.rs`.

| Done when | Result | Evidence |
| --- | --- | --- |
| The suite every importer passes | Pass | `every_importer_keeps_the_contract` (`rikuri-sources`), with every file cut at every byte |
| Changed schemas refused; one strange message counted | Pass | `a_changed_format_is_refused_with_its_place`, `a_damaged_or_other_file_is_refused`, `a_message_that_cannot_be_read_is_counted_and_stops_nothing`, `a_strange_message_is_counted_and_a_strange_export_refused`, `half_a_character_does_not_stop_an_import` |
| All branches, a stable order, times | Pass | `every_branch_arrives_and_what_is_not_text_is_counted`, `the_order_does_not_depend_on_the_file`, `a_small_export_is_read_exactly` |
| Older exports; retry and conflict | Pass | `an_older_export_adds_only_chats_that_are_new` (`rikuri-sources`), `an_older_export_is_counted_and_retried` (`rikurid`) |
| A wrong `older` refused before the commit | Pass | `an_older_chat_that_is_misreported_is_refused`, `an_event_or_answer_that_misreports_is_refused` (`rikurid`) |
| The real command, one file and several | Pass | `the_daemon_as_it_ships_reads_a_chatgpt_export` (`rikurid`), `an_import_is_the_same_through_both_adapters`, `an_export_that_cannot_be_sent_exits_3` (`rikuri-cli`); also run by hand with the built `rikurid` and `rikuri`, zip and changed schema included |

- **Speed** (release build, made-up chats, this container): 500 chats with 10,000 messages (9 MB) in 9.5 s, repeated in 0.4 s, peak memory 58 MB. The test was a throwaway and is not kept.
- **Mutants** on the changed lines, before the review: 123, of which 26 did not compile, 92 were caught and 5 missed. One was a memory bound in the CLI, since removed as needless. One was the check that a part without words is a file: it has a test now, shown to fail against that mutant. One is the text of an error that nobody is shown. Two are in the crash tests' own importer, which this run did not build; the crash matrix uses it.
- **Full gate:** `scripts/quality/full-gate.sh` at `c2bad35`: `RESULT: PASS (15 steps)`, 536 tests; also passed at `a13a37f`, before the review. Only this record and one sentence of ADR 0021 changed afterwards.
- **Independent verifier, round 1** at `a13a37f`: **FAIL**, two Important findings. It drove the real binaries through 88 random histories of 40 steps against its own model, and found no loss, leak, panic or gained authority; its mutation run had 3 survivors, none in a check.
  - *One strange message still refused the whole export,* against the contract and ADR 0021 §6. Only strange contents were counted, not a message of another shape. Now any message that cannot be read is counted, and an export is refused if most of its messages are such. The test of the changed format required the old behaviour for a missing `author` or `content` and for a strange time; those cases moved to the new test, which shows the opposite.
  - *Another export under a used key can get the first answer,* if as many chats are older. Nothing is written, and nothing of an older chat is stored to compare with. The code is unchanged; ADR 0021 §6 and the contract above now say it, and a test pins it.
  - Nits fixed: a part with words and a file counts the file; words beside an empty list of parts are read; a chat's own time in another form refuses the export, so that the protection against older exports cannot turn off unseen; ADR 0021 admits believed future times and a further retry conflict; the README says what a hostile file can cost in memory. Left: two files of the same name from different folders are refused.
- **Independent verifier, follow-up** at `c2bad35`: **PASS**, no Important finding. 42 mutants on the corrected lines: 34 caught, 8 did not compile, none survived. 54 more random histories, a third of their messages strange, agreed with its model. One nit, fixed: ADR 0021 said that an export accepted as a retry would write nothing under a new key either, which is not always so.
- **Not yet proven:** a real export, its speed, and that the format is as described (T01.02, on the owner's machine); T01.01, T01.04 and T01.05 for Markdown; the macOS run.

## 5. Close Out

- **Outcome:** a ChatGPT export can be imported with `rikuri import chatgpt conversations*.json`, as far as made-up exports can show.
- **Limits used:** one repair cycle of two, two review rounds of two.
- **Safety:** no real chat was used, no live node was involved, no third-party package was added. After its first import an earlier build refuses to write in a home, as since S01.03. To undo before a first import, revert the merge.
- **Artifacts:** mutation output, the speed test and scratch files were outside the repository and removed.
- **Next:** S01.05, the Markdown and Obsidian importer, after the owner merges this. T01.02 when the owner has an export.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Reading the zip itself | Deferred | Needs a new third-party package: the owner's choice | If unpacking proves a nuisance |
| Storing pictures and other files | Deferred | They are counted; storing them is a feature of its own | Owner's choice after the first real import |
| Noticing that a numbered file was not given (`export_manifest.json`) | Deferred | Its form is known only by hearsay | T01.02 |
| A faster first import, and answering others meanwhile | Deferred | Whether it matters depends on a real export | T01.02 |
| Copies of one chat under several IDs, reported after a workspace merge | Deferred | They come in as separate chats; nothing is lost | If the owner's export has them |
