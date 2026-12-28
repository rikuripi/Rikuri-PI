# Build Record — S01.01: one forget clears a thing from everywhere (T01.09)

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-28
- **Stage item:** S01.01 and its test T01.09, [Stage Plan](../../doc/Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md)
- **Risk tier:** routine as planned: tests and documents only. If the test finds a defect in the program, its correction is high-risk and the owner merges.

## 1. Plan — Task Contract

1. **Outcome:** The owner can rely on "forget" as one promise: whatever kind of thing it was, no command, page, search or file of Rikuri has its words afterwards, and a trace stays that something was forgotten.
2. **Scope:** T01.09 as one test over every kind of thing that can be forgotten, through the real `rikurid`; ticking T01.09 and S01.01. Not included: any new behaviour; backups (T01.10, done); SIGKILL (crash matrix, done); the other open items of Stage 01.
3. **Done when:** the things are forgotten one after another from one home, and afterwards no read command given any ID there is, no page, search or file shows its words, its tombstone is there, and the others are as they were; the test first shows that each word *was* where it should be; defects planted in the program are noticed; the full gate passes; one independent check has no Important finding.
4. **Authority:** AGENTS.md §6, "Continuing work". Repository tools, own branch, commits, push, pull request. No new package.
5. **Limits:** one task; two repair cycles; two review rounds.

I will know this works when a forget that leaves something behind anywhere makes the test fail, and the program as it is does not.

**Documents read first** (owner, 2026-12-26), at `96df844`: `AGENTS.md`, `REVIEW.md`, the Stage Plan (Stage 01, Experiment register), the PRD and Test Strategy where they speak of forgetting, ADR 0014 and ADR 0020. `AGENTS.md` last changed on December 24; ADR 0014 and ADR 0020 on December 25 and 26, with the work on forgetting, and the Stage Plan with each item. **Why this item:** S01.01 is the first one open. All of it was built by December 23, and it waited for T01.09, which needed search, pages and forgetting of knowledge; those exist since December 26. S01.09 needs questions from the owner's real history and S01.16 needs S01.09. S01.14 waits for the owner's answer on subject tags. S01.12 needs one more ADR and comes after this.

## 2. Design

Each part of T01.09 had a test of its own, for one or two kinds of things. None looked at all kinds, in all places, at once. `apps/rikurid/tests/forget_everywhere.rs` does:

- **One home, nine things:** a text, an idea, a chat with two versions and a cited passage, a note, an imported chat, a finished file, a statement, a concept with another name and a statement about it, and a kept edit of a page. Some are linked to each other or named in a grant.
- **It does not know where to look.** Every read command gets every ID the history names, and the test notes, from answers and refusals alike, which commands show which word. A list says which ones must, before the forget; so "nothing shows it" afterwards means something. A second test fails if a read command is added and not asked here.
- **After each forget:** nothing shows its words; no file of the home has them, in its name either; the unit's row says when it was forgotten and erased, its key is zeroes and its encrypted files are gone; the history names it; every other thing is shown by exactly the commands that showed it before.
- **At the end:** the same export again does not bring the chat back; after a restart with all pages deleted and built again, all nine are still gone; no file has a hash of a forgotten text or of the request that brought it; and the daemon's log has none of the words.

**One place where words stay, by design.** When the owner changes a page, the whole page is kept with their change, so also what Rikuri had written on it about something else. If that is forgotten later, the kept edit stays, because it is the owner's, and the answer names it under `edits_left` (S01.10). The third test shows that it is then the only place, that it is encrypted, and that forgetting the edit ends it.

## 3. Implement

- New: `forget_everywhere.rs`. No change to the program, no new package.
- **Changed test:** `a_forget_empties_the_index_without_another_search`, inside `rikurid`, now does the same for a concept and a statement. Only a test inside can see the index between a forget and the next search.

## 4. Verify

**Nothing was found wrong in the program.** The test passed as soon as its own lists were right. The one thing it taught: `content.show` shows every encrypted text by its content ID, also a title or a message. It is the owner's own command, and it forgets with the rest.

**Defects planted in the program,** one at a time in a scratch copy:

| Planted | Noticed by |
| --- | --- |
| None (twice) | nothing: all pass |
| The search index keeps a forgotten text | the test inside `rikurid` |
| The search index keeps a forgotten concept or statement | the test inside `rikurid` |
| A key is not erased | the new test, as the program then refuses the forget |
| The encrypted files stay | the new test |
| The pages of a chat or note stay | the new test |
| The pages about a concept or statement stay | the new test |
| A text stays in the hash of its request | the new test |
| A title stays in the hash of its request | the new test |
| Another name of a concept stays in the hash of its request | the new test |
| The relations of a forgotten concept stay | the new test, in the same way |
| The history does not name what was forgotten | the new test, in the same way |
| A kept edit that has the words is not named | the new test |
| The log says what was stored | the new test |
| The database is not written anew after rows go | not by the new test; by `the_purge_of_a_unit_without_content_leaves_no_word_in_the_database` |

In the three rows with a refusal, the program's own check before the commit came first, so they do not show that the test's checks of the key and the history can fail.

The index ones are not visible from outside: the next search drops what was forgotten before it answers.

**Full gate** at `b416019`: `scripts/quality/full-gate.sh` `RESULT: PASS (15 steps)`.

### Independent verifier, round 1, at `b416019`: PASS, no Important finding

It repeated 12 of the planted defects with the results above, planted five of its own, ran the test 30 times under load and forgot the things in nine other orders. Its five nits are corrected here:

- **In the test:** the hashes of an imported chat's title, message and ID are looked for too, and so are words in the text of a refusal. The test still passes.
- **In this record:** which rows are the program's own refusal, that the things go one after another, and when the ADRs last changed.

**What this does not prove.** Copies outside Rikuri, file system snapshots and worn-out disk blocks are out of reach (ADR 0020 §5). Names of spaces, projects and tasks cannot be forgotten yet, and are not here. All data is made up; a real export waits for an installed Rikuri (T01.02).

### Risk note: protected paths

- **Stage Plan:** S01.01 and T01.09 are ticked, with dated notes. Gates, order and wording are unchanged. Stage 01 stays open.
- **Not touched:** the guard, its policy, CI, the quality scripts, `REVIEW.md` and `AGENTS.md`.

## 5. Close Out

- **Outcome:** forgetting is shown to work as one promise, for every kind of thing and in every place Rikuri keeps words. S01.01 is complete.
- **Evidence:** §4; the CI run is on the pull request.
- **Safety:** tests and documents only. No live node, no new package; all data was made up.
- **Limits used:** no repair cycle; one review round.
- **Status:** done.
- **Next:** S01.12, the ADR on the two one-way Markdown flows. The owner accepts it.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| `source.list` and `source.show` show a forgotten chat or note without a title, and do not say that it was forgotten; ideas, artifacts and kept edits do say it | Backlog | Nothing is shown that should not be; it is only unclear | With the next change to the source commands |
