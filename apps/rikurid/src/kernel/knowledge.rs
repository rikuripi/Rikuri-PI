//! The Knowledge Service: the kernel's commands over `rikuri-knowledge`
//! (Stage Plan S01.14, ADR 0017).
//!
//! Every command runs for the owner and through the owner's `SpaceScope`,
//! built from stored ownership inside the command's own transaction; a caller
//! names neither a space nor an author. Writes take the same one-transaction
//! path as every other command (`Kernel::consequential`). Each appends one
//! event that carries IDs and small facts, never the owner's words.

use std::collections::BTreeSet;

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode};
use rikuri_domain::{
    ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, RelationId, SpaceId,
    Timestamp,
};
use rikuri_knowledge::{
    self as knowledge, Claim, ClaimType, ConceptStatus, Correction, Forget, KnowledgeError,
    NewClaim, NewConcept, NewRelation, Node, Relation, RelationOrigin, RelationStatus,
    RelationType, ReviewDecision, SpaceScope,
};
use rikuri_ledger::{IdempotencyKey, IdempotencyRecord, NewEvent};
use rikuri_sources::{self as sources, Source, SourceError};
use rikuri_storage::Tx;
use serde_json::{Value, json};

use super::{Fail, Kernel, Planned, id_failure, invalid, not_initialized, owner, storage_error};

/// The most rows a list returns; `truncated` says when there are more.
pub(super) const MAX_LISTED: u32 = 200;

/// The language of text whose language nobody stated (BCP 47).
const UNDETERMINED: &str = "und";

/// The words of a request that its idempotency record must not remember.
pub(super) const WORDS: &[&str] = &["label", "alias", "text"];

/// A knowledge write, parsed from its request. The plan and the candidate
/// spec both start from this, so neither has to trust the other.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Write {
    CreateSpace {
        name: String,
    },
    CreateConcept {
        label: String,
        language: String,
        status: ConceptStatus,
        privacy: Option<PrivacyClass>,
    },
    AcceptConcept {
        concept: ConceptId,
    },
    DeprecateConcept {
        concept: ConceptId,
    },
    AddAlias {
        concept: ConceptId,
        alias: String,
        language: String,
    },
    Merge {
        from: ConceptId,
        into: ConceptId,
    },
    Unmerge {
        concept: ConceptId,
    },
    CreateClaim {
        text: String,
        claim_type: ClaimType,
        subjects: Vec<ConceptId>,
        confidence: Option<u16>,
        valid_from: Option<Timestamp>,
        valid_to: Option<Timestamp>,
        observed_at: Option<Timestamp>,
        privacy: Option<PrivacyClass>,
    },
    Supersede {
        old: ClaimId,
        new: ClaimId,
    },
    CreateRelation {
        kind: RelationType,
        from: Node,
        to: Node,
        strength: Option<u16>,
        valid_from: Option<Timestamp>,
        valid_to: Option<Timestamp>,
        privacy: Option<PrivacyClass>,
    },
    Review {
        relation: RelationId,
        decision: ReviewDecision,
    },
    Correct {
        relation: RelationId,
        strength: Change<u16>,
        valid_from: Change<Timestamp>,
        valid_to: Change<Timestamp>,
    },
    Forget(Forget),
}

/// What a correction does to one value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Change<T> {
    Keep,
    Clear,
    Set(T),
}

impl<T> Change<T> {
    /// The value after the change, given the one before.
    pub(crate) fn of(self, before: Option<T>) -> Option<T> {
        match self {
            Change::Keep => before,
            Change::Clear => None,
            Change::Set(v) => Some(v),
        }
    }
}

/// A value from a fixed list, or a refusal that says what the list is.
pub(super) fn word<T: std::str::FromStr + Copy>(
    field: &str,
    text: &str,
    all: &[T],
    name: fn(T) -> &'static str,
) -> Result<T, Fail> {
    text.parse().map_err(|_| {
        let names: Vec<&str> = all.iter().map(|v| name(*v)).collect();
        invalid(format!(
            "{field} \"{}\" is not one of: {}",
            rikuri_domain::bounded(text),
            names.join(", ")
        ))
        .into()
    })
}

