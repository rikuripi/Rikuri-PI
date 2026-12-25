# Build Record — S01.08 Markdown projection, step 1: knowledge

| Field | Value |
| --- | --- |
| Change | The owner can browse their concepts and claims as linked Markdown pages, and nothing they change in a page is ever lost |
| Date | 2026-12-25 |
| Author / agent session | Claude Code project session "Build Rikuri's Stage 01 projection" |
| Branch | `claude/project-thread-mcr0c4` |
| Base | `b055cf4` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.08. Nothing here closes or claims a gate |
| Related ADR / requirement | Architecture §20.3.1, §21; PRD KNOW-005, KNOW-011, SEC-023; ADR 0017; ADR 0020; Test Strategy §6.3, T01.16 |
| Risk tier | **High-risk**: private data in plain files, and preserving the owner's edits |
| Status | Step 1 ready for the owner's merge; step 2 (chats and notes) follows as a task of its own |

## 1. Plan — Task Contract

1. **Outcome:** The owner opens a folder in Obsidian (or any editor) and browses what Rikuri knows as linked pages; whatever they change there is kept before the page is written again.
2. **Scope:** Stage Plan S01.08, step 1 of 2. High-risk.
   - `rikuri-projection` (new crate): the pages of concepts and claims, the manifest, and replacing a page without losing an edit.
   - `rikuri-domain`: the ID of a kept edit. `rikuri-sources`: kept edits are not loose texts for search.
   - `rikuri-api`, `rikurid`, `rikuri-cli`: `projection.build`, `projection.status`, `projection.edits`, `projection.edit`, and the health component `projection`.
   - Not included: **chats and notes as pages** (step 2, a task of its own: the owner chose on 2026-12-25 to have them written out too); the way in, which exists (S01.05); comparing and adopting edits (product Stage 2); forgetting a concept or claim (S01.10); backup and restore (S01.10, S01.11).
3. **Done when:**
   - Every concept and claim not marked `secret` has a page with its properties and links; what is left out is said, not hidden.
   - An unchanged page is written again without an edit being reported; a changed one is stored encrypted with its base, read back, listed, and only then replaced. No canonical row but the kept edit changes.
   - If the edit cannot be kept, if the base is unknown, or if the file changes meanwhile, the owner's bytes stay and the answer says so (T01.16).
   - A stop at any step, followed by another build, loses no edit, keeps none twice, and reports none that was not made.
   - A kept edit has the page's class or stricter, is not found by search, and can be forgotten.
   - Stored text cannot act as Markdown, HTML, a link or a property in a page; Chinese, Japanese and Korean arrive intact.
   - The CLI and the in-process adapter give the same answers.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.08 under AGENTS.md §6, "Continuing work". Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

I will know this works when a page edited by hand is replaced at the next build and the edit can be read back with the page it was made on.

## 2. Design

- **The manifest holds the text of each page, not only its hash.** An edit is kept with the page it was made on, so the two can be compared later (Architecture §20.3.1). A hash would only say that something changed.
- **An edit is any file that is not a text Rikuri wrote at that place.** The manifest is written before the pages, naming the old text and the new one, so a build stopped half way never takes its own page for an edit.
- **Replacing a page** is: keep the edit, move the page aside, look at it again there, put the new page where nothing is (a hard link, which cannot replace a file). If an editor saved in between, its version goes back, or stays and the new page waits.
- **A page moved aside is looked at once more** at the next build, because an editor may still have it open. It is cleared at the next build or start, and at once when a kept edit is forgotten.
- **A kept edit is an object of its own** (`pedit_…`) with a deletion unit of its own; its text, its path and its base are encrypted content (ADR 0020). It goes through the same transaction, candidate check and replay as every write. It needs no migration. Its class is the page's, or `local_only` if that is stricter: nobody has classified what the owner typed.
- **A build takes no idempotency key.** Repeating it is harmless; each edit kept has a key of its own, and the same edit of the same page is not kept twice.
- **Forgetting a kept edit** also removes its page, if a stopped build left it there: first the page, whose text the edit still holds, then the edit, so a stop in between leaves nothing that nobody can recognize. Whatever was typed on top of it since stays, and the answer then does not say `erased`.
- **What is `secret` is not written out.** A concept merged with a secret one goes with it. A page that would have named it says that something is left out.
- **Not built under quarantine**: pages of a state in doubt would look like the truth.

