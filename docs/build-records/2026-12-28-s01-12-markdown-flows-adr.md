# Build Record — S01.12: the decision on the two one-way Markdown flows

| Field | Value |
| --- | --- |
| Change | ADR 0022 proposed: notes go in, pages come out, and neither is merged with the other |
| Date | 2026-12-28 |
| Author / agent session | Claude Code project session "Record how notes flow through Rikuri" |
| Branch | `claude/project-thread-fnqrez` |
| Base | `3dcb12e` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.12. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0022](../architecture/adr/0022-two-one-way-markdown-flows.md) (proposed here); Architecture §20.3, §20.3.1; PRD KNOW-005, KNOW-011 |
| Risk tier | **High-risk** by the "when unsure" rule: documentation only, but it decides how private text and forgetting are treated |
| Status | COMPLETE: accepted by the owner, see §5 |

## 1. Plan — Task Contract

1. **Outcome:** The owner can read in one place how notes enter Rikuri and how its pages leave it, and accept or change that.
2. **Scope:** S01.12, the last missing ADR. The ADR, a dated note at S01.12, the two rows in the ADR Starter Pack, the README of `rikuri-projection`, this record. Not included: any code; building ADR 0022 §4; the status lines of other ADRs; ticking S01.12 or T01.16.
3. **Done when:** each decision in the ADR matches the code on main and names its test; the tests named pass; links and anchors resolve; `git diff --check` is clean; CI is green on the pull request.
4. **Authority:** Stage Plan S01.12 under AGENTS.md §6, "Continuing work". No independent verifier (Engineering Standard, documentation only). **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

**Documents read first** (owner, 2026-12-26), at `3dcb12e`: `AGENTS.md`, `REVIEW.md`, the Stage Plan (Stage 01), the PRD's KNOW-005, Architecture §20.3, Test Strategy §6.3, ADR 0014, 0018, 0020 and 0021 (0018 and 0020: their status), and the records of S01.05 and S01.08.

## 2. What was found

**The code does what was decided**, with one gap. With the built `rikurid` and `rikuri` in a scratch home:

| Step | Result |
| --- | --- |
| A note imported, again, and changed | created 1; unchanged 1; updated 1; the vault's files the same after the import |
| Its page changed by hand, then built | shown as edited; `edits_kept` 1; the page written anew; the list of sources the same |
| The generated folder imported as a vault | **taken: two new notes, one the index** |
| The first note forgotten | `erased: true`, one kept edit forgotten with it; **search still found its words in the imported copy, and the next build wrote them on a new page**; the vault untouched |

The gap was recorded in S01.08 as deferred, "if seen in use". ADR 0022 §4 proposes to close it, as a task of its own.

**ADR status**, for the Stage 01 exit decision, which wants them accepted:

| ADR | Its status line | What the history says |
| --- | --- | --- |
| 0017, 0018, 0020 | Accepted | Nothing is owed. For 0018 that is the boundary; the backend is E7's (S01.16) |
| 0014 | Proposed | "The owner merging the pull request that adds it accepts it": #128, merged 2026-12-25. Changed since by #129, #130, #131 and #134, all merged |
| 0021 | Proposed | The same terms for each section: #114, #116, #118, #119, #120, all merged 2026-12-24 |
| 0022 | Proposed | The owner's to accept |

So 0014 and 0021 were accepted on their own terms and never say so. Their status lines are left alone here and are to be brought up to date with that of 0022, once the owner has decided on it.

## 3. Verify

Run in this cloud container, which has no live node.

- `rikuri-projection` and `rikuri-import`: all pass (66 and 21 tests). `projection_service` 35, `import_service` 17, `forget_everywhere` 3, `t00_09_cli_matches_in_process` 11: all pass. Of the tests the ADR names, only the two of `backup_service` are outside these, and they pass too.
- Every test the ADR names exists in the tree.
- Links and anchors of the changed files, and `git diff --check`: see the final state.
- The full gate runs in CI on the pull request (AGENTS.md §5, documentation only).

## 4. Close Out

- **Outcome:** ADR 0022 is proposed.
- **Final state:** the two `backup_service` tests pass; 59 relative links and anchors in the changed files resolve; `git diff --check` is clean. CI is on the pull request.
- **Safety:** no code, permission or data changed; no live node, no new package. To undo, revert the merge.
- **Artifacts:** the scratch home and its script are removed.
- **Next:** after the owner's decision: the status lines of ADR 0014, 0021 and 0022, and S01.12 ticked; then ADR 0022 §4 if accepted. S01.09 waits for the owner's questions.

## 5. Acceptance (2026-12-28)

The owner merged #142, told that merging accepts ADR 0022 with section 4. Recorded after that, in a pull request of its own (routine: it records decisions already made and changes no rule):

- The status lines of ADR 0014, 0021 and 0022, and their rows and that of ADR 0020 in the ADR Starter Pack. The merges are named from GitHub: 128 to 131 and 134 for ADR 0014; 114, 116, 118, 119 and 120 for ADR 0021; all by the owner's account.
- S01.12 ticked: every ADR it names is accepted. This closes no gate; the Stage 01 exit decision needs more than its ADRs.
- Checked: links and anchors, `git diff --check`; CI on the pull request.
- **Next:** ADR 0022 §4, a task of its own.