/// An ID that must name something a relation can join.
fn node(field: &str, id: AnyId) -> Result<Node, Fail> {
    let refused = || {
        let must = "must be a concept, claim, span or source ID";
        invalid(format!("{field} {must}, got {id}")).into()
    };
    Node::of(id).ok_or_else(refused)
}

/// Spaces around a name are typing, not meaning, and would hide the concept
/// from an exact lookup.
fn trimmed(text: &str) -> String {
    text.trim().to_owned()
}

fn language(given: Option<String>) -> String {
    given.unwrap_or_else(|| UNDETERMINED.to_owned())
}

impl From<api::SpaceCreate> for Write {
    fn from(p: api::SpaceCreate) -> Write {
        Write::CreateSpace {
            name: trimmed(&p.name),
        }
    }
}

impl From<api::ConceptCreate> for Write {
    fn from(p: api::ConceptCreate) -> Write {
        Write::CreateConcept {
            label: trimmed(&p.label),
            language: language(p.language),
            status: if p.candidate == Some(true) {
                ConceptStatus::Candidate
            } else {
                ConceptStatus::Accepted
            },
            privacy: p.privacy_class,
        }
    }
}

impl From<api::ConceptAlias> for Write {
    fn from(p: api::ConceptAlias) -> Write {
        Write::AddAlias {
            concept: p.concept_id,
            alias: trimmed(&p.alias),
            language: language(p.language),
        }
    }
}

impl From<api::ConceptMerge> for Write {
    fn from(p: api::ConceptMerge) -> Write {
        Write::Merge {
            from: p.from,
            into: p.into,
        }
    }
}

impl From<api::ClaimSupersede> for Write {
    fn from(p: api::ClaimSupersede) -> Write {
        Write::Supersede {
            old: p.old_claim_id,
            new: p.new_claim_id,
        }
    }
}

pub(super) fn claim(p: api::ClaimCreate) -> Result<Write, Fail> {
    Ok(Write::CreateClaim {
        text: trimmed(&p.text),
        claim_type: word(
            "claim_type",
            &p.claim_type,
            ClaimType::ALL,
            ClaimType::as_str,
        )?,
        subjects: p.subjects,
        confidence: p.confidence_permille,
        valid_from: p.valid_from,
        valid_to: p.valid_to,
        observed_at: p.observed_at,
        privacy: p.privacy_class,
    })
}

pub(super) fn relation(p: api::RelationCreate) -> Result<Write, Fail> {
    Ok(Write::CreateRelation {
        kind: word(
            "relation_type",
            &p.relation_type,
            RelationType::ALL,
            RelationType::as_str,
        )?,
        from: node("from", p.from)?,
        to: node("to", p.to)?,
        strength: p.strength_permille,
        valid_from: p.valid_from,
        valid_to: p.valid_to,
        privacy: p.privacy_class,
    })
}

pub(super) fn review(p: api::RelationReview) -> Result<Write, Fail> {
    Ok(Write::Review {
        relation: p.relation_id,
        decision: word(
            "decision",
            &p.decision,
            ReviewDecision::ALL,
            ReviewDecision::as_str,
        )?,
    })
}

pub(super) fn correct(p: api::RelationCorrect) -> Result<Write, Fail> {
    const NAMES: [&str; 3] = ["strength_permille", "valid_from", "valid_to"];
    if let Some(unknown) = p.clear.iter().find(|c| !NAMES.contains(&c.as_str())) {
        return Err(invalid(format!(
            "clear \"{}\" is not one of: {}",
            rikuri_domain::bounded(unknown),
            NAMES.join(", ")
        ))
        .into());
    }
    fn change<T>(p: &[String], name: &str, value: Option<T>) -> Result<Change<T>, Fail> {
        match (value, p.iter().any(|c| c == name)) {
            (Some(_), true) => Err(invalid(format!("{name} is both given and cleared")).into()),
            (Some(v), false) => Ok(Change::Set(v)),
            (None, true) => Ok(Change::Clear),
            (None, false) => Ok(Change::Keep),
        }
    }
    let [strength, from, to] = NAMES;
    Ok(Write::Correct {
        relation: p.relation_id,
        strength: change(&p.clear, strength, p.strength_permille)?,
        valid_from: change(&p.clear, from, p.valid_from)?,
        valid_to: change(&p.clear, to, p.valid_to)?,
    })
}

