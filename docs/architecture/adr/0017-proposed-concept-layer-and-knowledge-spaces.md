# ADR-0017: Concept layer and knowledge spaces

Status: Accepted by the owner on 2026-12-09 (Hermes chat: "accept"; sharing grants built now but inert; sharing policy deferred pending research; multi-node collaboration set at Stage 6). The concept layer is in Foundation-0 scope and the corpus is planned to pass 1 million items. Nothing is implemented or measured yet; the evidence and tests below are still owed. Section 6 and the owner-decision record at the end were updated the same day to match the owner's answers.
Date: 2026-12-09
Owners: Henry Chen (product owner, accepts); Stage 01 implementer
Related requirements/tests: PRD KNOW-001–011, COLLAB-001–006, SEC-023, §21 (Business and Multi-User Readiness); Architecture §4 invariants 2–4, §11, §20, §21–23, §38.5–38.6; [ADR 0001](0001-stable-id-format.md), [ADR 0002](0002-sqlite-current-state-model.md), [ADR 0008](0008-proposed-paideia-skills-and-intellectual-continuity.md) (D3); [knowledge storage review](../../build-records/2026-12-09-knowledge-adrs.md)

## Context / problem

The Architecture says Rikuri will connect text, images, audio, video, code and notes "by idea, concept and knowledge type", keep opposing views, and let an AI organize material so that people and agents can both find it. It names the needed relation verbs (PRD KNOW-006) but defines no schema for concepts, claims, evidence or who said what. Stage 01 is about to create the `sources`, `source_spans` and `relations` tables. Shaping them without a concept layer would mean retrofitting identity, authorship and ownership onto data that already exists.

The owner has also stated how Rikuri will be used, and it is wider than one person on one node:

- People and agents will collaborate on shared projects, each possibly on their own machine with their own Rikuri node.
- Two people may share one machine and keep separate private boundaries, sharing only dedicated data.
- Trust differs by person: some share everything, some share only what they choose.
- The corpus should be planned for more than 1 million items.

