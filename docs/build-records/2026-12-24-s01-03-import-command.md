# Build Record — S01.03 importer contract, second slice (`rikurid`)

| Field | Value |
| --- | --- |
| Change | `import.run`: `rikuri` sends an export of any size, `rikurid` reads it with a named importer and stores it, all or nothing |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Build Rikuri's chat importer groundwork" |
| Branch | `claude/import-command-179808573612534` |
| Base | `c26e929` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.03. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) (section 5 added here); Architecture §7.3, §20.1, §41.7; F2; [first slice](2026-12-23-s01-03-importer-contract.md) |
| Risk tier | **High-risk**: canonical state, private data, a migration that existing homes receive, a change to the ledger's replay |
| Status | `DONE`, waiting for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner can hand a whole export to the running program in one command, and every rule of the library slice holds there too, through crashes and retries.
2. **Scope:** Stage Plan S01.03, **second slice**. High-risk.
   - `rikuri-api`: `import.run`, and a payload: bytes that follow the request line, up to 512 MiB.
   - `rikurid`: registers `imports` v1 (frozen from then on); the command, its events, its exact-effect check and its part of the ledger replay; the importer's code and place in the log when it refuses an export.
   - `rikuri import IMPORTER FILE`.
   - `rikuri-testkit`: the two small test importers move here, so the crash tests can use them.
   - Not included: any real importer (S01.04, S01.05). **A released `rikurid` knows no importer yet and says so.** Folders and zip files, speed on a real export, erasing files that a crash left without a row.
3. **Done when:**
   - Through the real socket, an export larger than 64 KiB is stored and reads back exactly after a restart; the same export again adds no row but the event and record of the command.
   - A damaged, unknown, cut or oversized export, a wrong name to bring back, or a payload on another command changes nothing, and the answer has a stable code. Nothing of the file is in the error or the log.
   - What was forgotten is skipped and listed with the title the export gives it, and comes back only when named.
   - No text, title, external ID or hash of one is in the database, ledger, idempotency record or log.
   - A retry gives the first answer; another export under the same key is a conflict.
   - SIGKILL at every crash point leaves no change or the whole change; the retry gives one effect.
   - A plan whose rows, events or answer differ from the request is refused before the commit. Rows and history that disagree, in either direction, quarantine writes, including one event more or fewer than the import says.
   - A home made before this change opens, gains the table and stays healthy.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.03 under AGENTS.md §6, "Continuing work", after the owner merged the first slice (PR 114, PR 116). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

## 2. Design

[ADR 0021 §5](../architecture/adr/0021-import-identity-and-repeated-imports.md) has the decisions and what was not chosen. In short: the client sends the bytes, one event causes the others, the mark stays out of the ledger, forgotten chats are listed with their title in the answer only, and a retry is compared with what is stored instead of with a hash.

Module Contracts changed: `rikurid`, `rikuri-cli`, `rikuri-api`, `rikuri-sources`, `rikuri-import`, `rikuri-testkit`.

## 3. Implement

- The effect of one captured, updated or added thing was already checked in `candidate/sources.rs`. It is split so that an import uses the same check for each of its parts.
- **Test code changed besides new tests:** `ToyChat` and `ToyNotes` moved, unchanged in what they do, from `crates/rikuri-sources/tests/import_contract.rs` to `rikuri-testkit`, so that the daemon's and the CLI's tests can use them. No assertion was changed.
- `rikuri-testkit` may only be a dev-dependency (crate policy, rule 5), so the daemon that the crash tests kill has its own importer of 60 lines, in `crash-injection` builds only.
- `Importer` now requires `Send + Sync`, as the kernel's other parts do, so that a kernel can still move to a server thread.
- Found while testing: a client that announced a payload and sent none left the daemon waiting for its timeout. The client now refuses to send that.

## 4. Verify

Run in this cloud container, which has no live node. Tests are in `apps/rikurid/tests/import_service.rs` unless named.