impl From<KnowledgeError> for Fail {
    fn from(e: KnowledgeError) -> Fail {
        let code = match e {
            KnowledgeError::Storage(s) => return Fail::Api(storage_error(s)),
            KnowledgeError::Ids(i) => return id_failure(i),
            KnowledgeError::Invalid(_) | KnowledgeError::Unsupported(_) => {
                ErrorCode::InvalidRequest
            }
            KnowledgeError::NotFound { .. } => ErrorCode::NotFound,
            KnowledgeError::Conflict(_) | KnowledgeError::AlreadyExists(_) => {
                ErrorCode::InvalidState
            }
            KnowledgeError::Corrupt(_) => ErrorCode::StorageFailure,
        };
        Fail::Api(ApiError::new(code, e.to_string()))
    }
}

/// Whether a retry of `w` carries the words its first run stored. Once they
/// are forgotten nothing is left to compare, and the answer is yes.
pub(super) fn same_words(tx: &Tx<'_>, record: &IdempotencyRecord, w: &Write) -> Result<bool, Fail> {
    fn answered<T: serde::de::DeserializeOwned>(
        record: &IdempotencyRecord,
        field: &str,
    ) -> Result<T, Fail> {
        serde_json::from_value(record.response[field].clone()).map_err(|_| {
            ApiError::new(
                ErrorCode::Internal,
                format!("a stored answer has no {field}"),
            )
            .into()
        })
    }
    let scope = owner_scope(tx)?.1;
    Ok(match w {
        Write::CreateConcept { label, .. } => {
            let id = answered(record, "concept_id")?;
            knowledge::get_concept(tx, &scope, id)?.is_none_or(|c| c.label == *label)
        }
        // the answer cannot say which name it was, only when it was added
        Write::AddAlias { concept, alias, .. } => {
            knowledge::get_concept(tx, &scope, *concept)?.is_none()
                || knowledge::aliases(tx, &scope, *concept)?
                    .iter()
                    .any(|a| a.alias == *alias && a.created_at == record.recorded_at)
        }
        Write::CreateClaim { text, .. } => {
            let id = answered(record, "claim_id")?;
            knowledge::get_claim(tx, &scope, id)?.is_none_or(|c| c.text == *text)
        }
        _ => true,
    })
}

pub(super) fn not_found(kind: &'static str) -> Fail {
    KnowledgeError::NotFound { kind }.into()
}

/// The owner and the scope of everything they own.
pub(super) fn owner_scope(tx: &Tx<'_>) -> Result<(ActorId, SpaceScope), Fail> {
    let owner = owner(tx)?.ok_or_else(not_initialized)?.id;
    Ok((owner, SpaceScope::for_owner(tx, owner)?))
}

/// The owner's personal space, which every command but `space.create` needs.
pub(super) fn personal_space(scope: &SpaceScope) -> Result<SpaceId, Fail> {
    scope.spaces().next().ok_or_else(|| {
        ApiError::new(
            ErrorCode::InvalidState,
            "there is no knowledge space yet; run `rikuri space create` first",
        )
        .into()
    })
}

/// The source that `node` is, or is a passage of; none for a concept or claim.
pub(crate) fn source_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    node: Node,
) -> Result<Option<Source>, SourceError> {
    let id = match node {
        Node::Concept(_) | Node::Claim(_) => return Ok(None),
        Node::Span(id) => sources::get_span(tx, scope, id)?.source_id,
        Node::Source(id) => id,
    };
    sources::get_source(tx, scope, id).map(Some)
}

