# rikuri-knowledge — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S01.14: the library and schema (first slice, 2026-12-10) and what the Knowledge Service in `rikurid` needs from them (second slice, 2026-12-22), correcting a relation (third slice, 2026-12-23, schema version 2), forgetting a concept or a claim (S01.10, 2026-12-26, schema version 3), evidence (S01.02, 2026-12-26, schema version 4), and grants that nothing honors yet (S01.15, 2026-12-27, schema version 5).

## Purpose

The concept layer of Rikuri's knowledge: spaces that own knowledge, concepts with aliases, claims with an author and a validity period, and typed relations with stance, all readable only through a scope ([ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md)). `rikurid` calls it for the `space`, `concept`, `claim`, `relation` and `grant` commands. A relation can also join a claim or concept to its evidence, a source or a passage of one, which `rikuri-sources` keeps. A grant writes down whom the owner would share something with. It is inert: nothing is shared by it.

## Owns

- The `knowledge` migration component and its tables: `space`, `concept`, `concept_alias`, `claim`, `claim_subject`, `rel`, `grant`, `grant_object`.
- Same-space integrity in the schema: every reference between two knowledge rows is a composite foreign key `(id, space_id)`, so no row can point into another space, even through raw SQL.
- Immutability in the schema (triggers): a space never changes; a concept keeps its ID, space, label, language, author, creation time and classification; a claim never changes except its supersession pointer; a relation never changes except its review. Identity, `space_id` and `created_by` cannot be rewritten by an UPDATE or a REPLACE on the store's connection. Deleting a row is not refused: forgetting (S01.10) and regeneration need it.
- `SpaceScope`, built only from stored ownership (`SpaceScope::for_owner`), and its use on every read and write, applied before ranking, counting and limits. A space outside the scope gets the same `NotFound` as a missing one.
- Concepts: creation as candidate or accepted, aliases, exact label and alias lookup, reversible merge of any length (`merge_concepts`, `unmerge_concept`, `resolve_concept`), acceptance of a candidate. `deprecate_concept` marks one as no longer in use and takes nothing away; accepting it undoes that.
- Claims: creation with author, recorder, optional origin node, confidence (permille) with its holder, validity period, observation and recording times, subjects; supersession with the old claim left readable; `claims_about` that includes claims about concepts merged into the subject.
- Relations: creation with the starting vocabulary, each with the ends its type allows (`supports`, `contradicts` and `qualifies` go from a claim, a span or a source to a claim; `cites` and `derived_from` from a concept or claim to a span or source; `supersedes` between claims; `decided_in` not yet; the others between concepts and claims), held by the schema too, one edge once (in either direction for the mutual types `contradicts` and `related_to`), a person's own rows accepted at once, imported and derived rows proposed until a person reviews them; review (accept or reject, changeable, never erased); `relations_of`, which for a concept includes relations of concepts merged into it, and for a source not those of its passages; `opposing_claims` (accepted `contradicts` only, both directions, with the relation).
- Correction of a relation (`correct_relation`, `correction_of`): the relation is rejected and otherwise unchanged, and the person's version, accepted, is stored beside it with a `corrects` pointer to it. The schema holds the rules: same edge, a relation is corrected at most once, a corrected one stays rejected while its correction exists, only a person's row corrects, and the pointer never changes. To fix a correction, correct the correction.
- Regeneration of derived relations by extractor (`regenerate_derived`): new edges proposed, existing edges in any state left alone, a rejected edge never reproposed, unreviewed rows of the same extractor that are no longer proposed removed, human, imported and reviewed rows never touched.
- Forgetting (`to_forget`, `forget`): a concept goes with every concept merged into it, all their aliases and relations, and the claims whose subjects all go; a claim about something else too stays and only loses the link. A claim goes with its relations. A claim that was superseded by one that goes is superseded by what superseded that, or active again. By deletion unit, for what was forgotten elsewhere, exactly those rows go, with the relations that touch them (`units_here` says which are here). What is found first is what is deleted, so the caller can check and record it.
- Grants (`create_grant`, `revoke_grant`, `list_grants`, `get_grant`; ADR 0017 §6): one space's named things, for one recipient (a person, an agent, a space or a project space), for named uses of which none includes another, until a time or until revoked. Written once and revoked once: the schema refuses any other change, an object added later, and a grant less private than something it names. A grant is never deleted. **Inert:** no scope, read, merge, rebuild or forget in this crate looks at a grant, and none may before the Stage 6 design that honors them.
- Lookups by label, concept, claim and edge use an index beyond the space (query-plan test), so their cost follows the answer and not the size of the space.
- Privacy inheritance: a claim is at least as private as its subject concepts and a relation at least as private as its ends (PRD SEC-023), and a concept that was merged counts with those it was merged into (`class_about`), because a row about it is read as being about them. Rows that exist when a merge happens keep their class; the class and an optional deletion unit are columns of every concept, claim and relation. Aliases and claim subjects follow the row they belong to.
- An integrity read for the kernel (`audit`): every row of every space, decoded, with when and by whom each of a concept's aliases was added. It is the one read that takes no scope, because `rikurid`'s replay must also see rows no scope reaches. Its rows are never returned to a caller.
- Input rules: bounded labels, aliases, names, claim text and tags; language tags; permille range; period order.

