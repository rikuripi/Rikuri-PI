# Build Record — S01.14 concept layer, first slice (schema, scope, library)

| Field | Value |
| --- | --- |
| Change | New crate `rikuri-knowledge`: spaces, concepts with aliases and reversible merge, claims with supersession, typed relations with stance, scope-first reads. Four new ID prefixes in `rikuri-domain` |
| Date | 2026-12-10 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `feat/s01-14-concept-layer-schema` |
| Base | `8088793` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.14, **built ahead of Stage 01 by owner decision**. Stage 00 is not closed; nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) (accepted), ADR 0001, ADR 0002; PRD KNOW-012, KNOW-013; Stage Plan S01.14, T01.17, T01.18 |
| Risk tier | **High-risk**: canonical state, a new migration, private-data boundary (scope isolation), a schema that data will depend on |
| Status | IN PROGRESS |

## 1. Plan — Task Contract

1. **Outcome:** Knowledge rows can be stored with an owner space and an author, read only through a scope that never reveals another space, and related by stance with history kept, so the concept layer's shape exists before any importer writes data.
2. **Scope:** Stage Plan S01.14 **first slice**, library layer only.
   - `rikuri-domain`: ID prefixes `space`, `concept`, `claim`, `rel` (additive, ADR 0001).
   - New crate `rikuri-knowledge`: migration component `knowledge` (tables `space`, `concept`, `concept_alias`, `claim`, `claim_subject`, `rel`), model types and wire enums, `SpaceScope`, operations (create space, concept, alias, claim, relation; merge and unmerge concepts; supersede a claim; review a relation; opposing-claim lookup; regeneration of derived relations; scoped reads), Module Contract README, tests for T01.17 and T01.18 as far as this slice reaches.
   - Not included: the CLI, `rikurid` commands and ledger events for these operations (the Knowledge Service wiring, a later slice); sources, spans, content and the `cites`, `derived_from` and `decided_in` relation endpoints (S01.02, S01.01); the grant table (S01.15); concept domain tags; forget behaviour (S01.10, S01.11); full-text and vector search (S01.07); any model-driven proposal.
3. **Done when:**
   - T01.17 (reduced to this slice): a query in one space never returns, counts or cites another space's concepts, claims or relations, including when the limit exceeds the scope's content and when the same label exists in both spaces; a space outside the scope is indistinguishable from a missing one.
   - T01.18 (reduced): merge is reversible, redirects references and deletes no row; regenerating derived relations keeps human-reviewed and rejected rows; supersession keeps the old claim readable with its validity period; `contradicts` lookup returns both sides with authors; identity columns (ID, `space_id`, `created_by`) cannot be changed by any write, including raw SQL.
   - Failing tests committed first (a stub that compiles and refuses everything), then the implementation; targeted tests, `scripts/quality/full-gate.sh`, hand mutants recorded with the test that kills each, CI's changed-line mutation run green, one independent verifier pass with no Important finding.
4. **Authority:** Owner, 2026-12-10, Hermes chat: "Start the S01.14 schema in parallel while I handle S00.13", "prepare checklist and start the schema work", and "Whatever schema works best, we'll do that." Tools: Rust toolchain on the agent server, `scripts/quality`, GitHub through the task's own PR. No new third-party dependency. **The owner merges this change** (high-risk), and it does not merge before the owner decides how it is sequenced against Stage 00.
5. **Limits:** One task. At most two repair cycles and two review rounds. No time or cost budget is configured; usage is reported at the end.

### Design decisions (owner confirmed 2026-12-10 unless marked)

- **No `objects` registry row per knowledge entity** (owner confirmed). ADR 0017 §1 says "a typed table plus an `objects` registry row". A registry row would store the same facts twice and make two authorities. The typed tables carry `privacy_class` and `deletion_unit_id` columns themselves, which gives the uniform privacy and deletion hooks the ADR wants.
- **A scope can only be built from stored ownership** (`SpaceScope::for_owner`) (owner confirmed). The caller cannot invent a scope over another person's space. Wider scopes arrive with grants honored (Stage 6).
- **First slice confirmed:** `supports`, `contradicts`, `qualifies` and `supersedes` connect claims to claims. Evidence endpoints (spans, sources) join when S01.02 creates them.
- Strength and confidence are integers 0–1000 (permille), so storage and comparison are exact. (agent choice)
- Claim text, relation endpoints and type, and concept label are immutable after creation (trigger-enforced); a change is a new row or an alias. ADR 0017 says supersession never edits old text; this extends it to labels. (agent choice; needs confirmation at review)
- The migration pins `space.kind = 'personal'` (one per owner, as Foundation-0 requires). A later project-space kind is a table rebuild migration. (agent choice)

## 2. Build

(filled in as the work proceeds)

## 3. Debug

(red evidence and repairs)

## 4. Verify

(commands, revisions, results)