| Done when | Result | Evidence |
| --- | --- | --- |
| Over 64 KiB through the socket | Pass | `a_large_export_arrives_and_leaves_no_words`, `an_import_is_the_same_through_both_adapters` (`rikuri-cli`) |
| Reads back after a restart; a repeat adds only its event and record | Pass | `an_export_reads_back_and_a_later_one_adds_only_what_is_new` |
| Refusals change nothing and have a stable code | Pass | `an_export_that_cannot_be_read_changes_nothing`, `a_payload_that_is_not_as_announced_is_refused`, `an_export_that_cannot_be_sent_exits_3` (`rikuri-cli`), `a_class_is_never_loosened` |
| Forgotten: skipped, listed, back only when named | Pass | `what_was_forgotten_is_named_and_comes_back_only_when_asked_for` |
| No words, ID or hash left | Pass | `a_large_export_arrives_and_leaves_no_words`; the crash matrix searches the home and the log too |
| Retry and conflict | Pass | `a_retry_gives_the_first_answer_and_another_export_is_a_conflict` |
| SIGKILL at every point | Pass | `s01_03_kill_9_at_every_point_of_an_import_then_one_effect` (`crash_matrix.rs`) |
| Planted defects refused before the commit | Pass | `src/kernel/imports_check_tests.rs`: 5 plans, 11 rows, 24 events and answers |
| Rows and history that disagree quarantine writes | Pass | `the_replay_finds_an_import_that_disagrees`: 13 cases |
| An older home | Pass | `an_older_home_gains_imports_and_keeps_its_sources` |

- **Speed** (release build, made-up chats, this container): 500 chats with 10,000 messages (10 MB) in 17 s, 2,000 with 40,000 (41 MB) in 75 s; repeated in 0.4 s and 2.3 s; the replay of all of it in 1.4 s; peak memory 250 MB. The test was a throwaway and is not kept.
- **Mutants** on the changed lines (`cargo mutants --in-diff`): 242, of which 44 did not compile and 9 were missed. The 9 were the payload limit and the two waiting times written nowhere else, the exact limit of a request line, a third version, an import that finds nothing in an unused space, and a request to bring back a chat that was not forgotten. Each has a test now; those functions run again: 26 of 26 caught. The test importers were left out.
- **Full gate:** `scripts/quality/full-gate.sh` at `d8bf466`: `RESULT: PASS (15 steps)`, 509 tests. Two runs before it failed, and neither was the product's behaviour: a test client that did not expect a refusing daemon to close first (then run 520 times without a failure), and a lint exception, now a named type. Only this record changed afterwards.
- **Independent verifier, round 1** at `4845da5`: **PASS**, no Important finding. It drove the real binaries, 25 rounds of random imports, forgets and restarts, and payloads cut at every byte, and confirmed that a home goes back to the earlier build before a first import and not after. Its four nits are limits, now stated in ADR 0021 (Consequences) and the `rikurid` README: an altered mark goes unnoticed; one retry after a bring-back is a conflict; the replay does not compare the counts of what an import left alone; the forgotten list can be `null`. The code did not change after its check.
- **Not yet proven:** a real export and its speed; T01.01 to T01.05 with the real importers; the macOS run.

## 5. Close Out

- **Outcome:** one command hands an export to the running program, and all of the library's rules hold there, through crashes and retries. It is of use once an importer exists (S01.04).
- **Limits used:** no repair cycle of two, one review round of two.
- **Safety:** a home opened by this build gains one empty table. After its first import an earlier build refuses to write in it. No real chat was used, and no live node was involved. To undo before a first import, revert the merge.
- **Artifacts:** mutation output and scratch files were outside the repository and removed.
- **Next:** S01.04, the ChatGPT importer, after the owner merges this.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Finding an altered mark (recompute it from the encrypted ID) | Deferred | Needs an edited database file; costs a decryption for each source | With the backup and integrity work, S01.10 |
| Folders and zip files in `rikuri import` | Deferred | Depends on what the real exports are | S01.04, S01.05 |
| Other requests wait while an import runs | Deferred | The daemon serves one connection at a time by design so far | Before anyone but the owner can connect |
| Deleting encrypted files that no row names | Deferred | Deletion of files is its own decision | S01.10 |
| The export passes through memory that is not wiped | Deferred | As for every request's text | With that item |
| Reporting what an importer left out; older exports after newer ones | Deferred (first slice) | Needs the real format | S01.04 |