/// The strictest class among `nodes` (`normal` when there are none): what a
/// row about them inherits.
pub(super) fn strictest(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    nodes: &[Node],
) -> Result<PrivacyClass, Fail> {
    let mut class = PrivacyClass::Normal;
    for n in nodes {
        class = class.combine(match *n {
            Node::Concept(id) => {
                knowledge::get_concept(tx, scope, id)?
                    .ok_or_else(|| not_found("concept"))?
                    .privacy_class
            }
            Node::Claim(id) => {
                knowledge::get_claim(tx, scope, id)?
                    .ok_or_else(|| not_found("claim"))?
                    .privacy_class
            }
            Node::Span(_) | Node::Source(_) => {
                source_of(tx, scope, *n)?
                    .ok_or_else(|| not_found("source"))?
                    .privacy_class
            }
        });
    }
    Ok(class)
}

/// What a new claim or relation about `nodes` inherits: [`strictest`], and for
/// a concept also the class of those it was merged into since.
fn inherited(tx: &Tx<'_>, scope: &SpaceScope, nodes: &[Node]) -> Result<PrivacyClass, Fail> {
    let mut class = strictest(tx, scope, nodes)?;
    for n in nodes {
        if let Node::Concept(id) = *n {
            let about = knowledge::class_about(tx, scope, id)?;
            class = class.combine(about.ok_or_else(|| not_found("concept"))?);
        }
    }
    Ok(class)
}

/// Refuses a node that is not in the scope: a mistyped ID is an error, not
/// an empty list.
fn require(tx: &Tx<'_>, scope: &SpaceScope, node: Node) -> Result<(), Fail> {
    strictest(tx, scope, &[node]).map(|_| ())
}

/// An event's references: what it is about, what it was made from, and what
/// it created.
pub(super) fn about(
    e: &mut NewEvent,
    subjects: Vec<AnyId>,
    inputs: Vec<AnyId>,
    results: Vec<AnyId>,
) {
    e.subject_ids = subjects;
    e.input_refs = inputs;
    e.result_refs = results;
}

