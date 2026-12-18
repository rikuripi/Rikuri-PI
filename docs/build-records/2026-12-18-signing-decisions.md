# Build Record — release-1 signing decisions recorded

| Field | Value |
| --- | --- |
| Change | Record the owner's release-1 signing answers in `doc/research/signing-and-identity/README.md`, `doc/research/interactive-book/README.md` and the parking-lot row; this record |
| Date | 2026-12-18 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/signing-decisions` (worktree `/home/hermes/wt/signing-decisions`) |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | PRD STUDIO-009; follows [the signing-note record](2026-12-18-signing-identity-and-research-papers.md) |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The notes show what the owner decided on signing for release 1.
2. **Scope:** Documentation only, **routine** tier: the two notes, one parking-lot row, this record. No PRD, Architecture, Writer spec, ADR, Stage Plan or gate change; no code or dependency.
3. **Done when:** links and anchors resolve, `git diff --check` is clean, the recorded decisions match the owner's words, and `Full gate (Ubuntu)` is green.
4. **Authority:** Owner, 2026-12-18, Hermes chat: self-asserted name plus pinned key; opt-in log; OpenSSH-format as recommended; user-held backup key; timestamps as recommended (a stated limit). Then "Yes, record."
5. **Limits:** one task; at most two repair cycles; no verifier pass (routine tier).

## 2. Build

Decisions 18 to 22 added to the interactive-book table; the signing note's §7 now lists what is decided and what remains open. PGP is recorded as "not first choice", from general knowledge and not tested here, and the note says so. The node is recorded as optional; this matches the earlier text that a local key file serves users without one.

## 3. Debug

N/A.

## 4. Verify

Link and anchor check and `git diff --check`, run locally; CI runs the full gate. No new probe.

## 5. Close Out

Documentation updated in the same change: parking lot. Scrap sweep: no temporary files in the repository.
