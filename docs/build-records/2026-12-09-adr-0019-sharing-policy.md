# Build Record — ADR 0018 accepted; sharing-policy ADR 0019 drafted

| Field | Value |
| --- | --- |
| Change | ADR 0018 status set to Accepted for its boundary rules; new proposed ADR 0019 (sharing policy and collaboration paths); starter-pack queue row |
| Date | 2026-12-09 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/adr-0019-sharing-policy` |
| Stage Gate | None |
| Related ADR / requirement | ADR 0017, 0018; PRD KNOW-013, COLLAB-001–006, SEC-020, SEC-023; Architecture §38.6 |
| Status | COMPLETE when the PR merges. ADR 0019 accepted by the owner 2026-12-09 |

## 1. Plan — Task Contract

1. **Outcome:** The owner's acceptance of ADR 0018's rules is recorded, and a draft sharing policy exists for review.
2. **Scope:** Documentation only, routine tier: ADR 0018 status lines, ADR 0019, starter-pack row, this record. Not included: code, schema, Stage Plan changes, a connector or any dependency, a decision on live Google Docs access.
3. **Done when:** links resolve, `git diff --check` clean, `Full gate (Ubuntu)` green.
4. **Authority:** Owner, 2026-12-09, Hermes chat: "Yes, I accept ADR0018's rules. Cont. next." Earlier same day: Google Docs and Word first, then Git; default trust profile Selective; people who do not run Rikuri in scope; collaborator's agent holds its own narrower grant. The agent merged PR #71 under AGENTS.md §6 (routine, green) after the owner accepted ADR 0018; The owner then accepted ADR 0019 (roles and switches, collection/preview model, DOCX-first Google Docs, export stays in Stage 2), and the agent merged under §6 with CI green.
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Build

ADR 0019 proposes: collections as the shareable unit with derived grants; Selective, Open and Closed profiles; Viewer, Suggester, Editor and Admin roles with three default-off switches; a mandatory preview with closure warnings; narrower-only agent grants; honest revocation; collaboration paths in the owner's order (DOCX exchange, then Git, then node to node). Google Docs starts as DOCX exchange. A live Google connector is left as a separate decision. No Foundation-0 scope is added.

## 3. Debug

N/A.

## 4. Verify

Links checked and `git diff --check` clean; CI on the PR. Nothing in ADR 0019 is claimed as proven; DOCX and Google Docs round-trip fidelity is untested.