## Must not own

- The transaction boundary: every call runs inside the caller's `Store::write` or `Store::read`, so a refused or failed operation leaves nothing behind.
- Who the caller is. The kernel authenticates the principal and builds the scope; this crate never accepts a scope built from caller-supplied space IDs.
- Ledger events, idempotency keys and commands for these operations (`rikurid`), or their command line (`rikuri-cli`).
- Whether a source or span at the end of a relation exists, is in the same space and is no more private than the relation: `rikuri-sources` adds that rule to the `rel` table (trigger `rel_evidence`), since it knows them, and the same one for a grant to `grant_object` (trigger `grant_object_evidence`). Whoever rebuilds either table in a later migration has to have it created again. The trigger `grant_object_known` here names `concept`, `claim` and `rel`, so a migration that rebuilds one of those drops and creates it too.
- Sources, spans, content, search and embeddings (S01.01–S01.09), what a grant would allow, delivery and any sharing (Stage 6), who other people and agents are, who may forget, the record of it and the erasing of the database file (`rikurid`, `rikuri-storage`), concept domain tags, model-driven proposals.
- Cross-space matching of any kind. Concepts are per space; there is no global concept table.

## Trust level / boundary

Trusted kernel code inside `rikurid`. Inputs are untrusted text: labels and claim text are validated for length and control characters and never interpreted. Stored rows are decoded defensively; a row that fails to decode is reported as `Corrupt` and counts against store health.

## Canonical data touched

`space`, `concept`, `concept_alias`, `claim`, `claim_subject`, `rel`, `grant`, `grant_object`. The `objects` registry is not used: concepts, claims, relations and grants carry `privacy_class` and `deletion_unit_id` themselves, so there is one authority for each fact (owner confirmed, 2026-12-10).

## Public contracts / interfaces

`MIGRATIONS`; `SpaceScope`; `KnowledgeError` (implements `rikuri_storage::StoreFailure`: storage failures, ID-source failures and corrupt rows count against the store's health, refusals do not); wire enums `ConceptStatus`, `ClaimType`, `ClaimStatus`, `RelationType`, `RelationOrigin`, `RelationStatus`, `ReviewDecision`, `RecipientKind`, `GrantUse`; `Node`; `Forget` (what to forget), `Forgetting` (what that takes and changes); rows `Space`, `Concept`, `Alias`, `Claim`, `Relation`, `Correction`, `Opposing`, `Regeneration`, `AuditRow`, `Grant` (rows serialize to the JSON the daemon's reads return; a merged concept carries `status_before_merge`); inputs `NewConcept`, `NewClaim`, `NewRelation`, `NewGrant`; operations `create_personal_space`, `get_space`, `create_concept`, `get_concept`, `list_concepts`, `accept_concept`, `add_alias`, `aliases`, `find_concepts`, `merge_concepts`, `unmerge_concept`, `resolve_concept`, `create_claim`, `get_claim`, `list_claims`, `claims_about`, `supersede_claim`, `add_relation`, `get_relation`, `relations_of`, `review_relation`, `correct_relation`, `correction_of`, `opposing_claims`, `create_grant`, `get_grant`, `list_grants`, `revoke_grant`, `audit_grants` (every grant of every space, for the replay), `regenerate_derived`, `to_forget`, `forget`, `units_here`, `audit`; limits `MAX_LABEL_CHARS`, `MAX_CLAIM_CHARS`, `MAX_SPACE_NAME_CHARS`, `MAX_TAG_CHARS`, `MAX_PERMILLE`.

