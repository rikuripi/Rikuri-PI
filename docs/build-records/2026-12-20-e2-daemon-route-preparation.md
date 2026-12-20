# Build Record — E2 daemon-route run preparation (Pi → `rikurid-e2-fixture`)

| Field | Value |
| --- | --- |
| Change | Point the contained Pi probe at the real `rikurid` fixture endpoint instead of the controller's Python broker, and prepare one manual hosted run |
| Date | 2026-12-20 |
| Author / agent session | Claude Code, project thread "Close out Stage 00 owner decisions" |
| Branch / base | `claude/project-thread-wy8ll0` / `0c4dba0` |
| Stage Gate | Foundation-0 Stage 00, S00.12 / E2 follow-up |
| Related | [ADR 0016](../architecture/adr/0016-e2-pi-inside-envelope.md) acceptance table row "Pi holds no provider key; model calls only through a `rikurid`-owned endpoint"; [fixture record](2026-12-04-e2-daemon-fixture-preparation.md); [standalone run](2026-12-03-e2-pi-standalone-run.md) |
| Status | IN PROGRESS |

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

## 3. Debug

## 4. Verify

## 5. Close Out
