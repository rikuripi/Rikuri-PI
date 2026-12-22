# Build Record — S01.14 concept layer, first slice (schema, scope, library)

| Field | Value |
| --- | --- |
| Change | New crate `rikuri-knowledge`: spaces, concepts with aliases and reversible merge, claims with supersession, typed relations with stance, scope-first reads. Four new ID prefixes in `rikuri-domain` |
| Date | 2026-12-10 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session (first version, December 10); Claude Code project session "Build the Stage 01 knowledge schema" (finish, December 22) |
| Branch | `feat/s01-14-concept-layer-schema` to `1c2dd37`, then `claude/project-thread-mnmx2i`, which contains it and `main` at `0b503d0` |
| Base | `8088793` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.14, **built ahead of Stage 01 by owner decision**. Stage 00 is not closed; nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) (accepted), ADR 0001, ADR 0002; PRD KNOW-012, KNOW-013; Stage Plan S01.14, T01.17, T01.18 |
| Risk tier | **High-risk**: canonical state, a new migration, private-data boundary (scope isolation), a schema that data will depend on |
| Status | COMPLETE for this slice, waiting for the owner's merge ([PR 99](https://github.com/rikuripi/Rikuri-PI/pull/99)) |

## 1. Plan — Task Contract

1. **Outcome:** Knowledge rows can be stored with an owner space and an author, read only through a scope that never reveals another space, and related by stance with history kept, so the concept layer's shape exists before any importer writes data.
2. **Scope:** Stage Plan S01.14 **first slice**, library layer only.
   - `rikuri-domain`: ID prefixes `space`, `concept`, `claim`, `rel` (additive, ADR 0001).
   - New crate `rikuri-knowledge`: migration component `knowledge` (tables `space`, `concept`, `concept_alias`, `claim`, `claim_subject`, `rel`), model types and wire enums, `SpaceScope`, operations (create space, concept, alias, claim, relation; merge and unmerge concepts; supersede a claim; review a relation; opposing-claim lookup; regeneration of derived relations; scoped reads), Module Contract README, tests for T01.17 and T01.18 as far as this slice reaches.
   - Not included: the CLI, `rikurid` commands and ledger events for these operations (the Knowledge Service wiring, a later slice); sources, spans, content and the `cites`, `derived_from` and `decided_in` relation endpoints (S01.02, S01.01); the grant table (S01.15); concept domain tags; forget behaviour (S01.10, S01.11); full-text and vector search (S01.07); any model-driven proposal.
3. **Done when:**
   - T01.17 (reduced to this slice): a query in one space never returns, counts or cites another space's concepts, claims or relations, including when the limit exceeds the scope's content and when the same label exists in both spaces; a space outside the scope is indistinguishable from a missing one.
   - T01.18 (reduced): merge is reversible, redirects references and deletes no row; regenerating derived relations keeps human-reviewed and rejected rows; supersession keeps the old claim readable with its validity period; `contradicts` lookup returns both sides with authors; identity columns (ID, `space_id`, `created_by`) cannot be changed by any write, including raw SQL.
   - Failing tests committed first (a stub that compiles and refuses everything), then the implementation; targeted tests, `scripts/quality/full-gate.sh`, hand mutants recorded with the test that kills each, the changed-line mutation run green (the verifier runs it; wording corrected 2026-12-22, there is no such CI job), one independent verifier pass with no Important finding.
4. **Authority:** Owner, 2026-12-10, Hermes chat: "Start the S01.14 schema in parallel while I handle S00.13", "prepare checklist and start the schema work", and "Whatever schema works best, we'll do that." Tools: Rust toolchain on the agent server, `scripts/quality`, GitHub through the task's own PR. No new third-party dependency. **The owner merges this change** (high-risk), and it does not merge before the owner decides how it is sequenced against Stage 00. Owner, 2026-12-22, decision card: "Wrap up Stage 00 and start Stage 01", in parallel, with Stage 00 left open and this schema merged by the owner. That settles the sequencing.
5. **Limits:** One task. At most two repair cycles and two review rounds. No time or cost budget is configured; usage is reported at the end.

### Design decisions (owner confirmed 2026-12-10 unless marked)