Module Contracts: new `rikuri-projection`; changed `rikuri-domain`, `rikuri-sources`, `rikuri-api`, `rikurid`, `rikuri-cli`.

## 3. Implement

- The pages in `crates/rikuri-projection/src/pages.rs` and `markdown.rs`; the folder in `folder.rs`; keeping edits in `apps/rikurid/src/kernel/projection.rs`, its candidate check and replay in `candidate/projection.rs` and `health/projection.rs`.
- The client waits ten minutes for `projection.build` and `projection.status`.
- **Test code changed besides new tests:** the unit test of the client's waiting times covers the new ones and has a new name; the list of consequential commands in another gained one. No assertion was removed.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| A linked page for every concept and claim that is not `secret`; what is left out is said | Pass | `a_concept_and_its_claims_are_linked_pages`, `a_merged_concept_is_one_page_with_every_name`, `what_is_secret_is_left_out_and_the_page_says_so` |
| Unchanged: written again without a warning. Changed: kept with its base, read back, listed, only then replaced; no other row changes | Pass | `an_unchanged_folder_is_written_again_without_a_warning`, `an_edit_is_kept_with_its_base_and_only_then_replaced`; through `rikurid`: `an_edit_is_kept_before_its_page_is_replaced`, `what_is_known_becomes_pages_and_nothing_else_changes`, `an_edit_that_does_not_read_back_is_not_kept` |
| Preservation failure, unknown base, racing edit: the owner's bytes stay, and the answer says so | Pass | `an_edit_that_cannot_be_kept_stays_where_it_is`, `a_lost_or_damaged_manifest_makes_conflicts_not_losses`, `what_is_not_ours_is_never_touched`, `an_editor_that_saves_at_any_step_is_not_overwritten` (two ways of saving, at every step) |
| A stop at any step loses nothing, keeps nothing twice, warns of nothing | Pass | `a_stop_at_any_step_loses_nothing_and_warns_of_nothing`, `a_stop_before_yet_another_version_warns_of_nothing`; SIGKILL at the four crash points: `s01_08_kill_9_at_every_point_of_keeping_an_edit_then_one_edit` |
| A kept edit: class of the page or stricter, not found by search, can be forgotten | Pass | `a_kept_edit_is_at_least_as_private_as_its_page`, `a_forgotten_edit_is_gone_everywhere`, `a_forget_cut_short_is_finished_at_the_next_start`, `a_forget_that_cannot_clear_the_folder_says_so` |
| Stored text does nothing on a page; every script arrives intact | Pass | `stored_words_do_nothing_on_a_page`, `any_words_give_sound_pages` (random text), `every_script_arrives_as_it_is` |
| CLI and in-process agree | Pass | `the_projection_is_the_same_through_both_adapters` |

- **By hand** with the built `rikurid` and `rikuri`: a concept named `東京 & <b>Tea</b>` became a page with its name escaped; a line added to `Index.md` was reported by `projection status`, kept by `projection build` and listed by `projection edits`; all files were the owner's alone; the daemon's log named the commands and never a word or path.
- **Mutants** on the changed lines, before the review: 419, of which 48 did not compile, 335 were caught, one ran without end (caught) and 35 were missed. Tests were added, among them for a stop followed by yet another version, an old page put back by hand, and a disk that fails at each place. What is still missed, with the reason:
  - The guard on the comparison after reading an edit back (`kernel/projection.rs`, `keep_edit`). The reason first given here was wrong; see review round 1, I3.
  - The three on a file that may not be read: `root`, as here, may read everything. The test for it was run as another user, where it passes, and fails when the guard never holds.
  - The flush of a folder to disk, which only a power loss shows, and two on how an error of making or removing a file is told apart, where the next step fails in the same way.
- The daemon's mutants ran in the production configuration, without the crash matrix: several existing tests require health to be healthy, which a `crash-injection` build never says.

### Review round 1 (independent verifier, at `40248d8`): Fail, three Important

No finding lost an edit of the owner's.

