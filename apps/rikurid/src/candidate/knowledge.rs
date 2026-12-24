//! Each knowledge command's exact effect (S01.14), checked before it
//! commits, as `spec.rs` does for tasks.
//!
//! The knowledge layer writes its own tables rather than the object
//! registry, so the store's write list does not show these writes. Three
//! facts stand in for it: the rows the command names as they were before it
//! ran ([`Before`], read by the kernel, not by the plan), the same rows as
//! they are now, and how many rows the whole transaction changed. When the
//! named rows are exactly right and the count allows no other, nothing else
//! was written.

use std::collections::BTreeSet;

use rikuri_domain::{
    ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, EventId, PrivacyClass, Timestamp,
};
use rikuri_knowledge::{
    self as knowledge, Alias, Claim, ClaimStatus, Concept, ConceptStatus, KnowledgeError, Node,
    Relation, RelationOrigin, RelationStatus, ReviewDecision, Space, SpaceScope,
};
use rikuri_ledger::{EVENT_SCHEMA, Event, EventStatus};
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::ledger_failure;
use super::spec::{differing, expect};
use crate::entities::Owner;
use crate::kernel::knowledge::Write;

/// A knowledge read that fails: a storage failure stays one; anything else
/// means a stored row is corrupt.
pub(crate) fn knowledge_failure(e: KnowledgeError) -> StorageError {
    match e {
        KnowledgeError::Storage(s) => s,
        other => StorageError::Corrupt {
            kind: "knowledge",
            id: "row".into(),
            reason: other.to_string(),
        },
    }
}

/// What the transaction has done, measured by the kernel.
pub(crate) struct Done<'a> {
    /// The command's idempotency key.
    pub key: &'a str,
    /// The ledger's newest sequence number when the command began.
    pub since: Option<u64>,
    /// Rows changed since then, in every table.
    pub changes: u64,
    /// Whether an idempotency record is among them.
    pub recorded: bool,
}

/// The owner, their scope and the rows a command names, before it runs.
/// Empty before `system.init`, when every knowledge command is refused.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceScope)>,
    concepts: Vec<Concept>,
    claims: Vec<Claim>,
    relation: Option<Relation>,
    aliases: Vec<Alias>,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            concepts: vec![],
            claims: vec![],
            relation: None,
            aliases: vec![],
        };
        let Some(owner) = SqliteRepository::<Owner>::new()
            .list(tx, 1)?
            .into_iter()
            .next()
            .map(|v| v.value.id)
        else {
            return Ok(before);
        };
        let scope = SpaceScope::for_owner(tx, owner).map_err(knowledge_failure)?;
        let nodes: Vec<Node> = match w {
            Write::CreateSpace { .. }
            | Write::CreateConcept { .. }
            | Write::Review { .. }
            | Write::Correct { .. } => {
                vec![]
            }
            Write::AcceptConcept { concept }
            | Write::AddAlias { concept, .. }
            | Write::Unmerge { concept } => vec![Node::Concept(*concept)],
            Write::Merge { from, into } => vec![Node::Concept(*from), Node::Concept(*into)],
            Write::CreateClaim { subjects, .. } => {
                subjects.iter().map(|s| Node::Concept(*s)).collect()
            }
            Write::Supersede { old, new } => vec![Node::Claim(*old), Node::Claim(*new)],
            Write::CreateRelation { from, to, .. } => vec![*from, *to],
        };
        for node in nodes {
            match node {
                Node::Concept(id) => before
                    .concepts
                    .extend(knowledge::get_concept(tx, &scope, id).map_err(knowledge_failure)?),
                Node::Claim(id) => before
                    .claims
                    .extend(knowledge::get_claim(tx, &scope, id).map_err(knowledge_failure)?),
            }
        }
        if let Write::Review { relation, .. } | Write::Correct { relation, .. } = w {
            before.relation =
                knowledge::get_relation(tx, &scope, *relation).map_err(knowledge_failure)?;
        }
        if let Write::AddAlias { concept, .. } = w {
            before.aliases = knowledge::aliases(tx, &scope, *concept).map_err(knowledge_failure)?;
        }
        before.owner = Some((owner, scope));
        Ok(before)
    }

    fn concept(&self, id: ConceptId) -> Option<&Concept> {
        self.concepts.iter().find(|c| c.id == id)
    }

    fn claim(&self, id: ClaimId) -> Option<&Claim> {
        self.claims.iter().find(|c| c.id == id)
    }

    /// The strictest class among the rows the command names.
    fn strictest(&self) -> PrivacyClass {
        let concepts = self.concepts.iter().map(|c| c.privacy_class);
        let claims = self.claims.iter().map(|c| c.privacy_class);
        concepts
            .chain(claims)
            .fold(PrivacyClass::Normal, PrivacyClass::combine)
    }
}

