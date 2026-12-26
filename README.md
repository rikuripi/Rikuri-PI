# Rikuri Pi

Rikuri Pi is a planned Personal Intelligence Platform. This repository contains the project planning baseline, Git hygiene, the AI-session guard described in AGENTS.md, and most of Foundation-0 Stage 00: a Rust workspace with its first library crates (`rikuri-domain`, `rikuri-storage`, `rikuri-ledger`, `rikuri-api`, and the test kit `rikuri-testkit`), the daemon `rikurid` and its CLI `rikuri`, and the repository's full quality gate. The Bootstrap gate and the Stage 00 part of the W1 crash gate have passed; Stage 00 itself is still open ([gate record](docs/stage-gates/foundation0/00-bootstrap-kernel.md)). To see it work, run `scripts/demo/stage-00.sh` after the setup in [Running the full gate](#running-the-full-gate).

For repository work, follow [AGENTS.md](AGENTS.md), which adapts the build procedure to Rikuri Pi’s SDLC and current repository maturity.

## Start here

Read the [documentation index](doc/README.md). The [Foundation-0 Re-baselined Stage Plan v2.1](doc/Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md) is the live implementation sequence and gate board. [ADR 0000](doc/Rikuri_Pi_ADR_0000_Foundation0_Scope_Reconciliation.md) explains how it fits the broader PRD, architecture, and earlier plans.

Stage 00 starts with repository/bootstrap work, then the Rust kernel and its crash-continuity proof. The stage plan lists the required build items, tests, experiments, and exit evidence. Its unchecked items remain unproven.

## Protecting the user's computer and data

Protecting private information, financial records, personal files/photos/videos, professional and proprietary databases, and secrets is Rikuri Pi's highest product responsibility. Access must be limited to the task, changes recoverable where promised, and protection claims backed by tests and independent review.

The adopted **Option C** direction keeps permissions under Rikuri's control, with AISecurity evaluating policy and qualified enforcement adapters applying it. OpenShell is the first Ubuntu candidate. See the [security threat model](docs/security/THREAT_MODEL.md) and [bounded OpenShell test receipt](docs/security/evidence/2026-09-28-openshell-v0.1.2/README.md). This is a planning decision with initial candidate evidence; production protection remains unproven.

## Working on macOS and Linux

The Foundation-0 plan uses Ubuntu as its full execution and security reference. Platform-neutral Rust core checks are also required on macOS. Native macOS execution containment is experimental in this plan.

On Linux, add that machine's SSH public key to the GitHub account with repository access ([GitHub SSH setup](https://docs.github.com/en/authentication/connecting-to-github-with-ssh)). Then clone with:

```sh
git clone git@github.com:rikuripi/Rikuri-PI.git
cd Rikuri-PI
git status
```

Keep credentials, private keys, local databases, and backups outside the checkout where possible. The [`.gitignore`](.gitignore) covers common accidental additions on macOS and Linux, but it cannot protect a file already tracked by Git or replace the secret scan required in Stage 00. Commit `Cargo.lock` when the Rust workspace is created; it is deliberately not ignored.

## Back up and restore

A Rikuri home is everything Rikuri holds for you: `~/.local/share/rikuri`, unless you chose another place. Stop `rikurid` before each of these commands.

1. **Once, save the spare key** to a USB stick you keep in a drawer, or print it: `rikurid key save /media/stick/rikuri-spare.txt`. It is the only thing that opens a backup. Without it, a backup is a locked safe with no key.
2. **Back up** to a folder on another disk: `rikurid backup /media/disk/rikuri-backups`. Make the folder first. Each run adds one complete, encrypted backup. Do not keep the spare key in the same place.
3. **Try it out** now and then: `rikurid restore --verify BACKUP SPARE`, where `BACKUP` is one of the `rikuri-…` directories in that folder and `SPARE` is the spare key file. It does a whole restore on the side, checks it and throws it away.
4. **After losing the computer:** build Rikuri on the new one, connect the folder and the spare key, and run `rikurid restore BACKUP SPARE`. If you had more than one backup folder, the restore says what to do with the others. Then start `rikurid`. A restore never touches a home that is already there.

