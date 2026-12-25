# rikuri-projection — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.08, step 1. `rikurid` calls it.

## Purpose

Writes what Rikuri knows as linked Markdown pages the owner can browse in Obsidian or any editor, and never loses what somebody changed in one.

## Owns

- What the pages say (`render`): one for each concept that stands for itself, with the names of those merged into it, one for each claim, and `Index.md`.
- How stored text becomes Markdown that does nothing: no markup, HTML, embedded picture, property or link of its own.
- The folder `HOME/knowledge/projection/`, the manifest `HOME/knowledge/projection.json` and the work folder `HOME/knowledge/projection-work/` (`Folder`). All are the owner's alone (0700, 0600).
- Replacing a page: a file that is not one of the texts Rikuri wrote there is an edit, given to the caller to keep, and only then replaced.

## Must not own

- Anything canonical. It reads rows and writes only its own files. Nothing on a page ever goes back into the records.
- Keeping an edit: the caller does (`rikurid`, encrypted). The way in for the owner's own notes: `rikuri-import`.
- What a concept or claim is (`rikuri-knowledge`), or who may see a space (`SpaceScope`).

## Trust level / boundary

Trusted kernel code. Stored text is untrusted data and is escaped. So is every file in the folder: it is read as bytes, never followed if it is a symbolic link, and never an instruction. The manifest is checked before it is believed.

## Canonical data touched

None is changed.

## Public contracts / interfaces

- `render(tx, scope, space)` → `Rendered { pages, withheld }`. A `Page` has its path, text, record, sources, deletion units and the strictest privacy class of all it was made from. The same records give the same bytes.
- `Folder::new(home)`; `status(pages)`; `build(pages, keep, watch)` → `Report`; `clear()`, which removes pages moved aside; `forget(path, text, watch)`, which removes what is at that place if it still is that edit; `may_hold(record, kept)`, whether a file in the folder may still hold a forgotten edit; `pages()`.
- `keep(&Edit)` must have the edit durable and read back before it returns `Ok`. `watch` is called before each step, for tests that stop there.
- `GENERATOR`, `MAX_PAGE_BYTES` (32 MiB).

## Allowed dependencies

`rikuri-domain`, `rikuri-knowledge`, `rikuri-storage` (for `Tx`), `blake3`, `serde`, `serde_json`, `thiserror`. Test-only: `proptest`, `rikuri-testkit`, `tempfile`.

## Forbidden dependencies

`rikurid`, `rikuri-ledger`, `rikuri-content`, any network, model or async crate.

## Failure and degraded behavior

- An edit that cannot be kept, a file that is not text or too large, a folder or link where a page should be: it stays as it is, is reported in `blocked`, and every other page is still written.
- Without a manifest that can be believed, a file that is not exactly the page about to be written is left and reported, never replaced. `history_lost` says that there is a manifest and it is damaged.
- An editor that saves while a page is replaced wins: the page is moved aside, compared again, and put back. A new page is only ever put where nothing is.
- A stop at any step: the next build goes on from there, and an edit made in between is kept with the page it was made on, not an older one. Test: `an_edit_after_a_stop_has_the_page_it_was_made_on`.
- What Rikuri never wrote is left and named in `unknown`. Hidden files, such as an editor's settings, are ignored.

## Health / last-success signal

`Report` and `Status`. `rikurid` reports them as the component `projection`.

## Architecture / ADR links

Architecture §20.3, §20.3.1; PRD KNOW-005, KNOW-011, SEC-023; [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md); [ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md); [Test Strategy](../../doc/Rikuri_Pi_Foundation0_Test_Replay_and_Acceptance_Strategy_v1.2.md) §6.3.

## Threat / control links

- Threat: the owner's edit is overwritten. Control: kept, read back, and checked again at the moment of replacing. Tests: `an_edit_is_kept_with_its_base_and_only_then_replaced`, `an_editor_that_saves_at_any_step_is_not_overwritten`, `a_stop_at_any_step_loses_nothing_and_warns_of_nothing`.
- Threat: a file that is not Rikuri's is deleted. Control: only a file whose bytes the manifest names is replaced or removed. Tests: `what_is_not_ours_is_never_touched`, `a_lost_or_damaged_manifest_makes_conflicts_not_losses`.
- Threat: a link in the folder makes Rikuri write elsewhere. Control: links are not followed. Tests: `a_page_that_became_something_else_is_left`, `everything_is_the_owners_alone_and_in_the_folder`.
- Threat: stored text acts as markup, a tracking picture or a property. Control: escaping. Tests: `stored_words_do_nothing_on_a_page`, `any_words_give_sound_pages`.
- Threat: something secret is written out, or its name shows through a merge or a link. Control: left out with all it is merged with, and said without its name. Test: `what_is_secret_is_left_out_and_the_page_says_so`.
- Threat: a page's label is looser than what is on it. Control: the strictest class of all its sources. Test: `a_page_is_as_private_as_the_strictest_thing_on_it`.
- Threat: a kept edit stays in the clear. Control: the page moved aside goes at the next build or start, and when a kept edit is forgotten. Test: `clearing_leaves_no_word_of_a_kept_edit`; in `rikurid`, `a_forgotten_edit_is_gone_everywhere`, `a_forgotten_edit_is_not_kept_again_from_its_page`, `a_forget_says_when_a_changed_file_may_hold_the_words`, `a_start_clears_the_pages_moved_aside`.

## Required tests

- [x] the pages — `tests/pages.rs`; the folder, a stop and an editor at every step — `tests/folder.rs`; escaping — `src/markdown.rs`
- [x] through `rikurid` — `apps/rikurid/tests/projection_service.rs`, `apps/rikurid/tests/crash_matrix.rs`; through the CLI — `apps/rikuri-cli/tests/t00_09_cli_matches_in_process.rs`
- [ ] T01.09 and T01.16 for a managed restore — S01.10, S01.11

## Documentation / help entry points

This file; rustdoc; the [Build Record](../../docs/build-records/2026-12-25-s01-08-markdown-projection.md).

## Known limitations / explicit debt

- **The pages are plain text**, `local_only` and `private` records included. The folder is closed to other accounts on the machine, but not to the owner's own programs, a backup, or a cloud service the owner points at it. Disk encryption is what protects it at rest.
- Chats and notes are not written out yet: step 2.
- Pages are written when asked, not after each change. When forgetting a concept or claim exists (S01.10), it must rebuild the pages.
- The manifest holds the text of every page, so that an edit can be kept with what it was made on. It is as private as the pages.
- A page moved aside stays until the next build or start, or until a kept edit is forgotten, for an editor that still has it open. One that writes to it after that loses what it wrote.
- A record that becomes `secret` is off its page at the next build, but the old page stays in the work folder and the manifest until the build or start after that.
- What somebody typed on top of an edit that is then forgotten is not taken away: it was not forgotten. `rikurid` says so, and the next build keeps it as an edit of its own, old words included. The same words in another file of the folder are not touched either, and `rikurid` says so. Hidden files, such as an editor's own copies, are not looked at.
- If a build stops after moving a page away and an editor then saves the old page there again, the edit is kept with the page that was about to be written as its base.
- An edit of over 32 MiB, or that is not text, is left in place and reported at each build until the owner moves it.
- A bare web address in stored text stays clickable. It is not opened by itself.
- Importing this folder as a vault is not prevented; its pages would come in as the owner's notes.
- Creating a page needs a file system with hard links; on one without them, nothing is written and the reason is given.
