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
| Status | IN PROGRESS |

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
   - An older export after a newer one adds only the chats that are new, and the same exports in any order and number add nothing more. A retry of it gives the first answer; another export under its key is still a conflict.
   - The planted-defect tests refuse a wrong `older` count before the commit.
   - `rikuri import chatgpt` works through the real binaries, with one file and with several.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.04 under AGENTS.md §6, "Continuing work", after the owner merged S01.03 (PR 118). Tools: Rust toolchain in this cloud container (no live node), web pages about the export format, GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured. No real chat enters the repository or this container.
