# Build Record — design note: interactive books and stories

| Field | Value |
| --- | --- |
| Change | Design note `doc/research/interactive-book/README.md`, one parking-lot row and this record |
| Date | 2026-12-17 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/interactive-book-design` (worktree `/home/hermes/wt/interactive-book-design`) |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | PRD STUDIO-009; Writer IDE Spec WIDE-006, WIDE-008, WIDE-010, WIDE-011; ADR 0017; ADR 0019 |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** Record the owner's direction that Rikuri-PI publishes books and stories as self-contained interactive HTML (with notes, flashcards, lookups and optional AI built into the file), with the owner's five decisions of 2026-12-17 and a verification workflow for figures, data and facts, so the Stage 2 owner can plan it.
2. **Scope:** Documentation only, **routine** tier: the note, one parking-lot row and this record. No PRD, Architecture, Writer spec, ADR, Stage Plan, sequence or gate change. The note lists candidate amendments and seven open points for the owner. Not included: any code, any prototype file in the repository, any dependency.
3. **Done when:** relative links and anchors in the changed files resolve, `git diff --check` is clean, every probe result in the note is real output from this session, and `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-17, Hermes chat: decisions 1–5 as listed in §2 of the note, then "Yes, start." Network: public documentation reads (distill.pub, w3.org, caniuse and MDN through search). Git: branch, commit, push and the task's own PR.
5. **Limits:** one task; at most two repair cycles; no verifier pass (documentation only, routine tier).

## 2. Build

Plan text checked first: Writer IDE Spec §§2, 5, 7, 9, 11; Writer architecture Part III; PRD STUDIO-001–010; Architecture §35, §36, §38.1; ADR 0019; the conversation-export, DOCX-exchange and browser-and-remote-clients notes.

Two findings change what the note may assume:

- **WIDE-006** says creative agents advise and teach rather than compose the manuscript. The owner's wish to have Rikuri generate stories and textbooks may conflict with it. The note does not decide this; it is open point 1.
- The conversation-export note already allows live widget HTML (a sandboxed frame). Decision 1 (declarative figures only) is stricter and applies to books, not to that experiment.

## 3. Debug

N/A (no defect).

## 4. Verify

Probes run in the session (Chromium on a Linux server, scripted), results in note §13: shared `file://` storage, CSP `connect-src 'none'` blocking `fetch` with a passing control, Pandoc 3.14 MathML rendering, File System Access function presence, lookups reachable with CORS, and the prototype's flows against a mock AI server. Not proven and listed as such: other browsers, phones, real touch, screen readers, CJK and RTL text, a real model, actually writing through the File System Access API.

A finding during the probes was fixed in the **prototype** (outside the repository): the API key was stored in `localStorage`, readable by other local HTML files. It is now kept in `sessionStorage` unless the reader opts in. Verified by script: no key in `localStorage` by default; present after opt-in and reload.

Sources read: Distill hiatus note (2021-07-02) and EPUB 3.3 for the quoted sentences; caniuse and MDN through web search for browser support.

Documentation checks (links, anchors, `git diff --check`) are recorded in the PR; CI runs the full gate.

## 5. Close Out

Documentation updated in the same change: parking lot. Traceability and Stage Gate Record: not applicable (no promise or gate changed). Scrap sweep: no temporary files in the repository; probe files remain under the agent's scratch directory outside it.
