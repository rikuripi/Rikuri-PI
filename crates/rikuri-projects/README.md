# rikuri-projects — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.06. `rikurid` checks addresses through it; `rikuri` looks at folders through it.

## Purpose

Says what an address of a project may be, and what is in a project's folder now. Reading a project never means running it.

## Owns

- `Place`: a kind (`folder`, `git_remote`, `storage`), the device a folder is on, and an address that keeps the rules.
- What a device's name is: the first part of what `uname -n` prints, in small letters.
- `look`: whether a folder is still there, under its own path, and which branch and commit its `.git` has checked out.

## Must not own

- Which project a place belongs to, whether it counts, and a project's trust: `rikurid`.
- Storing anything.
- Starting a process, asking a server, or reading a project's own files (S01.07).

## Trust level / boundary

Trusted code that reads untrusted text: an address a client sent, and small files in a folder that anyone may have written. Both are checked before they are passed on, and are data.

## Canonical data touched

None. `rikurid` stores a `Place` in a location's row.

## Public contracts / interfaces

- `Place::{new, kind, device, address}`, `PlaceKind`, `PlaceError`. A stored `Place` is checked again when it is read.
- `device_name(name)`.
- `look(folder)` → `Found { git: Option<Git> }` or `Miss` (`gone`, `not_a_folder`, `leads_elsewhere`, `unreadable`). `Git { branch, commit }`: `None` means not known.

## Allowed dependencies

`rikuri-domain`, `serde`, `thiserror`. Test-only: `serde_json`, `tempfile`.

## Forbidden dependencies

Every crate that can reach the store, content, the ledger or the network; any Git library or process.

## Failure and degraded behavior

A refused address gives a fixed reason that never repeats it. A folder that cannot be used is a `Miss`. A Git file that is too large, not a regular file or not what Git writes makes the branch or commit unknown, never a guess.

## Health / last-success signal

N/A: a library with no state.

## Architecture / ADR links

Architecture §24, §4.31; [ADR 0021](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md) §5: the daemon opens no path a client names, so `look` is for clients.

## Threat / control links

- Threat: a password or token in an address is stored, or repeated in an error. Control: refused with a fixed reason. Test: `a_credential_is_refused_and_not_repeated`.
- Threat: an address later makes Git run a command or read an option. Control: a short list of forms. Test: `an_address_git_would_run_or_misread_is_refused`.
- Threat: a repository's settings run a command when somebody looks. Control: Git is not started. Test: `it_agrees_with_git_and_runs_nothing`.
- Threat: a link inside `.git` picks a secret elsewhere and has it shown as a commit. Control: only a file under its own real path is read. Test: `a_link_inside_git_is_not_followed`.
- Threat: a folder is swapped for a link to another. Control: the real path must be the stored one. Test: `a_folder_that_is_not_there_is_a_miss`.

## Required tests

- [x] addresses and device names — `tests/place.rs`
- [x] the look, against real Git and against made-up and hostile files — `tests/look.rs`

## Documentation / help entry points

This file; rustdoc; the [Build Record](../../docs/build-records/2026-12-24-s01-06-project-registry.md).

## Known limitations / explicit debt

- A branch whose name has other capitals than its folder on disk can have an unknown commit on macOS.
- Uncommitted changes are not looked for: only running Git, or doing its work, would tell.
- A linked worktree and Git's newer `reftable` storage give an unknown branch or commit.
- A server in an address is a name or an IPv4 address, not IPv6.
- A password or token that looks like part of a path (`https://host/token/repo`, `https://host/x;token=…`) or like an SSH user's name cannot be told from one. An address with a `:` before an `@` is refused, also when neither is a login; one encoded twice is not noticed.
- A hard link inside `.git` cannot be told from the file itself. Whoever makes one needs to write on the same drive.
- Another program can change the folder between the look and its use.
