# Build Record — S01.08 Markdown projection, step 2: chats and notes

| Field | Value |
| --- | --- |
| Change | The owner's chats and notes are readable pages too, and forgetting one takes its page off the disk |
| Date | 2026-12-25 |
| Author / agent session | Claude Code project session "Build Rikuri's Stage 01 projection" |
| Branch | `claude/s01-08-chats-and-notes-pages` |
| Base | `4b6d6ac` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.08. Nothing here closes or claims a gate |
| Related ADR / requirement | Architecture §20.3.1, §21; PRD KNOW-005, KNOW-011, SEC-023; ADR 0020; ADR 0021; Test Strategy T01.09, T01.13, T01.16 |
| Risk tier | **High-risk**: private chats and notes in plain files, and forgetting them |
| Status | Ready for the owner's merge |

## 1. Plan — Task Contract

1. **Outcome:** The owner browses their chats and notes in Obsidian (or any editor) beside what Rikuri knows, and a chat or note they forget is no longer in that folder.
2. **Scope:** Stage Plan S01.08, step 2 of 2. High-risk.
   - `rikuri-projection`: a page for each chat and each note; removing the pages of what was forgotten.
   - `rikuri-sources`: finding the source a deletion unit belongs to.
   - `rikurid`: chats and notes in `projection.build` and `projection.status`; `content.forget` of a source also forgets the kept edits of its page and clears the folder, at once or at the next start.
   - Not included: rendering stored Markdown as formatted text; links between chats and concepts; pages written by themselves after a change; forgetting a concept or claim (S01.10); backup and restore (S01.10, S01.11).
3. **Done when:**
   - Every chat and note that is neither forgotten nor `secret` has a page with its title, times, who wrote what, branches, and its words as captured; code keeps its indentation; Chinese, Japanese and Korean arrive intact (T01.13).
   - Stored words cannot act as Markdown, HTML, a link, a property or a plugin's command in a page.
   - After a forget no file in the folder, the work folder or the manifest holds the words, titles included; and the kept edits of the page are forgotten with it (T01.09, T01.16).
   - A page the owner changed is never deleted: it stays, the answer does not say `erased`, and it names the file.
   - A forget cut short at any step is finished at the next start or build, and a build that runs at the same time brings nothing back.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** The owner chose on 2026-12-25 "Knowledge, chats and notes", told that an unencrypted copy of the whole history then sits on the disk, and that this is the second step. Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

I will know this works when a chat is forgotten and a search of every file under the home finds none of its words.

## 2. Design

- **One page for each chat and each note, and no other page says a word of it.** The index only names the folders, without titles or counts. So forgetting a chat means removing one page, and the rest of the folder stays true.
- **The words are shown as captured**, escaped, in a quotation. Unlike a claim, a message keeps its indentation, and a code block stays one. What language it is in is left out, and a block with `<%` is shown as escaped words: plugins run both.
- **Forgetting is one transaction for the chat and the kept edits of its page.** An edit holds the page it was made on, and so the chat's words. One `content.forgotten` event names every unit, so the rule that a command has one event of a kind for its key stays as it is. The replay forgets every unit an event names.
- **The folder is cleared after the commit**, when nothing can bring the words back: the page, copies moved aside, half-written files, then the manifest, which until then says what is left to do. The same is done at each start and before each build. A build that looked before the forget cannot keep an edit after it, and what it wrote is cleared, since the two take turns.
- **A page the owner changed is not deleted**, because Rikuri never deletes what somebody typed in the folder. It is no longer taken for an edit, which would store the forgotten words again. Its `id` property is how it is found later, wherever it was moved in the folder and whatever the manifest says.
- **The format of a page has a new version** (`rikuri-projection/2`): the pages are written anew at the next build.

Module Contracts changed: `rikuri-projection` (may now use `rikuri-sources`), `rikuri-sources`, `rikurid`, `rikuri-cli` (help text).

## 3. Implement

- `crates/rikuri-projection/src/{sources,markdown,folder}.rs`; `source_of_unit` in `rikuri-sources`; `apps/rikurid/src/kernel/{projection,content}.rs`, the candidate check in `candidate/content.rs`, the replay in `health/content.rs`.
- **Test code changed besides new tests:** `tests/pages.rs` calls `render` with a reader; the search of the home in `projection_service.rs` also looks at file names; the generator's version in one assertion. No assertion was removed or loosened.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| A page for each chat and note that is neither forgotten nor `secret`: title, times, who, branches, words, code | Pass | `a_chat_is_a_page_with_who_said_what_and_when`, `a_note_is_a_page_with_its_latest_words`, `what_has_no_title_is_named_by_its_first_words`, `code_is_shown_as_code`, `a_secret_or_forgotten_source_has_no_page`; through `rikurid`: `chats_and_notes_are_pages_too` |
| Stored words do nothing on a page | Pass | `code_is_shown_as_code`, `any_words_of_a_source_stay_words` (random words) |
| After a forget no word in the folder, the work folder or the manifest; the kept edits go too | Pass | `a_forgotten_source_is_gone_from_every_file`, `a_damaged_manifest_keeps_no_word`; through `rikurid`, looking into every file of the home: `a_forgotten_chat_is_gone_everywhere`; a defect planted in the transaction: `a_forget_that_leaves_an_edit_is_refused` |
| A changed page stays, the answer names it and does not say `erased` | Pass | `a_changed_page_of_a_forgotten_source_stays_and_is_named`, `a_changed_page_of_a_forgotten_chat_stays_and_is_named`, `an_editor_that_saves_while_its_page_is_forgotten_is_heard` |
| Cut short at any step it is finished; a build at the same time brings nothing back | Pass | `a_forgotten_source_is_gone_from_every_file` (13 states of a stopped build, the forget stopped at each step), `a_forgotten_chat_leaves_the_folder_at_the_next_start`, `an_edit_of_what_was_forgotten_meanwhile_is_not_kept`; SIGKILL at the four crash points: `s01_08_kill_9_at_every_point_of_forgetting_a_chat_with_a_page` |