/// What a command's event, answer and row count must be.
pub(super) struct Effect {
    pub(super) event: &'static str,
    pub(super) subjects: Vec<AnyId>,
    pub(super) inputs: Vec<AnyId>,
    pub(super) results: Vec<AnyId>,
    pub(super) metadata: Value,
    /// The answer, without its event ID.
    pub(super) answer: Value,
    /// Rows of the command's own tables inserted or updated.
    pub(super) rows: usize,
}

impl Effect {
    /// Compares event `e`, which `caused_by` caused, with this effect.
    pub(super) fn compare_event(
        &self,
        owner: ActorId,
        e: &Event,
        key: &str,
        caused_by: Option<EventId>,
        problems: &mut Vec<String>,
    ) {
        // Every field is listed, so one added to `Event` later fails to compile
        // here until its spec is decided.
        let event = Event {
            seq: e.seq,
            event_id: e.event_id,
            schema_version: EVENT_SCHEMA,
            recorded_at: e.recorded_at,
            event_type: self.event.to_owned(),
            status: EventStatus::Succeeded,
            actor_id: owner,
            project_id: None,
            task_id: None,
            run_id: None,
            subject_ids: self.subjects.clone(),
            input_refs: self.inputs.clone(),
            result_refs: self.results.clone(),
            security_decision_id: None,
            cost_record_id: None,
            idempotency_key: Some(key.to_owned()),
            caused_by,
            metadata: object(self.metadata.clone()),
        };
        expect(
            problems,
            format!("{} event {}", self.event, e.event_id),
            &event,
            e,
        );
    }

    /// Compares the one event appended, the answer and the number of rows
    /// changed with this effect.
    pub(super) fn compare(
        self,
        owner: ActorId,
        e: &Event,
        done: &Done<'_>,
        answer: &Value,
        problems: &mut Vec<String>,
    ) {
        self.compare_event(owner, e, done.key, None, problems);
        self.compare_answer(1, e.event_id, done, answer, problems);
    }

    /// Compares the answer of a command whose first event is `event_id`, and
    /// the rows it changed besides its `events` events and its record.
    pub(super) fn compare_answer(
        self,
        events: usize,
        event_id: EventId,
        done: &Done<'_>,
        answer: &Value,
        problems: &mut Vec<String>,
    ) {
        let mut expected = object(self.answer);
        expected.insert("event_id".into(), json!(event_id));
        let expected = Value::Object(expected);
        if &expected != answer {
            problems.push(format!(
                "the answer differs from what the command wrote in: {}",
                differing(&expected, answer)
            ));
        }
        let rows = self.rows + events + usize::from(done.recorded);
        if u64::try_from(rows) != Ok(done.changes) {
            problems.push(format!(
                "this command changes {rows} rows with its event and record, but {} rows changed",
                done.changes
            ));
        }
    }
}

