# rikuri-cli — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S00.07.

## Purpose

`rikuri`, the command-line client of `rikurid`: a thin, untrusted client that builds a request envelope, sends it over the daemon's socket and prints the response envelope as one JSON line.

## Owns

- Argument parsing (`clap`) for `init`, `task create|start|step|complete`, `space create|show`, `concept create|accept|alias|merge|unmerge|forget|show|find|list`, `claim create|supersede|forget|show|list`, `relation create|review|correct|show|list`, `grant create|revoke|list`, `idea capture|mark|show|list`, `artifact save|list|copy`, `content put|show|forget`, `source capture|update|list|show|read`, `message add|list|show`, `span create|show`, `import IMPORTER FILE...|FOLDER`, `project create|list|show|resolve`, `location add|choose|retire`, `search WORDS...`, `projection build|status|edits|edit`, `state show`, `ledger tail`, `system health`, and `raw` (a request envelope read from standard input, sent unchanged).
- Mapping the response to the documented exit code (`rikuri-api`): 0 success, 2 usage, 3 request refused, 4 daemon unavailable, 5 daemon failure.
- Reading the export for `import`, since the daemon opens no path a client names. Of a folder it reads the notes only ([ADR 0021 §7](../../docs/architecture/adr/0021-import-identity-and-repeated-imports.md)): nothing hidden, and nothing through a symbolic link. On stderr it says how many links and other files it did not send, and which note a refusal is about.
- Reading the file for `artifact save`, and writing one for `artifact copy --to`, for the same reason. The copy is a new file that only the owner can read; what is already there is not overwritten, and the artifact's own name never decides where. In the answer `copied_to` stands in place of the bytes. A copy that cannot be written is `invalid_request`, and one of a forgotten artifact `invalid_state`, both exit 3. If the client is killed while it writes, part of the copy stays at `--to`, not encrypted; delete it and copy again.
- Looking at a project's folder, for the same reason: `location add --folder` on this device sends the folder's real path, and `project resolve` adds what is there now under `live`. If the folder that counts should be on this device and cannot be used, the answer becomes `not_found`, exit 3, with the daemon's answer in `details`.
- This device's name: `$RIKURI_DEVICE`, or the first part of what `/usr/bin/uname -n` prints.
- Locating the daemon: `--home` (default `$RIKURI_HOME`, then `~/.local/share/rikuri`) and `--socket` (default `HOME/run/rikurid.sock`).

## Must not own

- State, decisions or validation of meaning: the daemon validates everything.
- Retries: a `daemon_unavailable` result is printed; the caller retries with the same idempotency key.

## Trust level / boundary

Untrusted client. It holds no state and no authority; anything it sends is validated by `rikurid`.

## Canonical data touched

None.

## Public contracts / interfaces

The `rikuri` command line and its exit codes; output is the `rikuri-api` response envelope, one JSON line (`--pretty` indents it). `live.state` of `project resolve` is `found` (with `git`: `branch` and `commit`, null when not known; `git` null when the folder itself has no `.git`, as for a bare repository or a part of one), `on_another_device`, `not_checked`, or in a failure `gone`, `not_a_folder`, `leads_elsewhere`, `unreadable`.

## Allowed dependencies

`rikuri-api`, `rikuri-domain`, `rikuri-projects`, `clap`, `serde_json`. Test-only: `rikurid` (library), `rikuri-testkit`, `tempfile`.

## Forbidden dependencies

`rikuri-storage`, `rikuri-ledger`, `rikurid`'s library (allowed only as a test-only dependency, so T00.09 can serve a daemon to the real binary), any network or async crate.

## Failure and degraded behavior

A usage error exits 2 before anything is sent. A daemon that cannot be reached or does not answer within `RESPONSE_TIMEOUT` gives `daemon_unavailable`, exit 4, with the command's outcome unknown.

## Health / last-success signal

N/A (no state between runs). `rikuri system health` asks the daemon.

```text
state / last_attempt / last_success / last_error / consecutive_failures / work_completed:
  N/A — reported by rikurid
```

## Architecture / ADR links

- Architecture §25.4, §42; Stage Plan S00.07.

## Threat / control links

- Threat: a client decides or caches state and disagrees with the daemon. Control: the CLI is stateless and prints the daemon's envelope unchanged, but for `project resolve`, where it adds what it saw, and `artifact copy`, where the bytes go to a file.
- Threat: an old copy, or a folder that is gone, is taken for the project. Control: `project resolve` succeeds only for the one place that counts, and fails if its folder here cannot be used. Test: `a_project_resolves_to_its_folder_as_it_is_now`.
- Threat: a stored name or a mistyped path makes `artifact copy` replace a file. Control: only `--to` decides, and only a new file is made; a link there is not followed. Test: `an_artifact_goes_in_and_comes_back_out`.

