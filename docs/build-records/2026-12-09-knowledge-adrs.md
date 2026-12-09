# Build Record — knowledge storage review and two proposed ADRs (concept layer, retrieval index)

| Field | Value |
| --- | --- |
| Change | Two new ADRs in `Proposed` status and two rows in the ADR starter-pack queue |
| Date | 2026-12-09 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/knowledge-adrs-concept-layer-vector-index` |
| Base | `5e500f8` |
| Stage Gate | None. Proposes a Foundation-0 Stage 01 scope addition; the Stage Plan is not edited here |
| Related ADR / requirement | ADR 0002, ADR 0008 (D3); PRD KNOW-001–011, COLLAB-001–006; Architecture §20–23, §38.5–38.6 |
| Status | COMPLETE when the PR merges. ADR 0017 accepted by the owner 2026-12-09; ADR 0018 stays Proposed (experiment approved, boundary rules not yet accepted) |

## 1. Plan — Task Contract

1. **Outcome:** The owner has two reviewable decision drafts for how Rikuri stores and retrieves knowledge across people, agents and media: a concept layer with ownership boundaries, and a retrieval index boundary with the experiment that picks its backend.
2. **Scope:** Documentation only, routine tier (Engineering Standard, "Risk tiers"): `docs/architecture/adr/0017-…`, `0018-…`, `doc/research/sharing-and-collaboration/README.md` (added later the same day at the owner's request), this record, and two rows in the ADR starter-pack queue. Not included: any code, schema or dependency; edits to the Stage Plan, PRD or Architecture text; running the vector experiment; a sharing-policy ADR; any change to ADR 0002.
3. **Done when:** Relative links and anchors in the changed files resolve, `git diff --check` is clean, and `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-09, Hermes chat: the corpus should be planned past 1 million items; the concept layer goes into Foundation-0; multi-user and multi-agent collaboration is expected, with per-person trust choices, separate private boundaries for two people on one machine, and people or agents on separate machines each running Rikuri-PI and collaborating on shared projects; "we want draft of 2 ADRs as a task." Branch, commit, push and PR under AGENTS.md §6. The agent does not merge: ADR 0018 still has open decisions.

   Follow-up authority, same day: the owner answered the seven open decisions (accept 0017's table shapes; grants built now but inert; research how people share before the policy ADR; multi-node collaboration at Stage 6; latency target approved; experiment approved with sqlite-vec, LanceDB and a local image-embedding model for the experiment only). Both ADRs were updated to record them.
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget configured.

## 2. Build

- **Source of the design:** the repository review in `~/reports/rikuri-pi-knowledge-storage-review.md` (agent server, not in this repository) and a web check of current storage tools. The tool facts are from public pages and are marked not locally verified in ADR 0018.
- **ADR 0017:** spaces as the ownership and privacy boundary, concepts, claims with two time axes, typed relations, sharing hooks (grants as imported snapshots, never merged), and span locators. It extends, and does not replace, ADR 0002's promotion path and Architecture §22's one-authority rule.
- **ADR 0018:** ten rules every `VectorIndex` backend must meet and a bounded experiment protocol. It takes the starter pack's "ADR 0007" slot under number 0018 because 0007 is now RIEMS.
- **Known mismatch recorded, not resolved:** Architecture §38.6 assumes one authoritative node; the owner's expectation of several independently run nodes is listed as an open owner decision in ADR 0017.
- **Starter pack:** rows 0017 and 0018 added to the initial queue.

## 3. Debug

N/A.

## 4. Verify

Link and anchor check and `git diff --check`, run locally; results are in the PR description. CI result on the PR. Nothing in the ADRs is claimed as proven.
