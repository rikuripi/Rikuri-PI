//! Stub: every operation refuses. Replaced by the implementation in the next
//! commit (red commit, AGENTS.md §5: the integration tests fail as
//! assertions, not as compile errors).

use rikuri_domain::{ActorId, ClaimId, ConceptId, IdSource, RelationId, SpaceId, Timestamp};
use rikuri_storage::Tx;

use crate::{
    Alias, Claim, Concept, KnowledgeError, NewClaim, NewConcept, NewRelation, Node, Opposing,
    Regeneration, Relation, ReviewDecision, Space, SpaceScope,
};

fn stub<T>() -> Result<T, KnowledgeError> {
    Err(KnowledgeError::Unsupported("not implemented".into()))
}

pub fn create_personal_space(
    _tx: &Tx<'_>,
    _ids: &dyn IdSource,
    _now: Timestamp,
    _owner: ActorId,
    _name: &str,
) -> Result<Space, KnowledgeError> {
    stub()
}

pub fn get_space(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _id: SpaceId,
) -> Result<Option<Space>, KnowledgeError> {
    stub()
}

pub fn create_concept(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _ids: &dyn IdSource,
    _now: Timestamp,
    _new: &NewConcept<'_>,
) -> Result<Concept, KnowledgeError> {
    stub()
}

pub fn get_concept(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _id: ConceptId,
) -> Result<Option<Concept>, KnowledgeError> {
    stub()
}

pub fn list_concepts(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _limit: u32,
) -> Result<Vec<Concept>, KnowledgeError> {
    stub()
}

pub fn accept_concept(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _id: ConceptId,
) -> Result<Concept, KnowledgeError> {
    stub()
}

pub fn add_alias(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _now: Timestamp,
    _concept: ConceptId,
    _alias: &str,
    _language: &str,
) -> Result<(), KnowledgeError> {
    stub()
}

pub fn aliases(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _concept: ConceptId,
) -> Result<Vec<Alias>, KnowledgeError> {
    stub()
}

pub fn find_concepts(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _text: &str,
    _limit: u32,
) -> Result<Vec<Concept>, KnowledgeError> {
    stub()
}

pub fn merge_concepts(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _from: ConceptId,
    _into: ConceptId,
) -> Result<(), KnowledgeError> {
    stub()
}

pub fn unmerge_concept(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _from: ConceptId,
) -> Result<(), KnowledgeError> {
    stub()
}

pub fn resolve_concept(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _id: ConceptId,
) -> Result<Option<ConceptId>, KnowledgeError> {
    stub()
}

pub fn create_claim(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _ids: &dyn IdSource,
    _now: Timestamp,
    _new: &NewClaim<'_>,
) -> Result<Claim, KnowledgeError> {
    stub()
}

pub fn get_claim(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _id: ClaimId,
) -> Result<Option<Claim>, KnowledgeError> {
    stub()
}

pub fn list_claims(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _limit: u32,
) -> Result<Vec<Claim>, KnowledgeError> {
    stub()
}

pub fn claims_about(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _concept: ConceptId,
    _limit: u32,
) -> Result<Vec<Claim>, KnowledgeError> {
    stub()
}

pub fn supersede_claim(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _old: ClaimId,
    _new: ClaimId,
) -> Result<(), KnowledgeError> {
    stub()
}

pub fn add_relation(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _ids: &dyn IdSource,
    _now: Timestamp,
    _new: &NewRelation<'_>,
) -> Result<Relation, KnowledgeError> {
    stub()
}

pub fn get_relation(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _id: RelationId,
) -> Result<Option<Relation>, KnowledgeError> {
    stub()
}

pub fn relations_of(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _node: Node,
    _limit: u32,
) -> Result<Vec<Relation>, KnowledgeError> {
    stub()
}

pub fn review_relation(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _now: Timestamp,
    _id: RelationId,
    _decision: ReviewDecision,
    _reviewer: ActorId,
) -> Result<Relation, KnowledgeError> {
    stub()
}

pub fn opposing_claims(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _claim: ClaimId,
) -> Result<Vec<Opposing>, KnowledgeError> {
    stub()
}

pub fn regenerate_derived(
    _tx: &Tx<'_>,
    _scope: &SpaceScope,
    _ids: &dyn IdSource,
    _now: Timestamp,
    _space: SpaceId,
    _derived_by: &str,
    _proposals: &[NewRelation<'_>],
) -> Result<Regeneration, KnowledgeError> {
    stub()
}
