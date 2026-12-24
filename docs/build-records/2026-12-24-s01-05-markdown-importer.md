# Build Record — S01.05 Markdown and Obsidian importer

| Field | Value |
| --- | --- |
| Change | `rikuri import markdown FOLDER` reads a folder of notes, such as an Obsidian vault: every note, or none |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Import Markdown and Obsidian notes" |
| Branch | `claude/project-thread-d4whkj` |
| Base | `cedc910` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.05. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) (section 7 added here); Architecture §20.1, §20.3 (Pipe B), §20.3.1; F2; [the ChatGPT importer](2026-12-24-s01-04-chatgpt-importer.md) |
| Risk tier | **High-risk**: private data, untrusted input, and which of the owner's files leave a folder |
| Status | `DONE`, waiting for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner can bring a whole folder of notes into Rikuri with one command, and again after editing them, with each note's history kept.
2. **Scope:** Stage Plan S01.05. High-risk.
   - `rikuri-import`: the importer `markdown/1`.
   - `rikuri-domain`: which path names a note, shared by the importer and the CLI.
   - `rikurid`: has the importer.
   - `rikuri import` takes one folder: its notes go with their paths under the folder's name, or the name given with `--vault`. It says what it did not send, and names the note that a refusal is about.
   - `rikuri-testkit`: a made-up vault with links, frontmatter and Chinese, Japanese, Korean and Arabic text, and a later copy of it.
   - Not included: parsed links and properties (nothing reads them yet; ADR 0021 §7), pictures and other files, following a note that was moved or renamed, telling an older copy of a vault from a newer one, watching a folder, writing to one (S01.08), a real vault.
3. **Done when:**
   - The importer passes the suite that every importer passes, with the made-up vault. With S01.04 this completes T01.01, T01.04 and T01.05; T01.05 has a property test for folders too.
   - A note's links, frontmatter, line ends, byte order mark and text in any script read back byte for byte.
   - Two vaults with the same paths stay apart, and the same vault is recognised from another place on the disk.
   - The CLI sends only notes: nothing hidden (`.obsidian`, `.trash`, `.git`), nothing through a symbolic link inside the folder, no other file; and it counts the links and the other files.
   - A note that is not text refuses the import, nothing is stored, and the owner is told which note it is.
   - `rikuri import markdown FOLDER` works through the real binaries.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.05 under AGENTS.md §6, "Continuing work", after the owner merged S01.04 (PR 119). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured. No real note enters the repository or this container.

## 2. Design

[ADR 0021 §7](../architecture/adr/0021-import-identity-and-repeated-imports.md) has the decisions and what was not chosen. In short: a note is known by its folder's name and its path in it, it is kept byte for byte, the client reads the folder and sends notes only, and one note that is not text refuses the import and is named.

The Stage Plan suggests `pulldown-cmark` and `serde_yaml` for Markdown. Neither was added: no part of Rikuri reads links or properties yet, and both can be read later from the stored notes.

Module Contracts changed: `rikuri-import`, `rikuri-domain`, `rikurid`, `rikuri-cli`, `rikuri-testkit`.

## 3. Implement

- `apps/rikuri-cli/src/folder.rs` is the only code that walks a folder. It reads and never writes.
- An error says only an item's number, since the daemon logs it. The client, which knows the paths it sent, says on stderr which note that is.
- **Test code changed besides new tests:** the helper that runs the real CLI also gives its stderr, and the parity daemon has the new importer. No assertion was changed. After the review the expected words of the two messages it questioned changed with them. `a_refused_write_exits_5` now waits for the file lock (next item).
- **A test that was there before failed once in the gate** after the corrections. `a_refused_write_exits_5` opens a home, closes it and opens it again. A `rikuri` that another test starts in that moment holds a copy of the closed home's file lock until it runs, so the second open was refused as "already open by another store". The new tests start more such processes: it failed in 3 of 26 runs of the file, and never alone. The helper now tries again for up to 5 seconds; then 150 runs passed. The daemon's lock is unchanged.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| The suite every importer passes; T01.05 for folders | Pass | `every_importer_keeps_the_contract`, `a_folder_imported_twice_adds_nothing` (`rikuri-sources`) |
| Byte for byte in any script | Pass | `a_note_is_kept_as_it_is_and_known_by_its_path` (`rikuri-import`), `the_daemon_as_it_ships_reads_a_folder_of_notes` (`rikurid`) |
| Vaults stay apart, and are recognised elsewhere | Pass | `two_vaults_with_the_same_paths_stay_apart` (`rikuri-sources`), `a_folder_is_its_notes_and_nothing_else` (`rikuri-cli`) |
| Only notes are sent; the rest is counted | Pass | `a_folder_is_its_notes_and_nothing_else`, `a_folder_that_cannot_be_sent_exits_3`, `a_name_that_is_not_text_matters_only_for_notes` (`rikuri-cli`) |
| Not text: refused, nothing stored, named | Pass | `what_is_not_a_note_is_refused_with_its_place` (`rikuri-import`), and the daemon and CLI tests above |
| The real command | Pass | the CLI test above; also by hand with the built `rikurid` and `rikuri`, from inside the folder and by its path |

- **Speed** (release build, 2,000 made-up notes, this container): 3.3 s, repeated in 0.8 s, with a peak of 25 MB. The script was a throwaway and is not kept.
- **Mutants** on the changed lines, before the review: 63, of which 13 did not compile, 49 were caught and 1 missed: the condition for saying what was not sent. It was rewritten and has a test. The reviewer's own run after that, at `3ef4dfe`: 59, of which 13 did not compile, 46 were caught and none was missed.
- **Full gate:** `scripts/quality/full-gate.sh`: `RESULT: PASS (15 steps)` at `3ef4dfe`, and again after the corrections below.
- **Independent verifier, round 1** at `3ef4dfe`: **PASS**, no Important finding. It drove the real binaries on scratch vaults, through edits, a forget, a move and a restart. Its nits:
  - Fixed: a note's name went to the terminal as it was, so a hostile one could clear the screen or fake a line; it is quoted now. Messages for a folder without notes or a missing folder said the wrong thing. A test's comment was wrong. This record's mutant count was incomplete.
  - Written down as limits in the CLI's README: a folder's size is checked after it is read, and a note swapped for a link at the wrong moment would be followed.
- **Not yet proven:** a real vault, on the owner's machine; the macOS run.

## 5. Close Out

- **Outcome:** a folder of notes can be imported with `rikuri import markdown FOLDER`, as far as a made-up vault can show.
- **Limits used:** no repair cycle, one review round of two. The nits were fixed after it, without another round.
- **Safety:** no real note was used, no live node was involved, no third-party package was added, no migration. After its first import an earlier build refuses to write in a home, as since S01.03. To undo, revert the merge; notes already imported stay readable.
- **Artifacts:** mutation output, the speed test and scratch folders were outside the repository and removed.
- **Next:** S01.06, the project registry and resource resolver, after the owner merges this.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Links and properties as data | Deferred | Nothing reads them yet; the stored notes have them | S01.07 or S01.08 |
| Following a moved or renamed note | Deferred | A guess could join two different notes | If the owner's vault moves often |
| Pictures and other files of a vault | Deferred | They are counted; storing them is a feature of its own | Owner's choice after the first real import |
| Names written with other characters by another system | Deferred | Needs a Unicode package: the owner's choice | If a real vault shows duplicates |