To forget something: `rikuri content forget` for a chat, a note or a text, `rikuri concept forget` for a concept and `rikuri claim forget` for a claim. If you forget "Anna", claims that are only about Anna go too. A claim about Anna and Bob stays, and the answer lists it so that you can forget it as well. It cannot be undone.

What you forget stays forgotten, in old backups too:

- The file `forgotten.rikuri` in the backup folder lists what was forgotten, and a restore follows it. Keep it beside the backups. A copy of the folder knows only what was forgotten until it was made.
- If the folder was not connected when you forgot something, `rikuri health` says so. Connect it and start `rikurid` again.
- If that file is missing, damaged or too old, a restore stops and says why. `--record-lost` goes on all the same, and may bring back what you forgot after the backup.
- For a second or a bigger USB stick, run `rikurid backup` on it too. That is better than copying the first one by hand: both are then told what you forget, also if they take turns in the same port. A copy that Rikuri never saw is not.
- If you move or copy a backup folder, Rikuri asks which it is. `rikurid backup --same FOLDER` says it is the one it knows. `rikurid backup --copy FOLDER` says it is a copy, to be used beside the other one. After a restore it asks once for each folder but the one you restored from.
- If a folder is gone for good: `rikurid backup --drop FOLDER`.

Rikuri cannot reach copies it does not manage. If you copied the home by hand, or exported a chat, or someone else has an old backup and your spare key, then what was forgotten since can still be read there. Rikuri does not claim to erase it; destroy those copies yourself. The same goes for the original export of a chat you imported.

If a restore is cut off, a directory named like the home with `.restoring` (or `.verifying`) can stay beside it, with the key in it. The next restore of that kind removes it.

Generated pages (`rikuri projection build`) are not in a backup, since they can be made again. Your edits to them are, once a build has kept them.

## Running the full gate

`scripts/quality/full-gate.sh` is the repository's required gate. CI runs the same script on every pull request and every push to `main`, so a local pass and a CI pass mean the same thing. On a clean Ubuntu machine:

