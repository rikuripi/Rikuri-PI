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
| Status | Verified; waiting for the owner to merge |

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

## 3. Implement

- The rules of an address and the look at a folder are in `rikuri-projects`, which depends on nothing that stores. The daemon uses only the first, the CLI both.
- `apps/rikuri-cli/src/live.rs` is the only place where a client changes the daemon's answer: it adds `live`, or turns the answer into a failure when the folder that counts cannot be used.
- The look compares a folder's real path with the stored one. That is why `location add --folder` on this device sends the real path.
- Found by the tests while building: `me:password@host:repo` was accepted, since it reads as server `me`; and `--git … --device …` was accepted by the command line and refused only by the daemon. Both are refused now.
- **Test code changed besides new tests:** none. No assertion was changed.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| Starts `untrusted_read`, and stays so | Pass | `no_command_raises_trust`, `the_replay_finds_what_does_not_add_up` (`rikurid`) |
| At most one place counts; without one, no answer | Pass | `at_most_one_place_counts` (random sequences), `a_project_resolves_to_the_place_that_counts` (`rikurid`) |
| No password, token, query or option, and none repeated | Pass | `a_credential_is_refused_and_not_repeated`, `an_address_git_would_run_or_misread_is_refused` (`rikuri-projects`), `words_stay_out_of_events_and_a_password_out_of_everything` (`rikurid`) |
| What is in the folder now, running nothing | Pass | `it_agrees_with_git_and_runs_nothing`, `what_git_would_not_write_is_not_known` (`rikuri-projects`), `a_project_resolves_to_its_folder_as_it_is_now` (`rikuri-cli`) |
| Events without names or addresses | Pass | `words_stay_out_of_events_and_a_password_out_of_everything` |
| One effect after SIGKILL at each point | Pass | `s01_06_kill_9_at_every_point_of_every_registry_write_then_one_effect`, 16 cells |
| A planted defect is refused; a changed row is found | Pass | `projects_check_tests.rs`, `the_replay_finds_what_does_not_add_up` |
| CLI and in-process agree | Pass | `a_project_resolves_to_its_folder_as_it_is_now` |

- **By hand** with the built `rikurid` and `rikuri`: a real repository resolved to its branch and commit; after the folder was moved, the same command failed with `gone`, exit 3; a folder on another device was named with that device; health stayed healthy.
- **An earlier build** (`c902cbb`) opened that home, refused writes (quarantine) and still answered `system.health`.
- **Mutants** on the changed lines, before the review: 229, of which 46 did not compile, 176 were caught and 7 missed. For six, tests were added (a `.git` that is a link, a long `packed-refs`, events about another project's or a retired location) or a condition that another check already covers was removed. The seventh, an unreadable folder taken for one without Git, lives only when the tests run as root, as they do here: run as another user, `a_folder_that_may_not_be_read_is_a_miss` catches it. A second run of the functions concerned caught all others.
- **Full gate:** `scripts/quality/full-gate.sh`: `RESULT: PASS (15 steps)` at `ab504ee`, and again at `8763cb7` after the repairs below.
- **Independent verifier, round 1** at `ab504ee`: **FAIL**, two Important findings. Both had no test; the failing tests are in `36a0b53`, the fixes in `8763cb7`.
  - A folder inside `.git` could be a link, so a hostile project could pick a file elsewhere and have it shown as a commit, if it held 40 or 64 hexadecimal characters. Now only a file under its own real path is read (`a_link_inside_git_is_not_followed`).
  - `https://proxy/https://me:password@host/x`, and a password with a `/` in it, were accepted and stored. Now a `:` before an `@` anywhere in an address, also encoded once, is refused (`a_credential_is_refused_and_not_repeated`).
  - Nits fixed: invisible and direction-changing characters in a branch name; an address typed as a folder was repeated in the error; what `git: null` means. Written down as limits: tokens that look like a path or an SSH user, a repeated `location add` for a folder gone since, and accents typed in two ways.
- **Independent verifier, round 2** at `a9f2209`, the corrections only: **PASS**, no Important finding. Its nits were fixed at `07d42e5` without another round, and the full gate passed there: a check of `.git` that the new rule made redundant is gone, three more invisible characters and the encoded short SSH form are refused. A hard link inside `.git` and a login encoded twice are written down as limits.
- **Not yet proven:** a real project on the owner's machines; the macOS run.

## 5. Close Out

- **Outcome:** `rikuri project resolve` gives the one place that counts, looked at that moment, or says why it cannot.
- **Limits used:** one repair cycle of two, two review rounds of two.
- **Safety:** no live node was involved, no third-party package was added, no migration. Projects and addresses are readable in the database file. Once a location is added, an earlier build refuses to write in that home; to undo, revert the merge, and use a copy of the home made before.
- **Artifacts:** mutation output, scratch homes and a worktree of the old build were outside the repository and removed.
- **Next:** S01.07, full-text search, after the owner merges this.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Raising or revoking trust | Deferred | Belongs to the sandbox work | S03.04 |
| The same folder in two projects | Deferred | Harmless while nothing runs | S03.04 |
| Renaming a project; forgetting a project or address | Deferred | Not in S01.06 | S01.10, or when the owner needs it |
| A privacy class for project names | Deferred | They are `normal`, as before | S02.x |
| Asking a Git server; uncommitted changes; linked worktrees | Deferred | Needs the network, or running Git | When a task needs it |
| IPv6 servers in addresses | Deferred | No known need | When the owner has one |