- **Found by the tests while building:** a code block with a template's command made what followed it code, by its closing line; and two `content.forgotten` events under one key were rightly reported as a duplicate effect, which is why there is one.
- **Mutants** on the changed lines: 214, of which 29 did not compile, 175 were caught, 3 ran without end (caught) and 7 were missed. One was in a condition that was not needed, now removed; for the others tests were added, and all are caught now.
- **Size:** 3000 chats of 20 messages (90 MB of text), in a release build: 4 to 5 seconds and 600 MB of memory for a build. A real export has not been tried.

### Review round 1 (independent verifier, at `a38409f`): Fail, three Important

No finding lost or overwrote something the owner typed. Red run first for each, in a commit of its own.

- **I1, fixed.** A template's command in an imported title was escaped in the heading and the words, but not in the page's properties, which such a plugin reads too. The value now has `\u003c%`, which is the same text to whatever reads properties. This also covers a concept's names, from step 1. Test: `no_plugin_finds_a_command_or_a_field_in_stored_words`.
- **I2, fixed.** With a lost or damaged manifest a forget answered `erased: true` although an edited copy without its `id`, moved aside or still in its place, had the words. A page moved aside is now cleared by the hash in its name, or named if it was changed; and a page is also told by the end of its file's name, which is the end of the `id`. Test: `without_a_manifest_changed_pages_are_still_found`.
- **I3, fixed.** Asking again answered `erased: true` while the changed page was still there, if it had lost its `id`. Its name tells now, each time, and after a restart. Test: `a_forget_asked_again_does_not_say_erased_too_soon`.
- **Nits:** `name:: value`, a field to some plugins, is broken up outside code blocks; a file whose name is not text counts as one that may hold the words; the IDs are collected once and not for each file. Recorded in the README: a file of the owner's in the folder that is too large or cannot be read counts as one that may hold the words.
- **Tests changed:** two assertions that a second forget names nothing now say that it names the same file, and one shows `a::b` as `a:\:b`.
- **Mutants of the repair:** 30, of which 1 did not compile, 28 were caught and 1 was missed; a test for it was added.
- This was repair cycle 1 of 2.
- **Correction:** the red run of the test for I1 stopped in its own setup, before its assertion; the setup was changed with the fix. The random test `any_words_of_a_source_stay_words` did show I1 in that run, and the verifier saw the final test fail on the old source.

### Review round 2 (corrections only, at `b5dfa46`): Pass

No Important finding. The verifier's probes: 20 combinations of a lost manifest and an edited page, and 250 random histories with stops and restarts, in which no answer said `erased: true` while the words were on the disk. The nits were wording, corrected here and in the README after that commit; no code changed.

### Risk note for protected paths

No control, CI, guard, quality script or ADR is changed. In the Stage Plan, S01.08 is ticked: with step 1 (#123) and the way in (S01.05) this completes the item. It closes no gate.

### Final state

- **Full gate:** `scripts/quality/full-gate.sh`: `RESULT: PASS (15 steps)` at `a38409f` and, after the fixes, `b5dfa46`. Only documents changed after that. The commits were then moved onto `ad8e36a`, which changed documents only: `a38409f` is now `24d0cbd`, and `b5dfa46` is `6a3fddc`.
- **Not yet proven:** how the pages look and behave in Obsidian and its plugins; a real export; a loss of power; the macOS run; a managed restore (T01.09 and T01.16, with S01.10 and S01.11); CI, which runs on the pull request.

## 5. Close Out

- **Outcome:** `rikuri projection build` writes the owner's chats and notes as pages too, and `rikuri content forget` takes the page of a forgotten one off the disk, or says which file the owner changed and must delete.
- **Limits used:** one repair cycle of two, two review rounds of two.
- **Safety:** no live node was involved, no third-party package was added, no migration. Once a build is asked for, all chats and notes that are not `secret` are on the disk in plain text, closed to other accounts; the owner chose this. To undo, revert the merge and delete `knowledge/`; a home where a forget also took kept edits would then show an event that an older program does not follow, and stop writing.
- **Artifacts:** a temporary size measurement, mutation output and the verifiers' copies were not committed and are removed.
- **Next:** S01.10, backup, restore and forgetting, once this is merged. S01.09 needs questions about real imported history, which only the owner can give.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Formatted Markdown in chats and notes | Deferred | Imported markup would need a sanitizer | If the owner misses it |
| Links between chats and concepts | Deferred | Nothing records them yet | When claims cite passages |
| Guard against importing the generated folder as a vault | Deferred | Copies come in as notes, and forgetting the chat does not forget them | If seen in use |
| Less memory for very long histories | Deferred | 600 MB for 90 MB of text | With a real export (T01.02) |
