# Build Record — remaining open items decided (decisions 23 to 28)

| Field | Value |
| --- | --- |
| Change | Record decisions 23 to 28 in `doc/research/interactive-book/README.md`, `doc/research/signing-and-identity/README.md` and the parking-lot row; this record |
| Date | 2026-12-18 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/open-items-decisions` (worktree `/home/hermes/wt/open-items-decisions`) |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | PRD STUDIO-009; follows [the signing-decisions record](2026-12-18-signing-decisions.md) |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The notes show the owner's choices for the remaining open items, each with a later, stricter option.
2. **Scope:** Documentation only, **routine** tier. No PRD, Architecture, Writer spec, ADR, Stage Plan or gate change; no code or dependency. The Writer spec amendment stays unapproved.
3. **Done when:** links and anchors resolve, `git diff --check` is clean, the decisions match the owner's words, `Full gate (Ubuntu)` is green.
4. **Authority:** Owner, 2026-12-18, Hermes chat: asked for a recommendation "easier to use at first, then options for stricter", then "Ok, yes record these." The six recommendations are the ones the owner accepted.
5. **Limits:** one task; at most two repair cycles; no verifier pass (routine tier).

## 2. Build

Decisions 23 to 28 added. §15 now says no owner decision is waiting, and lists the proof still owed (untested items) so the note does not suggest anything is finished. Nothing was tested in this task.

## 3. Debug

N/A.

## 4. Verify

Link and anchor check and `git diff --check` run locally; CI runs the full gate.

## 5. Close Out

Documentation updated in the same change: parking lot. Scrap sweep: no temporary files in the repository.