impl Kernel {
    /// Carries out `w` in the command's transaction and says what it did.
    pub(super) fn plan_knowledge(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        w: &Write,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        if let Write::Forget(what) = w {
            return self.plan_forget(tx, now, key, what);
        }
        let (owner, scope) = owner_scope(tx)?;
        let ids = self.ids.as_ref();
        let event = |kind: &str| self.new_event(kind, owner, key);
        // a unit of its own, so forgetting this row forgets nothing else
        let unit = || DeletionUnitId::generate(ids).map_err(id_failure);
        if let Write::CreateSpace { name } = w {
            let space = knowledge::create_personal_space(tx, ids, now, owner, name)?;
            let mut e = event("space.created")?;
            about(&mut e, vec![space.id.into()], vec![], vec![space.id.into()]);
            return Ok(Planned {
                result: json!({"space_id": space.id, "event_id": e.event_id}),
                events: vec![e],
            });
        }
        let space_id = personal_space(&scope)?;
        let (result, e) = match w {
            Write::CreateSpace { .. } | Write::Forget(_) => {
                return Err(ApiError::new(ErrorCode::Internal, "handled above").into());
            }
            Write::CreateConcept {
                label,
                language,
                status,
                privacy,
            } => {
                let c = knowledge::create_concept(
                    tx,
                    &scope,
                    ids,
                    now,
                    &NewConcept {
                        space_id,
                        label,
                        language,
                        status: *status,
                        created_by: owner,
                        privacy_class: privacy.unwrap_or(PrivacyClass::Normal),
                        deletion_unit: Some(unit()?),
                    },
                )?;
                let mut e = event("concept.created")?;
                about(&mut e, vec![c.id.into()], vec![], vec![c.id.into()]);
                e.metadata.insert("space_id".into(), json!(space_id));
                e.metadata.insert("status".into(), json!(c.status));
                (
                    json!({"concept_id": c.id, "status": c.status,
                           "privacy_class": c.privacy_class, "event_id": e.event_id}),
                    e,
                )
            }
            Write::AcceptConcept { concept } | Write::DeprecateConcept { concept } => {
                let (c, kind) = if matches!(w, Write::AcceptConcept { .. }) {
                    let c = knowledge::accept_concept(tx, &scope, *concept)?;
                    (c, "concept.accepted")
                } else {
                    let c = knowledge::deprecate_concept(tx, &scope, *concept)?;
                    (c, "concept.deprecated")
                };
                let mut e = event(kind)?;
                about(&mut e, vec![c.id.into()], vec![], vec![]);
                (
                    json!({"concept_id": c.id, "status": c.status, "event_id": e.event_id}),
                    e,
                )
            }
            Write::AddAlias {
                concept,
                alias,
                language,
            } => {
                knowledge::add_alias(tx, &scope, now, *concept, alias, language, owner)?;
                let mut e = event("concept.alias_added")?;
                about(&mut e, vec![(*concept).into()], vec![], vec![]);
                (json!({"concept_id": concept, "event_id": e.event_id}), e)
            }
            Write::Merge { from, into } => {
                knowledge::merge_concepts(tx, &scope, *from, *into)?;
                let mut e = event("concept.merged")?;
                about(&mut e, vec![(*from).into(), (*into).into()], vec![], vec![]);
                (
                    json!({"concept_id": from, "merged_into": into, "event_id": e.event_id}),
                    e,
                )
            }
            Write::Unmerge { concept } => {
                knowledge::unmerge_concept(tx, &scope, *concept)?;
                let c = knowledge::get_concept(tx, &scope, *concept)?
                    .ok_or_else(|| not_found("concept"))?;
                let mut e = event("concept.unmerged")?;
                about(&mut e, vec![c.id.into()], vec![], vec![]);
                (
                    json!({"concept_id": c.id, "status": c.status, "event_id": e.event_id}),
                    e,
                )
            }
            Write::CreateClaim {
                text,
                claim_type,
                subjects,
                confidence,
                valid_from,
                valid_to,
                observed_at,
                privacy,
            } => {
                let nodes: Vec<Node> = subjects.iter().map(|s| Node::Concept(*s)).collect();
                let inherited = inherited(tx, &scope, &nodes)?;
                let c = knowledge::create_claim(
                    tx,
                    &scope,
                    ids,
                    now,
                    &NewClaim {
                        space_id,
                        text,
                        claim_type: *claim_type,
                        subjects,
                        asserted_by: owner,
                        created_by: owner,
                        origin_node: None,
                        confidence_permille: *confidence,
                        confidence_by: confidence.map(|_| owner),
                        valid_from: *valid_from,
                        valid_to: *valid_to,
                        observed_at: observed_at.unwrap_or(now),
                        privacy_class: privacy.unwrap_or(inherited),
                        deletion_unit: Some(unit()?),
                    },
                )?;
                let mut e = event("claim.created")?;
                let subjects = c.subjects.iter().map(|s| (*s).into()).collect();
                about(&mut e, vec![c.id.into()], subjects, vec![c.id.into()]);
                e.metadata.insert("space_id".into(), json!(space_id));
                (
                    json!({"claim_id": c.id, "privacy_class": c.privacy_class,
                           "event_id": e.event_id}),
                    e,
                )
            }
            Write::Supersede { old, new } => {
                knowledge::supersede_claim(tx, &scope, *old, *new)?;
                let mut e = event("claim.superseded")?;
                about(&mut e, vec![(*old).into(), (*new).into()], vec![], vec![]);
                (
                    json!({"claim_id": old, "superseded_by": new, "event_id": e.event_id}),
                    e,
                )
            }
            Write::CreateRelation {
                kind,
                from,
                to,
                strength,
                valid_from,
                valid_to,
                privacy,
            } => {
                let inherited = inherited(tx, &scope, &[*from, *to])?;
                let class = privacy.unwrap_or(inherited);
                // rikuri-knowledge says so of concepts and claims only
                if class < inherited {
                    let than = format!("({class}) than its ends ({inherited})");
                    return Err(invalid(format!("a relation cannot be less private {than}")).into());
                }
                for end in [*from, *to] {
                    let source = source_of(tx, &scope, end)?;
                    if source.is_some_and(|s| s.forgotten_at.is_some()) {
                        let why = format!("{} was forgotten, so it is no evidence", end.id());
                        return Err(ApiError::new(ErrorCode::InvalidState, why).into());
                    }
                }
                let r = knowledge::add_relation(
                    tx,
                    &scope,
                    ids,
                    now,
                    &NewRelation {
                        space_id,
                        kind: *kind,
                        from: *from,
                        to: *to,
                        strength_permille: *strength,
                        origin: RelationOrigin::Human,
                        asserted_by: owner,
                        created_by: owner,
                        derived_by: None,
                        valid_from: *valid_from,
                        valid_to: *valid_to,
                        privacy_class: class,
                        deletion_unit: Some(unit()?),
                    },
                )?;
                let mut e = event("relation.created")?;
                let ends = vec![r.from.id(), r.to.id()];
                about(&mut e, vec![r.id.into()], ends, vec![r.id.into()]);
                e.metadata.insert("space_id".into(), json!(space_id));
                e.metadata.insert("status".into(), json!(r.status));
                (
                    json!({"relation_id": r.id, "status": r.status,
                           "privacy_class": r.privacy_class, "event_id": e.event_id}),
                    e,
                )
            }
            Write::Review { relation, decision } => {
                let r = knowledge::review_relation(tx, &scope, now, *relation, *decision, owner)?;
                let mut e = event("relation.reviewed")?;
                about(&mut e, vec![r.id.into()], vec![], vec![]);
                e.metadata.insert("status".into(), json!(r.status));
                (
                    json!({"relation_id": r.id, "status": r.status, "event_id": e.event_id}),
                    e,
                )
            }
            Write::Correct {
                relation,
                strength,
                valid_from,
                valid_to,
            } => {
                let was = knowledge::get_relation(tx, &scope, *relation)?
                    .ok_or_else(|| not_found("relation"))?;
                let (old, new) = knowledge::correct_relation(
                    tx,
                    &scope,
                    ids,
                    now,
                    was.id,
                    &Correction {
                        strength_permille: strength.of(was.strength_permille),
                        valid_from: valid_from.of(was.valid_from),
                        valid_to: valid_to.of(was.valid_to),
                        corrected_by: owner,
                        deletion_unit: Some(unit()?),
                    },
                )?;
                let mut e = event("relation.corrected")?;
                about(
                    &mut e,
                    vec![old.id.into(), new.id.into()],
                    vec![],
                    vec![new.id.into()],
                );
                (
                    json!({"relation_id": new.id, "corrects": old.id, "status": new.status,
                           "event_id": e.event_id}),
                    e,
                )
            }
        };
        Ok(Planned {
            result,
            events: vec![e],
        })
    }
}