## Allowed dependencies

`rikuri-domain`, `rikuri-storage`, `serde`, `thiserror`. Test-only: `rikuri-testkit`, `proptest`, `tempfile`, `serde_json`.

## Forbidden dependencies

`rikurid`, `rikuri-ledger`, any network, async, model or provider crate.

## Known limits

- A rejection belongs to the two concepts named in the row. If one of them is later merged, a rebuild that names the survivor instead proposes a new edge for review. Nothing is accepted without a person.
- `rikurid` registers these migrations, so homes hold schema version 5 and any schema change is a new migration. A build that knows only an earlier version refuses to open such a home.
- A correction changes strength and period only. Another type or another end is another relation: reject one and create the other.
- A corrected relation cannot be deleted while its correction exists (foreign key), so a forget takes the correction first.
- A relation cannot be forgotten by itself, and a claim that stays keeps its text, also where that names what was forgotten. `rikurid` lists those claims.
- Accepting or merging a concept and superseding a claim do not record who did it here; `rikurid`'s ledger event does.
- A grant names its recipient by ID only. Whether anyone has that ID is not known, so a mistyped one is stored as it is; the owner revokes it and makes another.
- A grant names things one by one. There are no collections yet, so "everything about tea" cannot be said.
- What a grant names can be forgotten all the same. The grant then still names the ID, which leads nowhere.
- A backup made before a revocation brings the grant back as not revoked. While nothing honors a grant that changes only the list. Before Stage 6 honors one, a restore has to learn of revocations as it does of what was forgotten (ADR 0014); each grant has a deletion unit of its own, which that can use.
- The `supersedes` relation is a statement; only `supersede_claim` makes a claim superseded.

## Failure and degraded behavior

Typed `KnowledgeError`: `Invalid`, `NotFound` (missing or out of scope, indistinguishable), `Conflict`, `AlreadyExists`, `Unsupported` (`decided_in`, since there are no decisions yet), `Corrupt`, `Storage`, `Ids`. A refused operation writes nothing: validation runs before any write, and the caller's transaction rolls back on an error. Text quoted in an error is bounded.

## Health / last-success signal

N/A as a library (no state of its own between calls). `rikurid` reports the store's transaction evidence; a corrupt knowledge row surfaces as `Corrupt` and counts against store health.

```text
state / last_attempt / last_success / last_error / consecutive_failures / work_completed:
  reported through the store's health (Store::health) and rikurid's ledger_consistency component
```

## Architecture / ADR links

- Invariants: Architecture §4 invariants 2–4, §8, §21–23; PRD KNOW-012, KNOW-013, SEC-023.
- ADRs: [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md); ADR 0001 (IDs), ADR 0002 (store).

## Threat / control links

