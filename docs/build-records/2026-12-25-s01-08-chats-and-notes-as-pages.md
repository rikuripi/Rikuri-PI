# Build Record — S01.08 Markdown projection, step 2: chats and notes

| Field | Value |
| --- | --- |
| Change | The owner's chats and notes are readable pages too, and forgetting one takes its page off the disk |
| Date | 2026-12-25 |
| Author / agent session | Claude Code project session "Build Rikuri's Stage 01 projection" |
| Branch | `claude/project-thread-mcr0c4` |
| Base | `4b6d6ac` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.08. Nothing here closes or claims a gate |
| Related ADR / requirement | Architecture §20.3.1, §21; PRD KNOW-005, KNOW-011, SEC-023; ADR 0020; ADR 0021; Test Strategy T01.09, T01.13, T01.16 |
| Risk tier | **High-risk**: private chats and notes in plain files, and forgetting them |
| Status | In progress |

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
