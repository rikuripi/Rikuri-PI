# Build Record — E2 daemon-route run preparation (Pi → `rikurid-e2-fixture`)

| Field | Value |
| --- | --- |
| Change | Point the contained Pi probe at the real `rikurid` fixture endpoint instead of the controller's Python broker, and prepare one manual hosted run |
| Date | 2026-12-20 |
| Author / agent session | Claude Code, project thread "Close out Stage 00 owner decisions" |
| Branch / base | `claude/e2-daemon-route-1797807811` / `0c4dba0` (first pushed by mistake to the merged `claude/project-thread-wy8ll0`; that PR #90 was closed and later merged with no changes) |
| Stage Gate | Foundation-0 Stage 00, S00.12 / E2 follow-up |
| Related | [ADR 0016](../architecture/adr/0016-e2-pi-inside-envelope.md) acceptance table row "Pi holds no provider key; model calls only through a `rikurid`-owned endpoint"; [fixture record](2026-12-04-e2-daemon-fixture-preparation.md); [standalone run](2026-12-03-e2-pi-standalone-run.md) |
| Status | DONE (preparation); hosted run awaits owner merge and dispatch |

## 1. Plan — Task Contract

1. **Outcome:** One owner-dispatched hosted run can show the exact contained Pi profile getting its three model replies and cancellation acknowledgement from a `rikurid`-built process, closing the walkie-talkie gap in ADR 0016.
2. **Scope:** High-risk experiment preparation. Files: `spikes/e2-pi/daemon_endpoint.py` (new), `spikes/e2-pi/controller.py`, `spikes/e2-pi/test_e2.py` (workflow assertions), `spikes/e2-pi/test_daemon_route.py` (new), `.github/workflows/e2-pi.yml` (manual-only experiment workflow), this record, a Stage 00 progress note. Not included: any change to `rikurid` source, the fixture, the normal daemon or canonical socket; the container profile, image, Pi archive, extension, worker or probe; required CI, the full gate, guard or quality scripts; dispatching the run; E2 acceptance; deleting `broker.py` (its keep/drop is part of the E2 closeout decision).
3. **Done when:** a real test runs the actual feature-built `rikurid-e2-fixture` as UID 65532 through the new endpoint wrapper and completes the tool/result/cancel/ack exchange from a UID 65532 client; a client of any other UID is refused by the kernel before the fixture sees a byte; missing READY/COMPLETE, a refused request or leftover files fail closed; the controller refuses ordinary hosts and the old authorization value; existing `test_e2.py` and `test-wire.mjs` pass; `git diff --check` clean; one `verifier` pass with no open Important finding; `Full gate (Ubuntu)` green on the PR.
4. **Authority:** Owner, 2026-12-20, project chat: "A and A", answering the recommendation "do one more short test run against the real desk, then accept E2 and move the leftover adapter work to Stage 04" and "give Rikuri its own account". This authorizes preparing the run as a PR. **Dispatch is separate:** the run happens only when the owner merges this high-risk PR and dispatches the workflow with the new authorization value. Local: first-party code, the pinned Rust toolchain, `setpriv` as root inside this disposable cloud container. Git: task branch, commits, push, PR. One `verifier` subagent.
5. **Limits:** One task; at most two repair cycles and two review rounds. Hosted job ≤20 minutes on the standard free runner, one attempt, no provider credential, no paid generation. No time or cost budget configured; usage reported at close.

### Design

- **Who serves the socket.** The controller stages the feature-built binary as a root-owned `0555` copy in a fresh root-owned `/run/e2pi-<uuid>/` directory, creates `sock/` there owned by UID/GID 65532 with mode `0700`, and starts the fixture with `sudo -n setpriv --reuid=65532 --regid=65532 --clear-groups --no-new-privs`. The fixture's own checks (owner-only directory owned by its UID; `0600` socket) are unchanged.
- **Why the same UID number as Pi.** Pi runs as 65532 inside the container. A `0600` socket owned by 65532 lets only that UID (and root) connect, so the kernel performs the peer check that the Python broker did with `SO_PEERCRED`, without adding unsafe code or a dependency to `rikurid`. The fixture runs on the host, outside the container's mount, PID and network namespaces; Pi sees only the read-only bind-mounted socket. Sharing a UID number across that boundary is a limit of this fixture, not a production design: the production endpoint belongs to S02/S04 and must authenticate its peer properly.
- **Receipts.** The host requires the fixture's exact `READY` line before creating the container, and its exact `COMPLETE` line (3 model responses, 1 cancellation acknowledgement, 0 refused requests, no kernel opened, no provider call, cleanup verified) and exit 0 after Pi shuts down. The staged directory is removed with `rmdir`, so a leftover socket fails the run.
- **Lifetime.** The fixture serves for at most 45 seconds after `READY`. The standalone job took 11 seconds end to end; if container start and admission overrun, the run fails visibly rather than retrying.

## 2. Build

- `spikes/e2-pi/daemon_endpoint.py`: `DaemonEndpoint`, with the same surface the controller used from `broker.Broker` (`path`, `start`, `close`, `receipts`, `errors`). It refuses a task or run identity the fixture would refuse before staging anything, requires the exact `READY` and `COMPLETE` reports, and removes only what it staged (`rm -f` of its binary copy, `rmdir` of its two directories, so a leftover socket fails cleanup).
- `controller.py`: task identity `S00-12-E2-daemon-route` (the old `S00.12-E2-standalone` contains a `.`, which the fixture refuses); authorization value `execute-reviewed-daemon-route`; requires `E2_FIXTURE_BIN` to be exactly the workflow-built binary under `GITHUB_WORKSPACE`, hashes it before and after the run and records the hash, the route name and the fixture's report in the receipt. The container profile, mounts, worker, probe, extension and Pi archive are unchanged.
- `.github/workflows/e2-pi.yml` (manual-only experiment, not required CI): installs the pinned toolchain, builds the fixture with `--locked`, runs the existing unit tests and the new route tests, then the controller. Timeout 10 → 20 minutes for the uncached build. The old authorization value is gone, so the consumed standalone authority cannot be replayed.
- `broker.py` and its tests stay, unused by the controller. Whether to keep or delete it is part of the E2 closeout the owner decides.

**Protected-path risk note:** the changed workflow is a manual experiment workflow; required CI, the full gate, the guard and the quality scripts are byte-unchanged. No `rikurid` source changes. The owner merges.

## 3. Debug

- Red first: the new tests were committed failing (`167919e`: module missing; old authorization accepted), then made green.
- Test change with reason: `test_e2.py` `WorkflowTests` now expects the new authorization value and a 20-minute timeout, and asserts the old value is absent. The behaviour it protects (manual-only, read-only permissions, owner-only dispatch, no artifact upload) is unchanged.
- The wire-client test first failed to import as UID 65532 would on a runner whose home directory is not traversable; it now imports a world-readable copy of the same file.
- Hand mutants, each detected by a failing test and then restored: running the fixture without dropping to UID 65532 (4 errors); accepting any `COMPLETE` regardless of refused requests (1 failure); a socket directory of `0711` instead of `0700` (4 errors). Targeted, not exhaustive.

## 4. Verify

- **Pass:** `E2_FIXTURE_BIN=… python3 -I -B spikes/e2-pi/test_daemon_route.py -v`, 7 tests, as root in a disposable cloud container (Linux 6.18, Python 3.13, Node 22), fixture built with `cargo build -p rikurid --features e2-fixture --bin rikurid-e2-fixture --locked --target-dir target/e2-fixture` on the pinned 1.98.1 toolchain. Includes Pi's own `wire-client.mjs` reading all four fixture replies as UID 65532, and UID 65533 refused with `EACCES` while the fixture counted no refused request. No ResourceWarning with `-W error::ResourceWarning`. No `/run/e2pi-*` or temp directories left.
- **Pass:** `python3 -I -B spikes/e2-pi/test_e2.py` (15 tests) and `node --test spikes/e2-pi/test-wire.mjs` (2 tests). The route tests fail, not skip, without `E2_FIXTURE_BIN`.
- **Not yet proven:** the hosted path itself: `sudo -n`, `setpriv` and Docker bind-mounting a socket under `/run` on the GitHub runner, Pi reaching the fixture from inside the container, and the 45-second lifetime being enough. Only the owner-dispatched run can show that.
- **Pass:** PR CI `Full gate (Ubuntu)` on `3e40f18` ([job](https://github.com/rikuripi/Rikuri-PI/actions/runs/50692260425/job/156421990827)) and on the owner's update-branch merge `0aa8d70` ([job](https://github.com/rikuripi/Rikuri-PI/actions/runs/50692519799/job/156422801171)). Required CI does not run `spikes/e2-pi` tests, so this is not evidence for the route tests. Local full gate: **Not yet proven** (gitleaks and cargo-deny are not installed in this container; not installed for this task).
- **Verifier round 1: FAIL**, one Important finding: the fail-closed checks named in "Done when" (leftover files, exact READY, COMPLETE framing, lifetime) had no tests; hand mutants M1 (recursive delete of the stage), M4 (any READY accepted), M6 (last of several lines accepted) and M9 (no lifetime timeout) survived. Nits: loose JSON type comparison; COMPLETE could be lost in the buffered reader; an overrunning fixture was not stopped; the hash covered the workspace binary, not the staged copy; branch name wrong in this record.

### Repair 1 (verifier round 1)

- Red: `FakeFixtureFailClosedTests` committed first (`a49ab0d`), 6 errors, all the same missing `lifetime` parameter. With only that parameter added, 3 fail on behaviour (overrun, loose READY types, loose COMPLETE types); the other 3 are regression guards for behaviour the code already had (leftover file, trailing line, well-behaved stand-in). Each first-party stand-in misbehaves one way: READY with `kernel_opened: 0`, COMPLETE with `cleanup_verified: 1`, a trailing second report line, a file planted in the socket directory, a hang past the lifetime, and one well-behaved stand-in. `lifetime` and `grace` became constructor parameters so the hang test takes seconds, not 50.
- Fix: reports compare with exact JSON types; the COMPLETE line is read through the same buffered reader `start()` used; an overrunning fixture is killed (`pkill -KILL` matching only its own staged path) before the refusal; the staged copy's SHA-256 must equal the built binary's. Branch name corrected above.
- **Pass:** 13 route tests, 15 unit tests. Under `-W error::ResourceWarning` the overrun test prints an ignored unclosed-reader warning (the timeout path leaves `stdout` open); it does not fail the run. No processes, `/run/e2pi-*` or temp directories left.
- Mutants re-run, each now killed and restored: M1 (1 failure), M4 (1 failure), M6 (1 failure), M9 (1 failure), loose types (2 failures).
- Not fixed, recorded: an early container failure can be masked by the endpoint's own refusal while it waits out the fixture lifetime (the run still fails); a fifth request after the grant gets `ECONNREFUSED` and is not counted (the extension cannot form one); `broker_receipts` in the PASS receipt is derived from the fixture's COMPLETE report, labelled by its `source` field.

- **Verifier follow-up: PASS**, no open Important finding. It confirmed the red state, re-ran M1, M4, M6, M9, a variant of M9 with `stop()` removed, and the loose-type mutant (all killed), and showed live that `stop()`'s `pkill` killed only this endpoint's process with three near-match decoys left running. Nits for the backlog: the ResourceWarning above; `stop()` reports "privileged staging step refused" if the fixture exits between the timeout and the kill (still fails closed); mutants outside round 1's scope survive (dropping `exact()`'s key-set check, the staged-copy hash check, or narrowing of the `pkill` pattern).
- **Pass:** PR CI `Full gate (Ubuntu)` on `d94a1d8` ([job](https://github.com/rikuripi/Rikuri-PI/actions/runs/50694140614/job/156427917942)).

## 5. Close Out

**DONE** for preparation: route tests, red-first evidence, one verifier round plus its follow-up, and PR CI all pass. Repair cycles used: 1 of 2. Review rounds used: 1 plus its follow-up. High-risk, so the owner merges. Usage: one builder session and one verifier; cost not metered here.

Not done, and not authorized by this task: the hosted run (the owner dispatches it after merging, with `execute-reviewed-daemon-route`), E2/S00.12 acceptance, moving the Rust adapter item to S04.02 in the plan records, and the keep/drop decision on the spike code including `broker.py`.

**Next:** after the owner's run, record its evidence and the E2 acceptance with the S04.02 move the owner chose.