1. Install [rustup](https://rustup.rs) and `curl`. The pinned toolchain in `rust-toolchain.toml` (with rustfmt and clippy) installs itself the first time `cargo` runs in the checkout. Python 3 (Ubuntu's default `python3`) runs the guard tests and the ratchet.
2. Install the two pinned gate tools, checking their published SHA-256 digests:

   ```sh
   dl="$(mktemp -d)"
   curl -sSfL -o "$dl/gitleaks.tgz" https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_linux_x64.tar.gz
   echo "551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb  $dl/gitleaks.tgz" | sha256sum -c -
   tar -xzf "$dl/gitleaks.tgz" -C "$dl" gitleaks && install -D -m 755 "$dl/gitleaks" ~/.local/bin/gitleaks

   curl -sSfL -o "$dl/cargo-deny.tgz" https://github.com/EmbarkStudios/cargo-deny/releases/download/0.20.2/cargo-deny-0.20.2-x86_64-unknown-linux-musl.tar.gz
   echo "9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f  $dl/cargo-deny.tgz" | sha256sum -c -
   tar -xzf "$dl/cargo-deny.tgz" -C "$dl" && install -D -m 755 "$dl/cargo-deny-0.20.2-x86_64-unknown-linux-musl/cargo-deny" ~/.cargo/bin/cargo-deny
   rm -r -- "$dl"
   ```

   `~/.local/bin` and `~/.cargo/bin` must be on `PATH` (rustup adds the second). Python 3.11 or newer is needed for the crate-policy check (Ubuntu 24.04 and later ship it).
3. Turn on the pre-commit hook, which scans the staged change for secrets and checks formatting and types when Rust files change:

   ```sh
   git config core.hooksPath scripts/quality/hooks
   ```

4. Run the gate from the repository root:

   ```sh
   scripts/quality/full-gate.sh
   ```

   It prints each step and stops at the first failure. A passing run ends with `RESULT: PASS (15 steps)`. The steps are: pinned tool versions, the gate's own regression tests (`scripts/quality/tests/`; one of them reruns the others with `TMPDIR` inside a git work tree, so a self-test that passes only outside one fails the gate), AI-session guard tests, `cargo fmt --check`, build, clippy with warnings as errors (a second pass covers `rikurid`'s test-only `crash-injection` feature), unit, contract and property tests (run by `scripts/quality/no-temp-residue.sh` with a fresh, private `TMPDIR` that must still be empty afterwards, so a test that leaves scratch files behind fails the gate; the smoke test and the crash matrix below run through it too, with their daemon homes in that `TMPDIR`, and the macOS job runs its tests and crash matrix the same way), the smoke test (`scripts/quality/smoke.sh`, T00.10: the real `rikurid` and `rikuri` on a scratch home, checking that a task's title shows in `state.show` and never in the ledger, that health is healthy, and that the task survives a restart; it needs `python3`), the crash matrix (W1: T00.07 stops a `crash-injection` build of `rikurid` at each Stage 00 crash point of each consequential command, kills it with SIGKILL, restarts it and retries with the same key, expecting one effect and a clean consistency replay; T00.08 proves the check fails with idempotency off; T00.12 checks IDs and links survive; built in its own target directory, `target/crash-injection`, so `target/debug/rikurid` stays the production build), `cargo deny` (advisories, licenses, sources), gitleaks over the checked-out history including merge commits (findings shown with values redacted), the debt ratchet (skipped tests and lint suppressions in `.rs` files, TODO markers in code and config; an attribute counts however it is wrapped or spelled, text in comments and strings does not, and attributes a macro generates are not seen), the Module Contract check, the crate policy (every workspace member Cargo lists, wherever it lives, opts into the workspace lints; every local crate Cargo builds is a member; and the common ways to switch lints or tests off are refused in Cargo config, the environment and tracked member sources: lint-weakening compiler flags, an alias for a command the gate runs, a compiler replacement or wrapper, `[env]` settings for clippy or rustc, a `rustc-env` line that sets `CLIPPY_*` or `RUSTC_BOOTSTRAP`, a test runner), and the Scrap Sweep. The contract check and crate policy ask Cargo for the member list, so the workspace must load. The sweep fails on tracked files that the repository's `.gitignore` files exclude (force-added). It lists untracked files and stashes without failing; each needs a disposition before a change is closed out.

   Run the gate without a compiler wrapper such as sccache: the crate policy refuses `RUSTC_WRAPPER` and its relatives, since a wrapper can switch lints off.

   The gate is a tripwire for accidental or careless weakening, not a defence against deliberate subversion by someone with commit access; review and branch protection cover that. Known gaps are listed in the [Build Record](docs/build-records/2026-10-05-s00-gate-review-fixes-2.md#limitations-and-follow-ups).

The macOS job in CI builds and tests the same workspace, and runs the crash matrix (W1; SQLite recovery after SIGKILL is platform-neutral core), on every merge to `main`, on the owner's Mac registered as a self-hosted runner (below). Every crate stays platform-neutral; Ubuntu remains the only full execution and security reference.

## macOS runner

The `macOS core` CI job runs on the owner's Mac instead of GitHub's billed macOS machines (owner decision 2026-10-06). It is not a required check, so pull requests never wait for it; it runs after each merge to `main`, and a red run stops the line.

**Trust boundary.** A self-hosted runner executes whatever a workflow sends it. This job runs after merges to `main`, but also on manual dispatch, which runs the chosen branch's code, merged or not; and anyone with write access to the repository (the owner and the agent account `hchengit`, which AI sessions use) can dispatch it or push a branch whose workflow targets the runner. So the runner gets its own unprivileged macOS user, never the owner's.

Setup (about 15 minutes, once):

1. In System Settings → Users & Groups, add a **Standard** (not Administrator) user, for example `rikuri-ci` (the runner user below). Log in as that user for the remaining steps.
2. Install Rust for that user with rustup (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`), then open a new terminal so `~/.cargo/bin` is on `PATH`. The pinned toolchain in `rust-toolchain.toml` installs itself on the first run.
3. Open the repository's **Settings → Actions → Runners → New self-hosted runner**, choose macOS and your Mac's architecture, and run the download and `./config.sh` commands GitHub shows, in that user's home directory. Accept the default labels (`self-hosted`, `macOS`, and the architecture); the workflow selects `[self-hosted, macOS]`.
4. Install and start it as a service: `./svc.sh install && ./svc.sh start`. On macOS this is a launch agent, so it runs while the runner user is logged in; switching back to your own account (fast user switching) keeps it running. After a restart, log that user in again.

When the Mac is asleep, offline, or the runner user is logged out, the job waits as **Queued** on the commit, and GitHub fails it after 24 hours, so a missed run shows up rather than passing silently. To retire the runner, remove it under Settings → Actions → Runners and change `runs-on` back to `macos-15`.

The Rust toolchain stays installed for the runner user: the job's cache step uses `cache-bin: false`, because on a machine that keeps its files the cache action's cleanup otherwise deletes `rustup` from `~/.cargo/bin` and leaves `cargo`, `rustc` and the other proxy links pointing at nothing (it did on 2026-10-06). If a run fails with "rustup is not installed for the runner user", reinstall Rust for that user (step 2).

## Offline dependency checks

The default full gate and CI keep `cargo deny --locked check`. An admitted offline runner may set both `RIKURI_OFFLINE_CACHE_MANIFEST` (absolute JSON receipt path) and `RIKURI_OFFLINE_CACHE_SHA256` (a separately trusted receipt SHA256), plus an explicit absolute `CARGO_HOME`. The dependency step verifies the receipt before running `cargo deny --locked --offline check`; there is no online fallback. All advisory, license, ban, source and yank checks remain enabled.

A trusted preparer fetches locked crates and sparse index data into an empty dedicated Cargo home from `https://index.crates.io/` and `https://static.crates.io/crates`, and the advisory checkout from `https://github.com/RustSec/advisory-db`. Use no user credentials or Cargo/Git configuration. Record actual successful fetch times in UTC seconds, not sealing/import time. Never renew timestamps without fetching. Pin the receipt from the trusted runner, outside the cache; mount input trees read-only during checks. Receipt integrity is relative to that runner, not a signed upstream attestation or protection against a malicious shell owner.

Receipt schema version1 contains `schema_version`, `lock_sha256`, `policy_sha256`, `advisory` (`origin`, exact `commit`, `fetched_at`), `registry` (`origin`, `fetched_at`), and `files` (relative path to `{sha256, bytes}`). The fixed pinned-tool cache trees are `registry/index/index.crates.io-1949cf8c6b5b557f`, `registry/cache/index.crates.io-1949cf8c6b5b557f`, and `advisory-dbs/advisory-db-3157b0e258782691`. Inventory every regular file, including advisory Git metadata and sparse index metadata; omit extracted crate sources and locks outside these trees. Retain the real FETCH_HEAD timestamp when importing.

The verifier binds the receipt to Cargo.lock and deny.toml, checks exact inventory and checksums, checkout commit, every locked archive and index record, fixed origins, and both fetch ages. Missing, stale (24 hours or older), future-dated, extra, altered or unsafe inputs fail closed before cargo-deny. Cargo-deny independently enforces `maximum-db-staleness = "P1D"`. Refresh both inputs before retrying; no scheduled job or 24-hour test run is implied. A local offline pass uses those snapshots and does not establish current online/CI, merge or stage readiness.