## Required tests

- [x] T00.09: the CLI and the in-process adapter give byte-identical envelopes and the same exit codes — `tests/t00_09_cli_matches_in_process.rs` (runs the real binary against a daemon served from the `rikurid` library)
- [x] S01.14: every knowledge subcommand and option gives the same envelopes as the in-process adapter — `tests/t00_09_cli_matches_in_process.rs`
- [x] S01.01: `content put|show|forget`, with the text on standard input kept byte for byte — `tests/t00_09_cli_matches_in_process.rs`; a text over the request limit is refused before it is sent — `tests/cli_exit_codes.rs`
- [x] S01.02: every `source`, `message` and `span` subcommand and option — `tests/t00_09_cli_matches_in_process.rs`
- [x] S01.02: `artifact save|list|copy`, the copy byte for byte, and what it must not overwrite — `tests/t00_09_cli_matches_in_process.rs`
- [x] S01.03: `import` with every option, a file over the request limit, and refusals — `tests/t00_09_cli_matches_in_process.rs`; a file that is missing or too large is refused before it is sent — `tests/cli_exit_codes.rs`
- [x] S01.05: a folder sends its notes and nothing else, is recognised from another place, and a refusal names the note — `tests/t00_09_cli_matches_in_process.rs`; a folder that cannot be sent — `tests/cli_exit_codes.rs`
- [x] S01.06: every `project` and `location` subcommand, and a folder that changes, moves or is on another device — `tests/t00_09_cli_matches_in_process.rs`; a place that cannot be added is not sent — `tests/cli_exit_codes.rs`
- [x] S01.07: `search`, its limit, a phrase and a refusal — `tests/t00_09_cli_matches_in_process.rs`
- [x] S01.08: `projection build|status|edits|edit` — `tests/t00_09_cli_matches_in_process.rs`
- [x] T00.10: smoke through the CLI checks content in `state show` — `scripts/quality/smoke.sh`
- [x] exit codes the parity run does not reach: 2 (usage), 4 (no daemon), 5 (a refused write) — `tests/cli_exit_codes.rs`

## Documentation / help entry points

`rikuri --help` and each subcommand's `--help`; this file.

## Known limitations / explicit debt

- Words given on a command line (labels, claim text, a source's title) can stay in the shell's history and show in the process list while the command runs. `rikuri raw` reads the request from standard input instead, and `rikuri content put`, `source capture|update` and `message add` read the text there.
- A stored text must fit one request (64 KiB with its JSON), except in an import.
- `import` takes one or more files, or one folder, together at most 512 MiB, not a zip. For ChatGPT: `rikuri import chatgpt conversations*.json` in the unpacked export. A file's name (not its folder) is sent with it. It waits up to an hour for the answer.
- For notes: `rikuri import markdown FOLDER`. Import the vault itself, always the same folder: notes are recognised by the folder's name and their path in it, so a part of it, or a renamed one, comes in as new notes. `--vault NAME` gives another name, for a renamed vault its old one, for a second vault with the same folder name one of its own.
- A page from `HOME/knowledge/projection` in such a folder stops the import, and the client names it: move it away, or take the line `generator` out of its properties if it has become a note of your own.
- Whether a folder typed in other capitals gets its real name on macOS is not proven; `--vault` settles it. A note that iCloud keeps as a hidden placeholder (`.NAME.md.icloud`, older macOS) is passed over like every hidden file.
- A folder is read as a whole before its size is checked: 600 MB of notes took 1.2 GB of memory and were then refused. A program that swaps a note for a symbolic link while the folder is being read could have that link followed.
- A folder on a drive that does not answer keeps `project resolve` waiting; the daemon goes on.
- If macOS gives the Mac another name, its folders count as on another device until `RIKURI_DEVICE` says the old one or they are added again. The device a folder is on is what the owner said, not proven.
- Repeating a `location add --folder` for a folder on this device that has gone since fails here, even if the first one was stored; `project show` tells.
- For a phrase the shell must leave the double quotes alone: `rikuri search '"blue suitcase" piano'`. What is typed stays in the shell's own history.
- `search` waits up to ten minutes, since the first one after `rikurid` starts builds the index.
- `projection build` and `status` wait up to ten minutes. They write and look in the daemon's home only; the folder is in the answer.
- `project resolve` through `rikuri raw` gives the daemon's answer only, without `live`.
- Unix only (local socket).
