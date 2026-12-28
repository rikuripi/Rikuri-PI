# ADR-0022: Two one-way Markdown flows

Status: Accepted by the owner 2026-12-28, by merging [PR 142](https://github.com/rikuripi/Rikuri-PI/pull/142), section 4 included, which was a new rule and is built since the same day. Proposed the same day on those terms.
Date: 2026-12-28
Owners: Henry Chen (product owner, accepts); Stage 01 implementer
Related requirements/tests: Stage Plan S01.05, S01.08, S01.12, T01.09, T01.13, T01.16; Architecture §20.3, §20.3.1; PRD KNOW-005, KNOW-011; Test Strategy §6.3; [ADR 0014](0014-backup-restore-and-lasting-forgetting.md), [ADR 0020](0020-content-encryption-and-crypto-shredding.md), [ADR 0021](0021-import-identity-and-repeated-imports.md) §7

This is the "two one-way Markdown flows" decision that the plan listed as ADR 0008. That number went to Paideia. Both flows were built before this record (S01.05 on December 24, S01.08 on December 25, 2026). It writes down what was decided and where, and adds one rule (section 4).

## Context / problem

The owner writes notes in Markdown, in Obsidian or another editor, and wants to read what Rikuri knows in the same way. One folder that both sides write would need a merge whenever both changed, and a wrong merge damages either the owner's notes or Rikuri's records without anyone noticing.

It is like a mailbox and a noticeboard. Letters go in through the mailbox, and notices are pinned on the board. Writing on a notice does not change what the office has on file, and the office never writes in the letters at home.

## Decision drivers

- The owner's own notes are never changed by Rikuri.
- Nothing becomes a record because a file changed (canonical authority, AGENTS.md §7).
- What the owner types is never lost, also when it is typed in the wrong place.
- Forgetting reaches every copy that Rikuri made.
- The pages can be read without Rikuri.

## Options considered

1. **Two flows, each one way, in separate folders** (chosen; Architecture §20.3).
2. **One folder, synchronised both ways:** needs a three-way merge, and any program that can write a file could change the records.
3. **Notes in only, no pages out:** nothing to protect on the disk, but the owner could read what Rikuri knows only through Rikuri.
4. **Pages out, with edits taken back as changes to the records:** option 2 by another name. A reviewed proposal from a kept edit is something else, and is product Stage 2.

## Decision

### 1. Notes in

`rikuri import markdown FOLDER` reads the owner's folder and stores each note as a source.

- **The folder stays the owner's and is the authority for its notes.** Rikuri reads it and writes nothing there: no ID, no property, no file.
- **What is stored is a snapshot, as evidence.** A changed note becomes a new version and the earlier ones stay. The same note again changes nothing. Rikuri knows only the states it was given.
- **It runs when asked.** Nothing watches the folder.
- A note is imported text, whoever wrote it. It is not taken for the owner's statement and has no authority to instruct.
- How a note is recognised, what is passed over, and what happens to one that was forgotten: ADR 0021 §3 and §7.

### 2. Pages out

`rikuri projection build` writes pages to `HOME/knowledge/projection/`.

- **What is written: concepts and claims, chats and notes.** The owner chose this on December 25, 2026 (decision card, "Knowledge, chats and notes"), over knowledge alone, knowing that it puts a readable, unencrypted copy of the history on the disk. Ideas and artifacts came later (S01.02) and have no pages; whether they should is a choice of its own.
- **What is `secret` is not written.** The page or the answer says that something is left out, not what.
- **The pages are written when asked,** and after a forget of a concept or claim if a page named it. Before the first request there is no copy on the disk.
- **The pages are never the authority.** They can be deleted and written again from the records. A backup leaves them out for that reason, and warns if some have changes that are not kept yet.
- **Stored words do nothing on a page:** no markup, link, picture, property or plugin's command of their own.
- The folder is closed to other accounts of the machine. Only disk encryption protects it at rest.

### 3. An edit of a page

- **It never changes a record.** Rikuri does not read pages back as knowledge.
- **It is kept before the page is written again:** encrypted, with the page it was made on, and read back. Only then is the page replaced. `projection status` shows edited pages, and `projection edits` the kept ones.
- **If it cannot be kept, the page stays as it is** and the answer names it. The same holds for a file that Rikuri does not know, for a page without a manifest that can be believed, and for one that an editor saves at that moment.
- A kept edit is as private as its page or more so, is not found by search, is in backups, and can be forgotten. It is forgotten with the chat, note, concept or claim that its page is about.
- **After a forget the pages about it go.** One the owner changed stays, since Rikuri does not delete what somebody typed. The answer then names it and does not say `erased`.
- Comparing an edit with its page, and turning it into a note or a proposed change, is product Stage 2. A change is then a new, reviewed revision, never a synchronisation.

### 4. What went out does not come in

**A page that Rikuri generated is not a source.** An import should refuse it and say which file it is.

Before this rule nothing prevented it. Tried on December 28, 2026 with the built programs: `rikuri import markdown HOME/knowledge/projection` took each page, the index too, as a note of the owner's. Then:

- The note behind a page was forgotten. The answer said `erased: true`, which was true of the note and its page, but its words were still found by search and stood on a new page, in the imported copy.
- What Rikuri wrote looks like evidence from outside. A claim could come to rest on its own page.

This takes a deliberate or mistaken import of that folder, or a page copied into the vault. The rule is to be built as a task of its own, with a failing test first. How a page is recognised is for that task; a page the owner copied and then rewrote is the hard case, and must not cost them their note.

**Built 2026-12-28** ([Build Record](../../build-records/2026-12-28-s01-12-refuse-generated-pages.md)). A page is told by the `generator` property that Rikuri writes on each. One such page refuses the whole import, like a note that is not text: nothing is stored, and the client names the file. The file stays where it is. Someone who made a page a note of their own takes that line out, and it is imported. What it does not recognise: a page whose properties were taken off or spelled in another way (such as `"generator":` in quotes), words copied from a page, and a page given to `rikuri source capture`, which takes one text by itself. A page imported before this rule stays until it is forgotten.

Not chosen: leaving it as a known limit, as the Build Records of S01.08 did ("if seen in use"). The loop defeats a forget without a word about it, and that is not noticed in use.

## Consequences

- To change what Rikuri knows, the owner uses Rikuri, not the page. Each page says so.
- To change a note, the owner edits it in the vault and imports again. Until then Rikuri has the earlier words.
- **A note exists up to three times:** in the vault, encrypted in Rikuri, and as a page. A forget reaches the last two. The vault is the owner's to clean, and the next import skips what was forgotten, unless the note was moved or renamed (ADR 0021 §7).
- The pages are as old as the last build.
- Links between notes stay text. The pages of notes do not link to each other.

## Security / privacy impact

High-risk subject: private text in plain files, and forgetting. This record changed no behaviour until section 4 was built, which only refuses. The new exposure, the readable copy, was the owner's choice (section 2). Copies that a cloud service or another program makes of either folder are out of Rikuri's reach.

## Data / migration impact

None. Both flows are in use with the schemas they were merged with.

## Rollback or reversal path

- Pages out: delete `HOME/knowledge/` and do not build. No record is lost, but changes typed there since the last build are, so build once first.
- Notes in: do not import. What was imported can be forgotten, one source at a time.
- Section 4: revert the change that built it, with a dated clarification here.

## Evidence

| Decision | Tests |
| --- | --- |
| The vault is only read: notes, nothing hidden, no links followed | `a_folder_is_its_notes_and_nothing_else`; read: `apps/rikuri-cli/src/folder.rs` |
| Byte for byte; versions; the same again changes nothing | `a_note_is_kept_as_it_is_and_known_by_its_path`, `the_daemon_as_it_ships_reads_a_folder_of_notes` |
| Pages of knowledge, chats and notes; no record changes | `what_is_known_becomes_pages_and_nothing_else_changes`, `chats_and_notes_are_pages_too` |
| `secret` stays out | `what_is_secret_is_left_out_and_the_page_says_so`, `a_secret_or_forgotten_source_has_no_page` |
| An edit is kept first, or its page stays | `an_edit_is_kept_before_its_page_is_replaced`, `an_edit_that_cannot_be_kept_stays_where_it_is`, `an_editor_that_saves_at_any_step_is_not_overwritten`, `a_lost_or_damaged_manifest_makes_conflicts_not_losses` |
| A forget reaches pages and kept edits | `a_forgotten_chat_is_gone_everywhere`, `a_changed_page_of_a_forgotten_chat_stays_and_is_named` |
| A generated page is not a note (section 4) | `a_generated_page_is_refused_and_a_note_about_one_is_not`, `a_generated_page_does_not_come_back_as_a_note` |
| Kept edits come back in a restore, forgotten ones do not | `everything_comes_back`, `what_was_forgotten_stays_forgotten` |

Not yet proven: how the pages look and behave in Obsidian itself, and a real vault.

## Follow-up tests

- Section 4: a generated page, the index, and a page copied into a vault are refused by name; a note that only quotes a page is not. Done 2026-12-28.
- T01.16 stays open in the Stage Plan. Its cases have tests above; closing it is a check of its own against Test Strategy §6.3.
