# Build Record — Writer IDE Spec amendment (December 18 direction), for owner review

| Field | Value |
| --- | --- |
| Change | Add Writer IDE Spec §12 and WIDE-013, amend WIDE-006 and §6; one placement paragraph in the Master Build Sequence; update three references to the WIDE count and the acceptance-case list; note §14 pointer |
| Date | 2026-12-18 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/writer-spec-amendment-dec18` (worktree `/home/hermes/wt/writer-spec-amendment`) |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | PRD STUDIO-009/010; WIDE-006, WIDE-008, WIDE-010, WIDE-011, new WIDE-013; follows [the open-items record](2026-12-18-open-items-decisions.md) |
| Status | **WAITING FOR OWNER MERGE.** The agent does not merge it: it changes requirements and the delivery sequence, which the owner decides (AGENTS.md "The owner decides") |

## 1. Plan — Task Contract

1. **Outcome:** The owner can review, as one diff, the Writer spec amendment that the research notes proposed and the owner asked to have drafted.
2. **Scope:** Documentation only. Edited: Writer IDE Spec (WIDE-006 row, new WIDE-013 row, §6 sentence, new §12), Master Build Sequence (one dated paragraph), PRD (one count, WIDE-001–012 to 001–013), `doc/README.md` (same count), Test Strategy (one sentence listing A16–A23), interactive-book note (§14 pointer). **Not** edited: PRD requirement text and STUDIO-009, Stage Plan, Architecture, ADRs, gates, Stage 2 gate text.
3. **Done when:** relative links and anchors resolve, `git diff --check` is clean, §12 matches the recorded decisions 6 to 28, and `Full gate (Ubuntu)` is green. Merge is the owner's.
4. **Authority:** Owner, 2026-12-18: accepted the eight business-drafting points and the other decisions (notes §2) and answered "Yes" to drafting the amendment as a pull request for review.
5. **Limits:** one task; at most two repair cycles; no verifier pass requested (documentation), but the owner's review is the acceptance step.

## 2. Build

Read first: Writer spec §2, §6–§11, the Dec 13 clarification pattern (spec §11, build-sequence paragraph, PRD paragraph), AGENTS.md owner-approval rules, the Stage 8 and Sept 30 resequencing text.

What the amendment does, so the review is quick:

- **Keeps** the creative-mode rule unchanged: no agent-written manuscript for fiction.
- **Adds** per-work authorship modes, the two title-page lines and the named approver, CRediT contributor roles for research papers, the narrow business-drafting rules, and WIDE-013 (interactive book output, verification gate, signed manifest).
- **Moves** narrow business drafting and informational-work modes from "business pack Stage 8" to Stage 2 after S2.C4; marketing campaigns stay in Stage 8. This is the one sequencing change and is the item most worth the owner's attention. It says no Stage 2 gate changes and that Stage 2 re-estimation must include it.
- **Adds** acceptance cases A16 to A23, all "not yet proven".

Deliberately left for later, and listed in the PR: the PRD STUDIO-009 line, a Test Strategy section for the research note's H1 to H15, the Stage Plan row for Stage 2.

## 3. Debug

N/A.

## 4. Verify

Link and anchor check on changed files, `git diff --check`, and CI's full gate. No probe. The claims in §12 about what was tested (Chromium only, mock AI) restate the research notes and add none.

## 5. Close Out

Documentation updated in the same change: counts in PRD and `doc/README.md`, Test Strategy pointer. Scrap sweep: no temporary files in the repository. Next step is the owner's review and merge; if the owner rejects part of §12, the matching decision rows in the interactive-book note need to be revisited.