/// The problems with what knowledge command `w` wrote, appended and answers,
/// against its spec. Empty when they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    w: &Write,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let mut problems = vec![];
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let [e] = appended.as_slice() else {
        return Ok(vec![format!(
            "a knowledge command appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, scope)) = &before.owner else {
        return Ok(vec![
            "a knowledge command ran in a store with no owner".into(),
        ]);
    };
    let spec = Spec {
        tx,
        before,
        owner: *owner,
        scope,
        e,
    };
    let Some(effect) = spec.effect(w, &mut problems)? else {
        problems.push(format!(
            "this command does not name, in {} event {}, rows it could have written",
            e.event_type, e.event_id
        ));
        return Ok(problems);
    };
    effect.compare(*owner, e, done, answer, &mut problems);
    Ok(problems)
}

fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

struct Spec<'a, 't> {
    tx: &'a Tx<'t>,
    before: &'a Before,
    owner: ActorId,
    scope: &'a SpaceScope,
    e: &'a Event,
}

impl Spec<'_, '_> {
    /// The ID of the row the event says it created.
    fn created<T: std::str::FromStr<Err = rikuri_domain::IdError>>(&self) -> Option<T> {
        self.e.subject_ids.first()?.downcast().ok()
    }

    fn at(&self) -> Timestamp {
        self.e.recorded_at
    }

    /// The row as it is now must be `expected`.
    fn row<T: Serialize + PartialEq>(
        problems: &mut Vec<String>,
        id: impl Into<AnyId>,
        expected: &T,
        actual: Option<&T>,
    ) {
        let id = id.into();
        match actual {
            None => problems.push(format!("{id} is not in a space of the owner")),
            Some(actual) => expect(problems, id.to_string(), expected, actual),
        }
    }

    /// A new row's deletion unit must be its own: present, and not that of
    /// an object or of a row the command names. A unit shared with any other
    /// knowledge row is not looked for (no index; Build Record, Deferred).
    fn own_unit(
        &self,
        id: impl Into<AnyId>,
        unit: Option<DeletionUnitId>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        let shared = match unit {
            None => true,
            Some(u) => {
                deletion_unit_size(self.tx, u)? != 0
                    || self.before.concepts.iter().any(|c| c.deletion_unit == unit)
                    || self.before.claims.iter().any(|c| c.deletion_unit == unit)
                    || self.before.relation.iter().any(|r| r.deletion_unit == unit)
            }
        };
        if shared {
            problems.push(format!("{} has no deletion unit of its own", id.into()));
        }
        Ok(())
    }

    /// The class a new row must have: the one asked for, else the strictest
    /// of the rows it is about; never less strict than those.
    fn class(&self, asked: Option<PrivacyClass>, problems: &mut Vec<String>) -> PrivacyClass {
        let floor = self.before.strictest();
        let class = asked.unwrap_or(floor);
        if class < floor {
            problems.push(format!("a new row is {class} but is about {floor} rows"));
        }
        class
    }

    /// The command's effect, with the rows checked on the way; `None` when
    /// the event or the rows before do not name what the command needs.
    fn effect(
        &self,
        w: &Write,
        problems: &mut Vec<String>,
    ) -> Result<Option<Effect>, StorageError> {
        let (tx, before) = (self.tx, self.before);
        let concept = |id| knowledge::get_concept(tx, self.scope, id).map_err(knowledge_failure);
        let claim = |id| knowledge::get_claim(tx, self.scope, id).map_err(knowledge_failure);
        let relation = |id| knowledge::get_relation(tx, self.scope, id).map_err(knowledge_failure);
        let space_id = self.scope.spaces().next();
        Ok(match w {
            Write::CreateSpace { name } => {
                let Some(id) = self.created() else {
                    return Ok(None);
                };
                // read through the scope as it is now: before, it was empty
                let scope = SpaceScope::for_owner(tx, self.owner).map_err(knowledge_failure)?;
                let now = knowledge::get_space(tx, &scope, id).map_err(knowledge_failure)?;
                let expected = Space {
                    id,
                    owner: self.owner,
                    name: name.clone(),
                    created_at: self.at(),
                };
                Self::row(problems, id, &expected, now.as_ref());
                Some(Effect {
                    event: "space.created",
                    subjects: vec![id.into()],
                    inputs: vec![],
                    results: vec![id.into()],
                    metadata: json!({}),
                    answer: json!({ "space_id": id }),
                    rows: 1,
                })
            }
            Write::CreateConcept {
                label,
                language,
                status,
                privacy,
            } => {
                let (Some(id), Some(space_id)) = (self.created(), space_id) else {
                    return Ok(None);
                };
                let now = concept(id)?;
                let unit = now.as_ref().and_then(|c| c.deletion_unit);
                self.own_unit(id, unit, problems)?;
                let expected = Concept {
                    id,
                    space_id,
                    label: label.clone(),
                    language: language.clone(),
                    status: *status,
                    merged_into: None,
                    status_before_merge: None,
                    created_by: self.owner,
                    created_at: self.at(),
                    privacy_class: self.class(*privacy, problems),
                    deletion_unit: unit,
                };
                Self::row(problems, id, &expected, now.as_ref());
                Some(Effect {
                    event: "concept.created",
                    subjects: vec![id.into()],
                    inputs: vec![],
                    results: vec![id.into()],
                    metadata: json!({"space_id": space_id, "status": status}),
                    answer: json!({"concept_id": id, "status": status,
                                   "privacy_class": expected.privacy_class}),
                    rows: 1,
                })
            }
            Write::AcceptConcept { concept: id } => {
                let Some(was) = before.concept(*id) else {
                    return Ok(None);
                };
                if was.status != ConceptStatus::Candidate {
                    problems.push(format!("{id} was accepted but was {}", was.status));
                }
                let expected = Concept {
                    status: ConceptStatus::Accepted,
                    ..was.clone()
                };
                Self::row(problems, *id, &expected, concept(*id)?.as_ref());
                Some(Effect {
                    event: "concept.accepted",
                    subjects: vec![(*id).into()],
                    inputs: vec![],
                    results: vec![],
                    metadata: json!({}),
                    answer: json!({"concept_id": id, "status": expected.status}),
                    rows: 1,
                })
            }
            Write::AddAlias {
                concept: id,
                alias,
                language,
            } => {
                let Some(was) = before.concept(*id) else {
                    return Ok(None);
                };
                if was.status == ConceptStatus::Merged {
                    problems.push(format!("{id} is merged but got an alias"));
                }
                let mut expected = before.aliases.clone();
                expected.push(Alias {
                    alias: alias.clone(),
                    language: language.clone(),
                    created_by: self.owner,
                    created_at: self.at(),
                });
                expected.sort();
                let mut now = knowledge::aliases(tx, self.scope, *id).map_err(knowledge_failure)?;
                now.sort();
                if now != expected {
                    problems.push(format!(
                        "the aliases of {id} are not the earlier ones and this one"
                    ));
                }
                Self::row(problems, *id, was, concept(*id)?.as_ref());
                Some(Effect {
                    event: "concept.alias_added",
                    subjects: vec![(*id).into()],
                    inputs: vec![],
                    results: vec![],
                    metadata: json!({}),
                    answer: json!({ "concept_id": id }),
                    rows: 1,
                })
            }
            Write::Merge { from, into } => {
                let (Some(source), Some(target)) = (before.concept(*from), before.concept(*into))
                else {
                    return Ok(None);
                };
                if from == into
                    || source.status == ConceptStatus::Merged
                    || target.status == ConceptStatus::Merged
                {
                    problems.push(format!("{from} cannot be merged into {into}"));
                }
                let expected = Concept {
                    status: ConceptStatus::Merged,
                    merged_into: Some(*into),
                    status_before_merge: Some(source.status),
                    ..source.clone()
                };
                Self::row(problems, *from, &expected, concept(*from)?.as_ref());
                Some(Effect {
                    event: "concept.merged",
                    subjects: vec![(*from).into(), (*into).into()],
                    inputs: vec![],
                    results: vec![],
                    metadata: json!({}),
                    answer: json!({"concept_id": from, "merged_into": into}),
                    rows: 1,
                })
            }
            Write::Unmerge { concept: id } => {
                let Some((was, status)) = before
                    .concept(*id)
                    .and_then(|c| c.status_before_merge.map(|s| (c, s)))
                else {
                    return Ok(None);
                };
                let expected = Concept {
                    status,
                    merged_into: None,
                    status_before_merge: None,
                    ..was.clone()
                };
                Self::row(problems, *id, &expected, concept(*id)?.as_ref());
                Some(Effect {
                    event: "concept.unmerged",
                    subjects: vec![(*id).into()],
                    inputs: vec![],
                    results: vec![],
                    metadata: json!({}),
                    answer: json!({"concept_id": id, "status": status}),
                    rows: 1,
                })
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
                let (Some(id), Some(space_id)) = (self.created(), space_id) else {
                    return Ok(None);
                };
                let now = claim(id)?;
                let unit = now.as_ref().and_then(|c| c.deletion_unit);
                self.own_unit(id, unit, problems)?;
                let about: BTreeSet<ConceptId> = subjects.iter().copied().collect();
                if about.iter().any(|s| before.concept(*s).is_none()) {
                    return Ok(None);
                }
                let expected = Claim {
                    id,
                    space_id,
                    text: text.clone(),
                    claim_type: *claim_type,
                    subjects: about.iter().copied().collect(),
                    asserted_by: self.owner,
                    created_by: self.owner,
                    origin_node: None,
                    status: ClaimStatus::Active,
                    superseded_by: None,
                    confidence_permille: *confidence,
                    confidence_by: confidence.map(|_| self.owner),
                    valid_from: *valid_from,
                    valid_to: *valid_to,
                    observed_at: observed_at.unwrap_or(self.at()),
                    recorded_at: self.at(),
                    privacy_class: self.class(*privacy, problems),
                    deletion_unit: unit,
                };
                Self::row(problems, id, &expected, now.as_ref());
                Some(Effect {
                    event: "claim.created",
                    subjects: vec![id.into()],
                    inputs: about.iter().map(|s| (*s).into()).collect(),
                    results: vec![id.into()],
                    metadata: json!({ "space_id": space_id }),
                    answer: json!({"claim_id": id, "privacy_class": expected.privacy_class}),
                    rows: 1 + about.len(),
                })
            }
            Write::Supersede { old, new } => {
                let (Some(earlier), Some(later)) = (before.claim(*old), before.claim(*new)) else {
                    return Ok(None);
                };
                if old == new
                    || earlier.status != ClaimStatus::Active
                    || later.status != ClaimStatus::Active
                {
                    problems.push(format!("{old} cannot be superseded by {new}"));
                }
                let expected = Claim {
                    status: ClaimStatus::Superseded,
                    superseded_by: Some(*new),
                    ..earlier.clone()
                };
                Self::row(problems, *old, &expected, claim(*old)?.as_ref());
                Some(Effect {
                    event: "claim.superseded",
                    subjects: vec![(*old).into(), (*new).into()],
                    inputs: vec![],
                    results: vec![],
                    metadata: json!({}),
                    answer: json!({"claim_id": old, "superseded_by": new}),
                    rows: 1,
                })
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
                let (Some(id), Some(space_id)) = (self.created(), space_id) else {
                    return Ok(None);
                };
                let known = |n: &Node| match n {
                    Node::Concept(c) => before.concept(*c).is_some(),
                    Node::Claim(c) => before.claim(*c).is_some(),
                };
                if !known(from) || !known(to) {
                    return Ok(None);
                }
                let now = relation(id)?;
                let unit = now.as_ref().and_then(|r| r.deletion_unit);
                self.own_unit(id, unit, problems)?;
                let expected = Relation {
                    id,
                    space_id,
                    kind: *kind,
                    from: *from,
                    to: *to,
                    strength_permille: *strength,
                    origin: RelationOrigin::Human,
                    status: RelationStatus::Accepted,
                    asserted_by: self.owner,
                    created_by: self.owner,
                    derived_by: None,
                    reviewed_by: None,
                    reviewed_at: None,
                    valid_from: *valid_from,
                    valid_to: *valid_to,
                    created_at: self.at(),
                    privacy_class: self.class(*privacy, problems),
                    deletion_unit: unit,
                    corrects: None,
                };
                Self::row(problems, id, &expected, now.as_ref());
                let end = |n: &Node| -> AnyId {
                    match n {
                        Node::Concept(c) => (*c).into(),
                        Node::Claim(c) => (*c).into(),
                    }
                };
                Some(Effect {
                    event: "relation.created",
                    subjects: vec![id.into()],
                    inputs: vec![end(from), end(to)],
                    results: vec![id.into()],
                    metadata: json!({"space_id": space_id, "status": expected.status}),
                    answer: json!({"relation_id": id, "status": expected.status,
                                   "privacy_class": expected.privacy_class}),
                    rows: 1,
                })
            }
            Write::Review {
                relation: id,
                decision,
            } => {
                let Some(was) = &before.relation else {
                    return Ok(None);
                };
                let status = match decision {
                    ReviewDecision::Accept => RelationStatus::Accepted,
                    ReviewDecision::Reject => RelationStatus::Rejected,
                };
                if was.status == status {
                    problems.push(format!("{id} was already {status}"));
                }
                let expected = Relation {
                    status,
                    reviewed_by: Some(self.owner),
                    reviewed_at: Some(self.at()),
                    ..was.clone()
                };
                Self::row(problems, *id, &expected, relation(*id)?.as_ref());
                Some(Effect {
                    event: "relation.reviewed",
                    subjects: vec![(*id).into()],
                    inputs: vec![],
                    results: vec![],
                    metadata: json!({ "status": status }),
                    answer: json!({"relation_id": id, "status": status}),
                    rows: 1,
                })
            }
            Write::Correct {
                relation: id,
                strength,
                valid_from,
                valid_to,
            } => {
                let (Some(was), Some(new_id)) = (
                    &before.relation,
                    self.e.subject_ids.get(1).and_then(|i| i.downcast().ok()),
                ) else {
                    return Ok(None);
                };
                let crossed_out = Relation {
                    status: RelationStatus::Rejected,
                    reviewed_by: Some(self.owner),
                    reviewed_at: Some(self.at()),
                    ..was.clone()
                };
                Self::row(problems, *id, &crossed_out, relation(*id)?.as_ref());
                let now = relation(new_id)?;
                let unit = now.as_ref().and_then(|r| r.deletion_unit);
                self.own_unit(new_id, unit, problems)?;
                let expected = Relation {
                    id: new_id,
                    space_id: was.space_id,
                    kind: was.kind,
                    from: was.from,
                    to: was.to,
                    strength_permille: strength.of(was.strength_permille),
                    origin: RelationOrigin::Human,
                    status: RelationStatus::Accepted,
                    asserted_by: self.owner,
                    created_by: self.owner,
                    derived_by: None,
                    reviewed_by: None,
                    reviewed_at: None,
                    valid_from: valid_from.of(was.valid_from),
                    valid_to: valid_to.of(was.valid_to),
                    created_at: self.at(),
                    privacy_class: was.privacy_class,
                    deletion_unit: unit,
                    corrects: Some(*id),
                };
                Self::row(problems, new_id, &expected, now.as_ref());
                Some(Effect {
                    event: "relation.corrected",
                    subjects: vec![(*id).into(), new_id.into()],
                    inputs: vec![],
                    results: vec![new_id.into()],
                    metadata: json!({}),
                    answer: json!({"relation_id": new_id, "corrects": id,
                                   "status": expected.status}),
                    rows: 2,
                })
            }
        })
    }
}