// --------------------------------------------------------------- reads

pub(super) fn listed(limit: u32) -> Result<u32, Fail> {
    if (1..=MAX_LISTED).contains(&limit) {
        Ok(limit)
    } else {
        Err(invalid(format!("limit must be 1–{MAX_LISTED}")).into())
    }
}

/// `rows`, fetched with one more than `limit`, as a list that says whether
/// it is complete.
pub(super) fn page<T: serde::Serialize>(name: &str, mut rows: Vec<T>, limit: u32) -> Value {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let truncated = rows.len() > limit;
    rows.truncate(limit);
    json!({name: rows, "truncated": truncated})
}

pub(super) fn show_space(tx: &Tx<'_>) -> Result<Value, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let space = match scope.spaces().next() {
        Some(id) => knowledge::get_space(tx, &scope, id)?,
        None => None,
    };
    Ok(json!({ "space": space }))
}

/// A concept with its aliases, and `current`: the concept that stands for it
/// after any merge (itself when it is not merged).
pub(super) fn show_concept(tx: &Tx<'_>, p: &api::ConceptRef) -> Result<Value, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let concept =
        knowledge::get_concept(tx, &scope, p.concept_id)?.ok_or_else(|| not_found("concept"))?;
    Ok(json!({
        "concept": concept,
        "aliases": knowledge::aliases(tx, &scope, p.concept_id)?,
        "current": knowledge::resolve_concept(tx, &scope, p.concept_id)?,
    }))
}

pub(super) fn find_concepts(tx: &Tx<'_>, p: &api::ConceptFind) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let (_, scope) = owner_scope(tx)?;
    let found = knowledge::find_concepts(tx, &scope, p.text.trim(), limit + 1)?;
    Ok(page("concepts", found, limit))
}

