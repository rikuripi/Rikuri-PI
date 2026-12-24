# Build Record — Stage 00 wrap-up: evidence reconciliation and owner demo

| Field | Value |
| --- | --- |
| Change | Stage 00 evidence matched to the gate board, gate record and closure checklist; owner demo script `scripts/demo/stage-00.sh`; stale status text corrected |
| Date | 2026-12-22 |
| Author / agent session | Claude Code, project thread "Wrap up Stage 00" |
| Branch / base | `claude/project-thread-2yemoh` / `0b503d0` |
| Stage Gate | Foundation-0 Stage 00 (stays open); Bootstrap gate row |
| Related | [Stage 00 gate record](../stage-gates/foundation0/00-bootstrap-kernel.md); [closure checklist](2026-12-10-s00-13-runbook-and-stage-00-closure.md#3-stage-00-closure-checklist-state-at-2026-12-10) rows 5, 6, 7 |
| Status | DONE — merged by the owner in PR #98 (`86a10b9`), 2026-12-22; macOS follow-up below |

## 1. Plan — Task Contract

1. **Outcome:** The owner can see at a glance what Stage 00 has proved and what is left, and can watch the stage demo with one command.
2. **Scope:** Closure rows 5 (Bootstrap row), 6 (evidence boxes) and 7 (demo script). Files: the Stage Plan's Stage 00 ticks and Bootstrap row, the Stage 00 gate record, the closure checklist, `README.md` status text, threat model §6, four finished Build Records' status lines, the ledger and domain Module Contract boxes, a pause warning in the S00.13 runbook (the last two records, the domain box and the warning were added after review), `scripts/demo/stage-00.sh`, this record. Tier: **high-risk** by the "when unsure" rule, because it marks a gate COMPLETE on the live board; the owner merges. Not included: S00.13, closing Stage 00, issuing the receipt, any change to product code, tests, CI, the guard or the quality scripts, the flaky guard test, deleting anything, Stage 01.
3. **Done when:** every ticked box points at evidence that exists; every box without evidence stays unticked and says what is missing; the demo passes through the real `rikurid` and `rikuri`, fails when the state is lost or the broken change is accepted, and leaves nothing behind; links and anchors resolve; `git diff --check` is clean; the full gate passes; one verifier pass has no open Important finding.
4. **Authority:** Owner, 2026-12-22, decision card: "Wrap up Stage 00 and start Stage 01" (Stage 00 paperwork and demo; Stage 00 stays open). Own branch, commits, push and pull request. No new dependency.
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

## 2. Build

- **Bootstrap gate row: COMPLETE.** T00.01, T00.02 and T00.03 were proved on October 5–7; only the row was missing.
- **Stage Plan ticks:** S00.01–S00.12 and T00.01–T00.12, each already recorded as done in the gate record. S00.13 stays open.
- **Unticked: "macOS core suite green".** It was ticked for October commits. The last green macOS run on `main` is [49153428582](https://github.com/rikuripi/Rikuri-PI/actions/runs/49153428582) at `a5a24ec` (December 13). PR #87 and #88 changed the kernel and its dependencies on December 20, and no macOS job has finished on a later commit.
- **Demo:** one scratch directory under `/tmp`, removed on exit. Part 1 creates a task, kills `rikurid` with SIGKILL, restarts it and compares the whole `state show` output. Part 2 plants a test in a scratch clone, sees it pass, breaks it and sees `cargo test` refuse it. Part 2 is the gate's test step limited to one file, not a CI run; the script links the October 6 CI drill for that.

### Left for Stage 00 exit

| Item | Waits for |
| --- | --- |
| S00.13 result, and the threat-model rows that depend on it | An OpenShell release with the fixes, a `.deb` and the Podman driver |
| ~~Current macOS core suite~~ | Done 2026-12-23, see Verify |
| ~~Demo and receipt~~ | Done 2026-12-23, see Verify |
| Flaky guard test (closure row 8) | Owner: a control change that starts in rikurinode's shared copy |
| Merged branches and E2 spike code | Owner: keep or delete |
| Small `rikuri-domain` follow-ups still listed in the gate record (first seen October 6) | A later `rikuri-domain` change; none blocks the stage |
| Closing the stage | Owner |

## 3. Debug

N/A.

## 4. Verify

- Demo, unchanged: `DEMO PASS`, exit 0, 8.8 s with a warm build; no `/tmp/rikuri-demo.*` left.
- Demo, broken on purpose in a scratch copy: with the home deleted between the kill and the restart it exits 1; with the "broken" test made correct it exits 1.
- Full gate at `321a303`: `RESULT: PASS (15 steps)`, exit 0, in the session container; CI [run 51143768978](https://github.com/rikuripi/Rikuri-PI/actions/runs/51143768978) success on the same commit.
- Verifier, one pass at `321a303`: **PASS**, no Important finding, five nits and three smaller ones. It checked 24 cited runs against GitHub and broke the demo six ways; each exited 1 with the right message. Not proven by it: the demo on macOS (read only), `shellcheck` (not installed), and the OpenShell advisory details.
- Nits fixed afterwards, documentation only: runbook pause warning, macOS queue wording, caveats on S00.12 and T00.12, two stale record statuses, two contract boxes, the `smoke.sh` line. Links, anchors and `git diff --check` rerun; CI runs the full gate on the new head.

- Added 2026-12-22 on the owner's "Ok": the [E2 daemon fixture record](2026-12-04-e2-daemon-fixture-preparation.md#owner-decision-2026-12-22) is closed with its mutation gap noted. Documentation only.
- Follow-up, 2026-12-23 (**routine**: one evidence box from an observed CI run, documentation only): the Mac is back online and the macOS job is green on `main` at `c4463bc`, [run 51373261717](https://github.com/rikuripi/Rikuri-PI/actions/runs/51373261717), crash matrix included (9 passed). The demo was rerun at the same commit, after the first Stage 01 merges: `DEMO PASS`, exit 0.
- Follow-up, 2026-12-23 (**routine**: documentation only, from the owner's own demo output and observed CI runs): demo box ticked, interim receipt issued with the verdict NOT COMPLETE. [Owner's output](evidence/2026-12-23-stage-00-demo/output.txt), copied from the project chat without the shell prompt.

## 5. Close Out

- Task artifacts: the demo and the verifier each removed their scratch directories. No worktree was created.
- Revert: revert the merge commit; nothing outside documentation and `scripts/demo/` changes.