- **No `objects` registry row per knowledge entity** (owner confirmed). ADR 0017 §1 says "a typed table plus an `objects` registry row". A registry row would store the same facts twice and make two authorities. The typed tables carry `privacy_class` and `deletion_unit_id` columns themselves, which gives the uniform privacy and deletion hooks the ADR wants.
- **A scope can only be built from stored ownership** (`SpaceScope::for_owner`) (owner confirmed). The caller cannot invent a scope over another person's space. Wider scopes arrive with grants honored (Stage 6).
- **First slice confirmed:** `supports`, `contradicts`, `qualifies` and `supersedes` connect claims to claims. Evidence endpoints (spans, sources) join when S01.02 creates them.
- Strength and confidence are integers 0–1000 (permille), so storage and comparison are exact. (agent choice)
- Claim text, relation endpoints and type, and concept label are immutable after creation (trigger-enforced); a change is a new row or an alias. ADR 0017 says supersession never edits old text; this extends it to labels. (agent choice; needs confirmation at review)
- The migration pins `space.kind = 'personal'` (one per owner, as Foundation-0 requires). A later project-space kind is a table rebuild migration. (agent choice)

- `contradicts` and `related_to` are **mutual**: A–B and B–A are one edge with one review. Otherwise a contradiction the owner rejected could come back written the other way round, against ADR 0017 §5. (agent choice, 2026-12-22; needs confirmation at review)
- `relations_of` a concept answers for its whole merge, as `claims_about` does (ADR 0017 §3, "references are redirected at read time"). Rows keep the ends they were written with. (agent choice, 2026-12-22)

- An **imported** relation waits for a person's review, like a derived one, but a rebuild never removes it. This follows ADR 0017; the first version differed without saying so. (2026-12-22)

## 2. Build

- `rikuri-domain`: four ID prefixes, additive.
- `rikuri-knowledge`: migration `knowledge` v1, model and wire enums, `SpaceScope`, operations, Module Contract README. No production caller yet: `rikurid` does not register the migration, so no existing database changes when this merges. Until it does, v1 can still be edited in place; after that, a change is a new migration.
- December 22: `main` merged in without conflicts; the five fixes and the coverage in section 3 and 4.

## 3. Debug

The first version was built test-first (red run: `evidence/2026-12-10-s01-14/red-run.txt`). Reading it against ADR 0017 on December 22 found five defects its tests did not. Each was reproduced by a failing test in its own commit, then fixed in the next ([red run](evidence/2026-12-22-s01-14/red-run.txt)).

| # | Defect | Consequence | Fix |
| --- | --- | --- | --- |
| 1 | `resolve_concept` gave up after 64 merges, although every merge in a longer chain is allowed | A valid concept read as `Corrupt`, which also counts against store health | Follow the chain to its end; only a loop is corrupt |
| 2 | `relations_of` ignored merges | After a merge, the merged concept's relations vanished from the survivor | Read the whole merge |
| 3 | `INSERT OR REPLACE` passed every immutability trigger | Raw SQL could forge a claim's text or author, or replace a rejected relation with a proposal. "Done when" says no write can | A `BEFORE INSERT` guard on each of the six tables, as the ledger has |
| 4 | A rejected `contradicts` or `related_to` could be proposed again with its ends swapped; both directions could also be stored, listing one opponent twice | A human rejection did not hold | One edge in either direction, in the code and in the schema |
| 5 | A stored confidence or strength from 1001 to 65535 was accepted on read | A damaged row was trusted | `Corrupt` |

The first verifier pass (section 4) found two more, also fixed test-first ([red run](evidence/2026-12-22-s01-14/red-run-verifier-1.txt)). This is repair cycle 1 of 2.

| # | Defect | Consequence | Fix |
| --- | --- | --- | --- |
| 6 | An imported relation was stored as accepted, and the schema refused any other status | Received content would count as an established opposing view with no person involved, against ADR 0017 "Security / privacy impact" | Imported relations are proposals. The schema refuses an imported or derived relation that leaves `proposed` without a reviewer, and refuses erasing a review |
| 7 | An alias recorded no author | Against S01.14 "every knowledge row carries `space_id` and `created_by`"; the author could not be recovered later | `concept_alias.created_by`; `add_alias` takes the actor |

Class: a rule stated in the ADR or the Module Contract with no test that breaks it. Siblings were swept with a test that tries every column of every table, one that tries every limit and value list, and a mutation of every schema rule (section 4).