pub(super) fn list_concepts(tx: &Tx<'_>, p: &api::ListLimit) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let (_, scope) = owner_scope(tx)?;
    let all = knowledge::list_concepts(tx, &scope, limit + 1)?;
    Ok(page("concepts", all, limit))
}

/// A claim with the claims an accepted `contradicts` relation sets against
/// it, and the accepted relations that join it to a source or a passage.
pub(super) fn show_claim(tx: &Tx<'_>, p: &api::ClaimRef) -> Result<Value, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let claim = knowledge::get_claim(tx, &scope, p.claim_id)?.ok_or_else(|| not_found("claim"))?;
    let mut shown = page(
        "opposing",
        knowledge::opposing_claims(tx, &scope, p.claim_id)?,
        MAX_LISTED,
    );
    let mut evidence = vec![];
    for r in knowledge::relations_of(tx, &scope, Node::Claim(claim.id), u32::MAX)? {
        let end = if r.from.is_evidence() { r.from } else { r.to };
        if r.status == RelationStatus::Accepted
            && let Some(source) = source_of(tx, &scope, end)?
        {
            evidence.push(json!({"relation": r, "source_id": source.id,
                                 "forgotten_at": source.forgotten_at}));
        }
    }
    let evidence = page("evidence", evidence, MAX_LISTED);
    if evidence["truncated"] == json!(true) {
        shown["truncated"] = json!(true);
    }
    shown["evidence"] = evidence["evidence"].clone();
    shown["claim"] = json!(claim);
    Ok(shown)
}

/// The relations of `node`, oldest first; of a source, also those of its
/// passages.
fn relations_with(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    node: Node,
    limit: u32,
) -> Result<Vec<Relation>, Fail> {
    let mut all = knowledge::relations_of(tx, scope, node, limit)?;
    if let Node::Source(id) = node {
        for span in sources::spans_of(tx, scope, id)? {
            all.extend(knowledge::relations_of(
                tx,
                scope,
                Node::Span(span.id),
                limit,
            )?);
        }
        all.sort_by_key(|r| r.id);
        all.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    }
    Ok(all)
}

/// The claims joined to the source whose text is in `unit`, or to a passage
/// of it, by a relation nobody rejected. The owner's choice, 2026-12-26: they
/// stay when the source is forgotten, and are listed.
pub(super) fn claims_resting_on(tx: &Tx<'_>, unit: DeletionUnitId) -> Result<Vec<Claim>, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let Some(source) = sources::source_of_unit(tx, &scope, unit)? else {
        return Ok(vec![]);
    };
    let mut ids = BTreeSet::new();
    for r in relations_with(tx, &scope, Node::Source(source.id), u32::MAX)? {
        if r.status != RelationStatus::Rejected {
            ids.extend([r.from, r.to].iter().filter_map(|n| match n {
                Node::Claim(id) => Some(*id),
                _ => None,
            }));
        }
    }
    let mut claims = vec![];
    for id in ids {
        claims.extend(knowledge::get_claim(tx, &scope, id)?);
    }
    Ok(claims)
}

pub(super) fn list_claims(tx: &Tx<'_>, p: &api::ClaimList) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let (_, scope) = owner_scope(tx)?;
    let claims = match p.concept_id {
        None => knowledge::list_claims(tx, &scope, limit + 1)?,
        Some(concept) => {
            require(tx, &scope, Node::Concept(concept))?;
            knowledge::claims_about(tx, &scope, concept, limit + 1)?
        }
    };
    Ok(page("claims", claims, limit))
}

pub(super) fn show_relation(tx: &Tx<'_>, p: &api::RelationRef) -> Result<Value, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let relation =
        knowledge::get_relation(tx, &scope, p.relation_id)?.ok_or_else(|| not_found("relation"))?;
    let corrected_by = knowledge::correction_of(tx, &scope, relation.id)?;
    Ok(json!({"relation": relation, "corrected_by": corrected_by}))
}

pub(super) fn list_relations(tx: &Tx<'_>, p: &api::RelationList) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let of = node("of", p.of)?;
    let (_, scope) = owner_scope(tx)?;
    require(tx, &scope, of)?;
    let relations = relations_with(tx, &scope, of, limit + 1)?;
    Ok(page("relations", relations, limit))
}