- Threat: one person's query sees, counts or cites another's knowledge. Control: scope applied inside every query before ranking and limits; foreign and missing look alike; no cross-space foreign keys. Tests: `reads_never_cross_spaces_even_with_the_same_label_and_a_huge_limit`, `a_space_outside_the_scope_looks_exactly_like_a_missing_one`, `relations_claims_and_opposition_are_scoped_too`, `a_relation_cannot_join_two_spaces`, property `each_scope_sees_exactly_its_own_rows`.
- Threat: a caller forges a scope over someone else's space. Control: `SpaceScope` has no public constructor from space IDs. Test: `a_scope_covers_only_the_spaces_the_owner_owns`.
- Threat: a rebuild or a write rewrites authorship, identity, claim text or a relation's edge. Control: immutability triggers. Tests: `every_column_is_immutable_except_the_named_ones`, `rows_cannot_be_rewritten_by_replace_either`.
- Threat: received content raises its own standing. Control: only a person's own relation starts accepted; the schema refuses an imported or derived relation that leaves `proposed` without a reviewer. Tests: `an_imported_relation_waits_for_a_person_and_survives_rebuilds`, `acceptance_needs_a_reviewer_and_a_review_cannot_be_erased`.
- Threat: a model's guess or a rebuild overwrites or resurrects a human decision. Control: review state and regeneration rules. Tests: `regeneration_keeps_human_decisions_and_never_reproposes_a_rejection`, `a_rebuild_removes_only_its_own_extractors_unreviewed_rows`, `a_mutual_relation_is_one_edge_in_either_direction`, property `a_rebuild_never_changes_a_row_or_loses_a_decision`, `only_accepted_contradictions_count_as_opposition`.
- Threat: a correction loses what it corrected, or both count. Control: the schema rules above. Tests: `a_corrected_guess_stays_crossed_out_beside_the_correction`, `correction_rules`, `the_schema_refuses_a_malformed_correction`.
- Threat: derived knowledge is less private than its sources. Control: privacy inheritance checks. Tests: `a_relation_is_at_least_as_private_as_its_endpoints`, `a_row_about_a_merged_concept_is_as_private_as_what_it_leads_to`; for evidence, `rikuri-sources`' `evidence_must_exist_in_the_same_space_and_be_no_more_private`.
- Threat: a merge or a supersession destroys history. Control: rows are never deleted by either; both are reversible or readable. Tests: `merge_is_reversible_redirects_and_deletes_nothing`, `relations_follow_a_merge_like_claims_do`, `a_long_chain_of_merges_still_resolves`, `supersession_keeps_the_old_claim_readable_with_its_period`.
- Threat: a forget takes too much, or leaves something. Control: one rule, and foreign keys that refuse a row left pointing at one that is gone. Tests: `tests/forget.rs`, property `exactly_what_the_rule_says_goes`.
- Threat: a grant opens something before there is a design for it. Control: nothing reads one. Tests: `a_grant_widens_no_scope`; through every read of the daemon, `a_grant_changes_no_other_answer` and `work_goes_on_as_if_there_were_no_grants` in `apps/rikurid/tests/grant_service.rs`, which fail when a read is added and not compared there.
- Threat: a grant is widened, revived, or shows that something more private exists. Control: the schema rules above. Tests: `the_schema_holds_the_rules_of_a_grant`, `a_grant_is_as_private_as_what_it_names`; for sources and passages, `rikuri-sources`' `a_grant_names_sources_of_its_own_space_and_is_no_less_private`.
- Threat: a corrupt or hand-edited row is trusted. Control: defensive decode. Tests: `a_corrupt_row_is_reported_as_corrupt_not_trusted`, `an_audit_reads_every_row_of_every_space`.

## Required tests

- [x] unit (input rules, wire names) — `model::tests`
- [x] shared contract suite — `tests/knowledge_contract.rs` (T01.17 and T01.18, reduced to this slice)
- [x] invariant/property — `each_scope_sees_exactly_its_own_rows`, `a_rebuild_never_changes_a_row_or_loses_a_decision`
- [x] schema refusal of rows the API never writes — `the_schema_refuses_each_malformed_row_and_accepts_the_control`, `the_schema_holds_every_limit_and_value_list`
- [x] upgrade of a version 1 store with relations in it — `a_version_1_store_upgrades_with_its_relations_unchanged`
- [ ] scale record at 1M spans and 5M relations — T01.20, with the E7 harness
- [x] through `rikurid` and the CLI, with ledger events — `apps/rikurid/tests/knowledge_service.rs`, `apps/rikurid/tests/crash_matrix.rs`, `apps/rikuri-cli/tests/t00_09_cli_matches_in_process.rs`
- [x] upgrade of a version 3 store with chains of corrections — `a_version_3_store_upgrades_with_its_corrections_unchanged`
- [x] evidence — `evidence_is_an_end_like_any_other`, `the_schema_holds_which_ends_are_evidence`, `each_type_joins_only_its_own_kinds_of_ends`; with real sources in `rikuri-sources` and `rikurid`
- [x] grants — `tests/grants.rs` (T01.19 for scopes); through the daemon `apps/rikurid/tests/grant_service.rs`

## Documentation / help entry points

[ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md); Build Records: [schema](../../docs/build-records/2026-12-10-s01-14-concept-layer-schema.md), [Knowledge Service](../../docs/build-records/2026-12-22-s01-14-knowledge-service.md), [correcting a relation](../../docs/build-records/2026-12-23-s01-14-relation-correction.md), [forgetting](../../docs/build-records/2026-12-26-s01-10-forget-knowledge.md), [evidence](../../docs/build-records/2026-12-26-s01-02-evidence-links.md), [grants](../../docs/build-records/2026-12-27-s01-15-inert-grants.md).
