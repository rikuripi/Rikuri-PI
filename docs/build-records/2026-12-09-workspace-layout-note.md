# Build Record — workspace visibility bar, layout picker and automatic tiling (design note)

| Field | Value |
| --- | --- |
| Change | Parking-lot entry and design note for a show/hide icon bar, a visual layout picker with side-panel layouts, and automatic tiling with a default layout |
| Date | 2026-12-09 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/workspace-layout-note` |
| Base | `88f87319b7e8f01a68c7f12f29aa36cc64455669` |
| Stage Gate | None. Not Foundation-0 work |
| Related requirement | PRD §7.9, UI-002, UI-005, UI-014, UI-015; Architecture §28; Master Build Sequence Stage 2 items 1–3, 10, 15 |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The owner's workspace-layout ideas are recorded, with a fixed point to revisit and adjust them before Stage 2 starts.
2. **Scope:** Documentation only, routine tier: `docs/PARKING_LOT.md` (one row), `doc/research/workspace-layout/README.md` (new) and this record. Not included: changes to the PRD, Architecture, Master Build Sequence, Stage Plan or any gate.
3. **Done when:** The note and the row exist and their links and anchors resolve, `git diff --check` is clean, and `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-09: "We can have it as design note. Make sure we can revisit it before start of stage 2 and make any adjustment if needed." The owner chose a design note over a PRD amendment. Branch, commit, push, PR and merge under AGENTS.md §6 if routine and CI is green.
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Build

- **Plan check first:** the PRD and Architecture were searched for windowing, tiling and layout text. Covered already: freeform windows, equal grids, two named presets, resizing after tiling, saved layouts, conversational control and the Home launcher row. Not covered: a show/hide bar, a visual picker, side-panel layouts, automatic tiling and a default layout. The note records only these gaps.
- **Revisit point:** the parking lot's own rule already requires reviewing the lot when the Master Build Sequence is reordered from Foundation evidence (Stage Plan S05.10), before post-Foundation stages are re-estimated. That review comes before Stage 2. The row and the note both name this point, and the note's §7 gives the checklist for it. No control or sequence document was changed to add the reminder.

## 3. Debug

N/A.

## 4. Verify

Documentation-only: link and anchor check, `git diff --check`, and CI `Full gate (Ubuntu)`. Results are on the PR.

## 5. Close-out

Filled in on the PR: CI link, merge state.