- **I1, fixed.** A forget answered `erased: true` while the forgotten words were still in the folder: in a page moved aside that an editor wrote to since, or in the page itself when the build that kept the edit was stopped before replacing it. The next build then kept them again. Red run first: `a_forgotten_edit_is_not_kept_again_from_its_page`, `a_forget_says_when_a_changed_file_may_hold_the_words`.
- **I2, fixed.** After a stopped build and a restart, an edit was kept with an older page as its base, because the start cleared the pages moved aside that told which one was there. Now that is written to the manifest before they go. Red run first: `an_edit_after_a_stop_has_the_page_it_was_made_on`, which stops at every step, twice, with and without a restart.
- **I3, fixed.** The comparison after reading an edit back was not tested, and could be: `an_edit_that_reads_back_as_something_else_is_not_kept`.
- **Found while fixing:** health repeated the disk's error with the page's path, and so its name. It now says neither.
- **Nits, corrected in the README:** a record that becomes `secret` stays in the work folder for one more build; what `history_lost` means; a crate's name.
- **Mutants of the repair:** 55, of which 6 did not compile, 45 were caught and 4 missed. Two were on the reason that health gives, now tested; one was in a rule that turned out to be unnecessary, now removed; the last only writes the same manifest once more.
- **Full gate** after the repair: `RESULT: PASS (15 steps)`.
- This was repair cycle 1 of 2.

### Review round 2 (corrections only, at `620fb89`): Fail, the rest of I1 and I2

The cases of round 1 are fixed and I3 is closed; no way was found to lose an edit. Two rarer routes were open:

- **I1, the rest, fixed.** The folder was searched only at places the manifest knows. After a merge, or with a lost or damaged manifest, a page saved again with the forgotten words was missed, and the answer said `erased`. Now the edit's own place is looked at whatever the manifest says, and every visible file is searched for the words. Red run first: `a_forgotten_edit_is_looked_for_whatever_the_manifest_says`.
- **I2, the rest, fixed.** An older page moved aside that could not be cleared was taken as proof about a later, stopped build; since the first repair this could also report Rikuri's own page as an edit. The manifest now marks what an earlier build moved. Red run first: `an_older_page_left_aside_proves_nothing_about_a_later_stop`.
- **Nits:** health recovers when a forget is completed, and the wording here and in the README is corrected. Recorded: a page saved again between moving and writing (README); newer words saved while a forget is stopped half way stay in the work folder and are reported, not kept.
- **Mutants of the second repair:** 55, of which 5 did not compile and 50 were caught.
- This was repair cycle 2 of 2. A third review round is the owner's to authorize (AGENTS.md §4, §5), so **no independent check has seen these last fixes yet**.

### Risk note for protected paths

No control, CI, guard, quality script, ADR or governing document is changed. S01.08 stays unticked in the Stage Plan until step 2.

### Final state

- **Full gate:** `scripts/quality/full-gate.sh`: `RESULT: PASS (15 steps)` at `40248d8`, `620fb89` and, after the last fixes, `4cfa01f`. Only this record changed after that.
- **Not yet proven:** an independent check of the last fixes (`4cfa01f`); how the pages look in Obsidian itself; a loss of power; the macOS run; a managed restore (T01.16, with S01.10 and S01.11); CI, which runs on the pull request.

## 5. Close Out

- **Outcome:** `rikuri projection build` writes what Rikuri knows as linked pages; what somebody changes in one is kept, encrypted, before the page is written again.
- **Limits used:** two repair cycles of two, two review rounds of two.
- **Safety:** no live node was involved, no third-party package was added, no migration. New files in the home, only once a build is asked for: `knowledge/`, in plain text, closed to other accounts. To undo, revert the merge and delete `knowledge/`; a home that has kept edits would then show events an older program does not explain, and stop writing.
- **Artifacts:** scratch homes, mutation output and tools were outside the repository and are removed.
- **Next:** step 2, chats and notes as pages, taken off the disk when they are forgotten, after the owner merges this.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Chats and notes as pages | Deferred | A task of its own; forgetting must remove them | Step 2, next |
| Writing pages by itself after a change | Deferred | Not in S01.08 | When the owner uses the pages |
| Comparing and adopting an edit | Deferred | Product Stage 2 | Stage 2 |
| Guard against importing the generated folder as a vault | Deferred | Harmless copies, visible as notes | If seen in use |
| Newer words saved while a forget is stopped half way are reported, not kept | Deferred | Needs a crash and a save in the same moment; nothing is lost | If seen in use |
