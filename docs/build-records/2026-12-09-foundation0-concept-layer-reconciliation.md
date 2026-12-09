# Build Record — Foundation-0 reconciliation for the concept layer and retrieval index

| Field | Value |
| --- | --- |
| Change | Stage Plan, PRD and Architecture §38.6 updated to match [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) (accepted) and the E7 experiment from [ADR 0018](../architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) |
| Date | 2026-12-09 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/reconcile-concept-layer-foundation0` (stacked on `docs/knowledge-adrs-concept-layer-vector-index`, PR #69) |
| Stage Gate | None. Changes Stage 01 scope; no gate is marked |
| Related ADR / requirement | ADR 0017, ADR 0018; new KNOW-012, KNOW-013 |
| Status | COMPLETE when the PR merges, after PR #69 |

## 1. Plan — Task Contract

1. **Outcome:** The plan documents say what the owner decided: the concept layer, spaces and inert grants are Stage 01 work, the retrieval backend is chosen by a registered experiment, and the multi-node direction is recorded.
2. **Scope:** Documentation only, routine tier. Edits: Stage Plan v2.1 (S01.07, S01.12, new S01.14–S01.16, new T01.17–T01.20, exit decision, E7), PRD §9.3 (KNOW-012, KNOW-013 and the requirements index), Architecture §38.6 (one clarification paragraph). Not included: any code or schema; rewriting §38.6; the sharing-policy ADR; time estimates; running E7.
3. **Done when:** links resolve, `git diff --check` is clean, `Full gate (Ubuntu)` green. Existing IDs are unchanged and the new IDs are unused elsewhere.
4. **Authority:** Owner, 2026-12-09, Hermes chat: concept layer in Foundation-0; ADR 0017 accepted; grants built now but inert; multi-node collaboration at Stage 6; 5-day experiment approved; "go to the next task". The Stage Plan's document-control rule asks for an ADR plus matching tests when a baseline changes; ADR 0017 is that ADR and T01.17–T01.20 are the tests.
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Build

- Stage Plan: S01.14 concept layer, S01.15 inert grants, S01.16 E7 spike and contract suite; S01.07 states the scope and ADR 0018 rules; S01.12 carries a numbering note (0007 is now RIEMS, the FTS5/`VectorIndex` ADR is 0018). Tests T01.17–T01.20 mirror the follow-up tests in the ADRs. E6 already existed, and E5 is the envelope spike, so the retrieval experiment is **E7**, placed before E6 in the register to stay with Stage 01.
- Stage 01 exit decision adds E7 and ADRs 0017 and 0018 accepted.
- **Open and visible:** Stage 01's eight-week estimate is unchanged here. The added scope is real work; the stage's own reforecast rule (70% of time with gates at risk) applies and the owner should consider re-estimating when Stage 01 starts.
- ADR 0018's backend rules are still not owner-accepted, yet the exit decision requires ADR 0018 accepted; the owner decides that before Stage 01 closes.

## 3. Debug

N/A.

## 4. Verify

Links checked, `git diff --check` clean; CI result on the PR.
