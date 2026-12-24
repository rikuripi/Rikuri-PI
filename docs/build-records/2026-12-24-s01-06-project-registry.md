# Build Record — S01.06 Project registry and resource resolver

| Field | Value |
| --- | --- |
| Change | Rikuri knows the owner's projects, where each one is, which place is the real one, and that none may run code |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Build Rikuri's project registry" |
| Branch | `claude/project-thread-gl2po9` |
| Base | `c902cbb` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.06. Nothing here closes or claims a gate |
| Related ADR / requirement | Architecture §24, §4.31, §27.6; PRD PROJ-001, PROJ-002; [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) §5 (the daemon opens no path a client names) |
| Risk tier | **High-risk**: canonical state, execution trust, untrusted folders, and addresses that can hold credentials |
| Status | In progress |

## 1. Plan — Task Contract

1. **Outcome:** The owner can ask where a project is and get the one place that counts, checked at that moment, never an old copy.
2. **Scope:** Stage Plan S01.06. High-risk.
   - `rikuri-projects` (new crate): what an address may be, and the look at a folder.
   - `rikuri-domain`: the location ID.
   - `rikuri-api`, `rikurid`: the writes `project.create`, `location.add`, `location.choose`, `location.retire`; the reads `project.list`, `project.show`, `project.resolve`; their candidate check and replay.
   - `rikuri-cli`: `project` and `location`; `project resolve` looks at the folder.
   - Not included: raising or revoking trust (S03.04), running or cloning anything, reading a project's files (S01.07), asking a Git server, renaming a project, forgetting a project or an address, finding projects by itself.
3. **Done when:**
   - A project starts `untrusted_read`; no command changes that; a stored project with another trust is found by the replay and stops writes.
   - A project has at most one authoritative location. Without one, `project.resolve` refuses; it never answers with another copy.
   - An address with a password, token, query or option in it is refused, and the refusal does not repeat it.
   - `rikuri project resolve` says what is in the folder now (branch and commit), runs no Git and nothing of the project, and fails if the folder is gone, or is now somewhere else.
   - Events hold IDs and fixed words, never a name or an address.
   - Each write: one effect after SIGKILL at each crash point; a planted defect is refused before the commit; a changed row or event is found by the replay.
   - The CLI and the in-process adapter give the same answers.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.06 under AGENTS.md §6, "Continuing work", after the owner merged S01.05 (PR 120). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

I will know this works when a project on this machine resolves to its folder, branch and commit; the same project refuses after the folder is moved; and one on another machine says which.

## 2. Design

- **A location** is one place a project is: a `folder` on a named device, a `git_remote`, or `storage` (a NAS or cloud address). It is a row of the object registry like a task, so there is no migration.
- **Authoritative is the owner's word.** `location.add --authoritative` or `location.choose` says which place counts; the one before loses it in the same command, and the answer names it. Nothing is guessed: with no such place, resolving refuses and says so.
- **Retired, not deleted.** A place that is gone is `retired`: it stays in the history, is never resolved, and cannot come back. The same address can be added anew.
- **Who looks.** The daemon opens no path that a client names (ADR 0021 §5), and it serves one request at a time, so a dead network drive would stop it. It answers with the record; the client on that device looks at the folder.
- **The look runs nothing.** Git can run commands named in a repository's own settings, so `.git/HEAD` and the branch's file are read directly, as data, with size limits. A linked worktree's `.git` file points elsewhere and is not followed: its branch and commit are `null`, meaning not known.
- **A folder that leads elsewhere now** (it, or a folder above it, became a symbolic link) is refused, not followed.
- **This device's name** is the first part of `uname -n` in small letters, or `$RIKURI_DEVICE`. A wrong name makes a folder "on another device"; it cannot open one that is not there.
- **Names** are unique without regard to capitals, so a name resolves to one project.
- **Not encrypted:** names and addresses are readable in the database, like concept labels and task titles. A location's privacy class is `local_only`, the class of what nobody has classified.

Module Contracts: new `rikuri-projects`; changed `rikuri-domain`, `rikuri-api`, `rikurid`, `rikuri-cli`.