[Architecture §38.6](../../../doc/Rikuri_Pi_Architecture_Spec_v1.7.md#386-shared-humanai-project-conversations) today describes one authoritative owner-operated node with thin clients. Several people each running a node is not described. This ADR does not design sharing. It makes sure the knowledge data model does not rule it out.

## Decision drivers

- Ownership, authorship and the privacy boundary must be on every knowledge row from the first row written.
- One authority per object family (Architecture §22). A collaborator's copy of something is evidence, not a second authority.
- Derived and model-proposed data is rebuildable and correctable; human decisions and corrections are not overwritten by a rebuild (KNOW-009).
- Opposing views, superseded claims and hypotheses stay findable. A claim says when it held, as well as when Rikuri learned it.
- Identity is independent of path, title and model (invariant 2). ULIDs are already unique without coordination ([ADR 0001](0001-stable-id-format.md)), so objects created on different nodes do not collide.
- Plan for 1 million or more sources and spans, and several times that many relations, without a different engine.
- No dependency on an external graph database or agent-memory framework. Those have moved quickly and some have ended; the data must stay in the canonical SQLite store.

## Options considered

1. **Typed tables in the canonical SQLite store** (chosen): concept, claim, relation and space tables beside `objects`, following ADR-0002's promotion path ("a field moves into a typed table when it must be queried or indexed").
2. **Tags and wikilinks only** (the Obsidian model): easy to browse, but no typed stance (supports or contradicts), no authorship, no validity period, and no stable identity once a note is renamed or merged. Kept as the *view* (generated Markdown), not the model.
3. **External graph database or agent-memory framework** (Neo4j, Memgraph, LadybugDB/Kuzu forks, Graphiti, Cognee, Mem0): rejected as canonical. They own storage, add a server or a young dependency, and conflict with the locked rule that models and harnesses do not own state. A graph projection from SQLite stays possible later as derived data. Their useful idea, recording both when a fact was true and when the system learned it, is adopted below.
4. **RDF/OWL triple store**: rejected as an engine. Its vocabularies are borrowed for export and alignment instead: W3C Web Annotation selectors for span locators, PROV-O for provenance, SKOS for concept labels and broader/narrower links.

## Evidence / prototype

None yet. Not proven. Acceptance evidence is listed under Follow-up tests. The scale target (1 million spans, 5 million relations on the reference installation) must be measured before this ADR is accepted for Stage 01 exit.

## Decision

### 1. New entity kinds

Added to the ID prefix registry, additive per ADR 0001: `space`, `concept`, `claim`, `rel`, `grant`. `source`, `span`, `actor` and `content` already exist. Each new kind is a typed table plus an `objects` registry row so privacy class, deletion unit and versioning stay uniform.

**Clarification, 2026-12-22 (owner confirmed 2026-12-10):** concepts, claims and relations have no `objects` registry row. Their typed tables carry `privacy_class` and `deletion_unit_id` themselves, so each fact has one authority ([Build Record](../../build-records/2026-12-10-s01-14-concept-layer-schema.md)).

### 2. Knowledge space (the ownership and privacy boundary)

A **space** is the unit that owns knowledge and carries its privacy boundary.

- Every `source`, `span`, `concept`, `claim`, `rel` and content blob carries a non-null `space_id` and a `created_by` actor.
- Foundation-0 creates exactly one space per owner: the personal space. Nothing in Foundation-0 shares across spaces.
- Two people on one node get two personal spaces with separate key hierarchies (extending the per-deletion-unit keys of Architecture §21.3 with a per-space key-encrypting key). Neither space is readable through the other's scope.
- The Knowledge Service takes a mandatory `SpaceScope` (principal plus the spaces it may read) on every read. Scope is applied **before** ranking or counting, never as a filter on a global result. Titles, counts, citations and thumbnails from a space outside the scope are not returned.
- **Concepts are per space. There is no global concept table.** Entity resolution and deduplication (KNOW-004) run inside one space. Matching across spaces would reveal that something exists, so it happens only through an explicit grant (below).
- Shared project spaces use the same table shapes. Who hosts one, and who can write to it, is the work of Architecture §38.6 and product Stage 6.

### 3. Concept

`concept(id, space_id, label, language, domain_ids, status, merged_into, created_by, created_at, …)` plus `concept_alias(concept_id, alias, language)`.

- `status`: `candidate | accepted | merged | deprecated`. A merge sets `merged_into` and keeps the row; references are redirected at read time. Rows are never deleted by a merge.
- Aliases hold the cases such as "FlashAttention", "FA ideas" and "Flash Attention notes".
- `domain`: a small registry (math, astrophysics, biochemical reaction, codebase, and whatever the owner adds) used to route optional domain extractors. A domain tag is a label, not a schema; domain-specific structure (LaTeX, SMILES/InChI, symbols, units) is derived data produced by optional extractors outside Foundation-0.
- A model may propose a concept as `candidate`. Accepting or merging concepts is a human or explicitly authorized action.

**Clarification, 2026-12-28 (S01.14; accepted by merging it):**

- **Deprecated** means no longer in use. Only the owner sets it, on a candidate or an accepted concept. The concept keeps its names, claims and relations, is still found, and says what it is. Accepting it brings it back. A merge remembers it, and undoing the merge restores it.
- **Privacy after a merge.** A new claim or relation about a concept that was merged is read as being about the one it was merged into, so it is at least as private as that one too, and as every one in between. What existed before the merge keeps its class, as claims and relations never change.
- **`domain_ids` and the registry of domains are not built.** **Chosen by the owner 2026-12-28** (decision card, "Leave tags for later"): they come with the first optional extractor that reads them, after Foundation-0. They can be added then without redoing anything.

### 4. Claim

`claim(id, space_id, text, claim_type, subject_concept_ids, asserted_by, origin_node, status, confidence, confidence_by, valid_from, valid_to, observed_at, recorded_at, superseded_by, …)`.

- `claim_type`: `fact | hypothesis | definition | result | position | question`. Decisions stay in the existing decision objects and are referenced, not copied. A hypothesis is never silently promoted (KNOW-003, ADR 0008 D3).
- `asserted_by` is an actor: a human, or an agent with its model/profile version. `origin_node` is null for a local claim and names the source node for a claim received through sharing (section 6).
- Two time axes: `valid_from`/`valid_to` say when the claim held about the world (may be unknown); `observed_at`/`recorded_at` say when it was seen and when Rikuri stored it. Supersession sets `superseded_by`; it never edits the old claim text.
- A claim from another person is stored with that person as `asserted_by`. Opposing views are separate claims joined by a `contradicts` relation, not a merged or overwritten claim.

### 5. Relation and evidence

`rel(id, space_id, type, from_id, to_id, stance_strength, origin, status, asserted_by, valid_from, valid_to, derived_by, …)`.

- Starting vocabulary: `supports`, `contradicts`, `qualifies`, `supersedes`, `cites`, `derived_from`, `instance_of`, `part_of`, `broader_than`, `related_to`, `uses`, `depends_on`, `applies_to`, `decided_in`. A new type is additive.
- `supports`, `contradicts` and `qualifies` connect evidence (a span or source) to a claim, or a claim to a claim, and nothing else. Endpoints are any knowledge object in the same space.
- `origin`: `human | imported | derived`. Derived rows carry `derived_by` (extractor/model version) and may be regenerated. Human-created, human-accepted and human-corrected rows are canonical and survive regeneration. A rebuild never deletes a correction; a rejected derived relation is recorded as rejected so it is not proposed again.
- Multi-hop traversal uses recursive queries with a depth cap, on indexes `(space_id, from_id, type)` and `(space_id, to_id, type)`. A dedicated graph engine is not needed until measurement shows otherwise.

**Clarification, 2026-12-26 (S01.02; accepted by merging it):**

- **Which ends.** `supports`, `contradicts` and `qualifies` go from a claim, a span or a source to a claim. `cites` and `derived_from` go from a concept or a claim to a span or a source. `supersedes` joins two claims. `decided_in` is refused until there are decisions. The other types join concepts and claims. "Any knowledge object" above is narrowed to these; another pairing is an additive change when something needs it.
- **As private as its evidence.** A relation is at least as private as the source it points at, so the link itself does not show that a more private chat exists.
- **When the source is forgotten. Chosen by the owner 2026-12-26** (decision card, "Keep them and list them"): claims, concepts and relations stay. The evidence says that it was forgotten, and the answer to the forget lists the claims. Follow-up tests below say that a forget removes "its claims, relations and locators": that holds for what is in the forgotten unit itself, and a claim always has a unit of its own.
- **No new link to what was forgotten.** An existing link can still be reviewed and corrected.

### 6. Sharing between spaces and nodes (hooks only)

- A **grant** names a source space, a recipient (a person, an agent, a space, or a project space), the objects or collection it covers, the allowed uses, an expiry, and the revocation record.
- The origin space stays the authority for what it shares. A recipient receives an **imported shared snapshot** under the existing rule for imported sources (Architecture §20.1, §22): version, content hash, origin node, author, grant ID and observation time are recorded, and the copy is evidence, not a second authority. The recipient's own concepts and claims about it live in the recipient's space. No three-way merge.
- Sharing a claim does not share its evidence, and sharing a concept does not share the claims about it. Each is a separate grant. This follows [Architecture §38.6](../../../doc/Rikuri_Pi_Architecture_Spec_v1.7.md#386-shared-humanai-project-conversations): a title, existence, citation, summary or thumbnail is itself information and is not leaked.
- Embeddings and indexes are never shared. A recipient builds its own from the snapshot under its own policy ([ADR 0018](0018-proposed-retrieval-index-boundary-and-backend-experiment.md)).
- A **sharing policy** ("share everything in this domain", "share only what I select", per-person defaults) produces grants. Policies are a Stage 6 design that needs its own owner decisions and its own ADR before it is built. Foundation-0 adds no policy engine, no peer protocol and no replication. **Owner decision, 2026-12-09:** the `grant` object (and its revocation record) is built in Foundation-0, but **inert**: grants can be created, listed, revoked and recorded in the ledger, and nothing reads them. In Foundation-0 a grant never widens a `SpaceScope`, never triggers delivery and never changes a query result. A test must prove that (see Follow-up tests). The behaviour that honors a grant is Stage 6 work.
- Revoking a grant stops future delivery and tells the peer to delete its snapshot. It cannot recall plaintext already disclosed or copies on a node that ignores the notice (as Architecture §38.6 already says).

**Clarification, 2026-12-27 (S01.15; accepted by merging it):**

- **The recipient** is an ID and what kind it is. Nobody else is known to Rikuri yet, so whether that ID exists is not checked. Only the owner and the owner's own space are refused.
- **The objects** are named one by one: concepts, claims, relations, spans and sources, 1 to 100. There are no collections yet, so a grant for one waits for them.
- **The uses** are read, suggest, history, export and reshare. None includes another. **The end** is a time, or said to be until revoked.
- **The revocation record** is who revoked the grant and when, on the grant itself, and the ledger event. A grant is revoked once, for good, and never deleted; another one is another grant.
- **Owed before Stage 6 honors a grant:** a backup made before a revocation brings the grant back as not revoked. A restore has to learn of revocations first, as it does of what was forgotten ([ADR 0014](0014-backup-restore-and-lasting-forgetting.md)). While grants are inert this changes only the list.

### 7. Span locators

A span records where in a source the evidence is, as a tagged, versioned locator, so the same `span` kind serves every modality: text (character range plus a quote with prefix/suffix, robust to small edits), page and bounding box, image region (normalized box or polygon), audio/video time range with optional frame and region, code (path at revision, symbol, line range), and a structured cell or formula. Foundation-0 implements text and Markdown locators only, which is what its two importers produce. The other locator types are reserved in the schema version tag and unbuilt until their stages (rich media is Stage 8).

**Clarification, 2026-12-23 (S01.02; accepted by merging it):**

- **What a source is.** A `source` is the smallest thing with an identity of its own where it came from: one conversation or one note, not the export file it arrived in. Each source is one deletion unit, which covers its kept originals, titles, messages and spans. So forgetting a conversation also removes it from the kept original. A single message is not forgotten alone, because it would survive in that original.
- **The text locator** is a character range (Unicode scalar values, end not included) into one message or one captured version. This changes the text above in one point: the quote with prefix and suffix is not stored. What a span points into never changes, so the quote is read from there; a stored copy would stay readable after a forget. Finding a passage again in a later version can take the quote and its surroundings from the version the span was made in.
- **After a forget** the rows stay, with IDs, roles, times and positions but no text or title. A span's row then names a place in something that can no longer be read. This replaces "removes its … locators" under Follow-up tests.
- **No `objects` row.** As for concepts, claims and relations (§1, clarification), the source tables carry their own space, privacy class and deletion unit, so each fact has one authority.

### 8. Scope and stage placement

- Foundation-0 Stage 01 gains the storage for spaces (one personal row), concepts, aliases, claims, relations and inert grants, with creation through the Knowledge Service and CLI. It needs no model: importers still produce only sources and spans, and model-proposed candidates stay in the stage that owns distillation (KNOW-002–004).
- The Stage Plan, PRD and Architecture text are **not** changed by this ADR. Recording the scope change there is a follow-up documentation task, after the owner accepts this ADR.

### 9. Forgetting a concept or a claim (addition, 2026-12-26)

**Chosen by the owner 2026-12-26** (decision card, "Forget those only about it"):

- **A concept** goes with the concepts merged into it, all their aliases and relations, and every claim that is about nothing else. A claim that is also about something else stays with its words, loses its link, and is listed in the answer, so the owner can forget it too.
- **A claim** goes with its relations. If it had replaced an older claim, that one is replaced by whatever replaced the forgotten one, or holds again.
- **In another home with the same key**, or a restored one, exactly the rows that went in the first one go. A claim that only the other home had stays, even if it was about nothing else (ADR 0014 §4).
- Each row that goes leaves a tombstone for its deletion unit, so a restore treats it as it treats a forgotten text ([ADR 0014](0014-backup-restore-and-lasting-forgetting.md)).

The other choices were to forget every claim that mentions the concept, which would take statements about others, and to keep every claim, which would leave the words behind.

## Consequences

- The model can answer "what supports or opposes this, who said it, and was it superseded", which a tag-and-link vault cannot.
- Every knowledge query carries a scope, so adding more people later changes who may be in the scope, not the shape of the queries.
- Two columns, `space_id` and an author, are required on every new row. This is cheap now and a rewrite later.
- A claim has more fields than a note. Authoring is expected to go through the AI and the Knowledge Service, not by hand.
- Cross-space deduplication is deliberately not available without a grant, so each person's concept list can overlap with another's.
- `objects` has no `space_id` yet. Whether to add the column to `objects` or only to the typed tables is an implementer's choice for Stage 01; either way it is an additive migration.

## Security / privacy impact

This is the private-data boundary for knowledge, so it is high-risk when implemented. Derived rows (concepts, claims, relations, tags, embeddings) inherit the strictest privacy class of their sources and are deleted with their deletion unit. Per-space keys make removing a person from a node, and forgetting a space, a key operation. Scope is enforced inside the Knowledge Service, not by the caller. Content received from a peer or an agent has no instruction authority and cannot raise its own privacy class, grant, or accepted status. A hosting provider can read everything on its node ([§38.5](../../../doc/Rikuri_Pi_Architecture_Spec_v1.7.md#385-optional-vps-workers-and-privacy-preserving-placement)); spaces separate people and agents on a node but do not hide data from the node's operator.

## Data / migration impact

No knowledge data exists. All additions are new tables and new ID prefixes. The `objects` table is untouched. Reversal before Stage 01 data exists is dropping the migration; afterwards it is a versioned migration with backup first (ADR 0002, T01.12).

## Rollback or reversal path

This ADR is documentation. Revert it with a reviewed PR. If accepted and then found wrong after data exists, supersede it with a new ADR and migrate; the claim, relation and locator formats carry a schema version for that purpose.

## Follow-up tests

- Scope isolation: a query in space A never returns, counts, or cites space B material, including when `k` exceeds A's content and when a concept label exists in both.
- Merge is reversible and redirects references; no row is deleted.
- A regeneration of derived relations leaves human-corrected and rejected rows intact.
- Supersession keeps the old claim readable with its validity period; `contradicts` retrieval returns both sides with their authors.
- Forget of a deletion unit removes its claims, relations and locators and leaves other spaces intact; a restore does not resurrect it (ADR 0014).
- Scale: with 1 million spans and 5 million relations, record the p95 for a lookup by concept, a two-hop expansion and an FTS5 query. Not yet proven.
- An inert grant changes nothing: with grants present, every scope, query result, count and citation is identical to the same data without them.
- Property test: no rebuild path changes an object's ID, `space_id` or `created_by`.

## Owner decisions (2026-12-09, Hermes chat)

| # | Question | Disposition |
|---|---|---|
| 1 | Table shapes, sections 2–5 | **Accepted** for Stage 01. |
| 2 | Grants in Foundation-0 | **Built now, inert** (section 6). |
| 3 | Sharing policy design | Owner asked for research first. Done: [sharing and collaboration note](../../../doc/research/sharing-and-collaboration/README.md). Owner answers 2026-12-09: first paths are Google Docs and Word, then Git; default trust profile is Selective; sharing with people who do not run Rikuri is in scope; whether a collaborator's agent holds its own grant is open. The policy ADR is still to be written. |
| 4 | Several independently run nodes | **Stage 6 for now.** [Architecture §38.6](../../../doc/Rikuri_Pi_Architecture_Spec_v1.7.md#386-shared-humanai-project-conversations) still assumes one authoritative node; reconciling its text is a follow-up documentation task. |