Found with these, no wrong answer involved: `find_edge`, `relations_of`, `opposing_claims`, `claims_about` and `find_concepts` narrowed by space only and then read every row in it. At the planned 5 million relations each lookup would read them all. They now use the existing indexes; the unit test `query_plans::lookups_use_an_index_beyond_the_space` fails if one stops. This is not the T01.20 scale record, which is still owed.

## 4. Verify

- **Targeted tests:** `cargo test -p rikuri-knowledge --locked`: 55 passed (7 unit, 47 contract, 1 store health), 0 failed.
- **T01.17, reduced:** Pass. **T01.18, reduced:** Pass, now with the rebuild rule as a property (`a_rebuild_never_changes_a_row_or_loses_a_decision`), as the Stage Plan words it. Both items stay unticked in the Stage Plan: sources, citations and the service are not built.
- **Schema mutants** ([list](evidence/2026-12-22-s01-14/schema-mutants.txt)): each of the 109 rules in the migration removed alone (111 after the verifier's fixes; the changed rules were run again, all caught). The first run left 9. Six were test gaps, now closed; three are second guards for a rule the schema also holds elsewhere.
- **Rust mutants** ([list](evidence/2026-12-22-s01-14/rust-mutants.txt)): 221 on the changed lines, 7 missed, all closed.
- **December 10 survivors, triaged:** of the nine in `evidence/2026-12-10-s01-14/mutants.txt`, the four schema ones were real gaps, now caught. The scope ones (find by label, find by alias, opposing), the human-proposal one and the delete one are second guards: a later check in the same call refuses the same row.
- **Changes to existing test code, with reasons:** in `the_schema_refuses_each_malformed_row_and_accepts_the_control` the control relation now has its own type. Before, every malformed relation reused the control's edge and was refused as a duplicate, so five CHECKs were untested. This makes the test stricter. In `model::tests`, two assertions were added. Nothing was loosened.
- **Full gate:** `scripts/quality/full-gate.sh` at `288ce66`, in this cloud container (no live node on this host): `RESULT: PASS (15 steps)`, exit 0. Again at `1031a6c`, after the verifier's fixes: `RESULT: PASS (15 steps)`, exit 0. CI `Full gate (Ubuntu)` at `1031a6c`: [success](https://github.com/rikuripi/Rikuri-PI/actions/runs/51161400156/job/158009310703).
- **Independent verifier, round 1** at `ada5088`: **FAIL**, two Important findings (defects 6 and 7). Its other results: gate 15 of 15, red commit seen failing on the same five tests, no test weakened, 217 Rust mutants with none missed (178 caught, 39 unviable). Nits: Done-when wording, README columns, the wording of defect 3 and the ADR registry note are fixed; correcting a derived relation's strength and the missing actor on accept, merge and supersede are listed as known limits in the README.
- **Test changes for the fix, with reasons:** `add_alias` calls name an author; three malformed-row cases start as proposals, so each still breaks exactly one rule.
- **Independent verifier, round 2** at `1031a6c`: **PASS**, no Important finding open. Both corrections exercised through the public API, the red commit seen failing, gate 15 of 15, 216 Rust mutants with none missed (177 caught, 39 unviable).
- **Not yet proven:** scale (T01.20); behaviour through `rikurid`, with ledger events and crash points; forgetting and restore.

## 5. Close Out

- **Outcome:** the concept layer's shape exists, scoped and with authors, before any importer writes data. Nothing calls it yet.
- **Limits used:** one repair cycle of two, two review rounds of two.
- **Owner confirms by merging:** `contradicts` and `related_to` are one edge in either direction; labels and relation ends never change after creation.
- **Artifacts:** scratch clones and mutation output were outside the repository and are removed. The branch `feat/s01-14-concept-layer-schema` is contained in this one and is left for the owner.
- **Next, not started:** the Knowledge Service slice of S01.14 (`rikurid` commands, ledger events, CLI), after this merges. It decides how a person corrects a derived relation.

## Skipped / Deferred / Resequenced — visible, never silent

| Item | Disposition | Reason | Owner | Reactivation |
| --- | --- | --- | --- | --- |
| Service, CLI, ledger events, crash points | Deferred | Later slice of S01.14 (Task Contract, "Not included") | Henry Chen | After this merges |
| T01.17 and T01.18 in full | Open, unticked | Need sources and the service | Henry Chen | S01.02 and the service slice |
| Scale record at 1M spans, 5M relations | Deferred | T01.20, with the E7 harness | Henry Chen | E7 |
