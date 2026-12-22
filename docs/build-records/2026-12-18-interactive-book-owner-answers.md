# Build Record — interactive book note: owner's answers of 2026-12-18

| Field | Value |
| --- | --- |
| Change | Update `doc/research/interactive-book/README.md` and the matching parking-lot row with the owner's answers; this record |
| Date | 2026-12-18 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/interactive-book-owner-answers` (worktree `/home/hermes/wt/interactive-book-answers`) |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | PRD STUDIO-009; Writer IDE Spec WIDE-006, WIDE-008, WIDE-010, WIDE-011; follows [the first note's record](2026-12-17-interactive-book-design-note.md) |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The design note records what the owner decided on 2026-12-18, so the Stage 2 owner reads one current document.
2. **Scope:** Documentation only, **routine** tier: the note, one parking-lot row and this record. No PRD, Architecture, Writer spec, ADR, Stage Plan or gate change; candidate amendments stay listed in note §14. Not included: code, a Lean installation, any dependency.
3. **Done when:** relative links and anchors in the changed files resolve, `git diff --check` is clean, the note's decisions match the owner's words below, and `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-18, Hermes chat. Answers: fiction author-led, business and PR may be AI-authored once requirements are known, non-fiction and textbooks collaborative or AI-authored; both build profiles; MathML as recommended; a separate context is enough for the verifier when the writer has one model; clocks and merge via sync ID or content check; signed books; AI images allowed when the idea is human, with C2PA evaluated later; a named approver ("I think so"); equations confirmed by the writer. Then "Approve and apply." after a first attempt was blocked for lack of an answer; that attempt changed nothing.
5. **Limits:** one task; at most two repair cycles; no verifier pass (documentation only, routine tier).

## 2. Build

Plan text checked first: Writer IDE Spec §6 (creative mode forbids manuscript composition; business mode allows declared AI drafting; marketing is a later pack) and §8. Result: decision 6 fits creative and business mode, and adds a third case, informational works, that the Writer spec does not yet name. The note lists this as a candidate amendment and does not edit the spec.

New material in the note: authorship modes (§2a); the named approver; image provenance wording; equation entry with confirmation; clock-free merge with conflict copies; signing and receipts; a formal-proof tier using Lean (§9). The Lean paragraph rests on one source, the Mathlib documentation pages for Abel–Ruffini (read 2026-12-18); it claims only what those pages show, and states that statement-to-prose fidelity is not checked by Lean.

## 3. Debug

N/A (no defect).

## 4. Verify

Link and anchor check over the changed files and `git diff --check`, run locally; results in the PR. No new probe was run this task. The note's §13 table is unchanged and still lists what is proven and what is not.

## 5. Close Out

Documentation updated in the same change: parking lot. Traceability and Stage Gate Record: not applicable. Scrap sweep: no temporary files in the repository; the patch script lives under the agent's scratch directory outside it.
