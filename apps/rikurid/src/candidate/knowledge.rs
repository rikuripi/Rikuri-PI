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

use std::collections::{BTreeMap, BTreeSet};

use rikuri_content::{self as content, ItemRow, UnitRow};
use rikuri_domain::{
    ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, EventId, PrivacyClass, Timestamp,
};
use rikuri_knowledge::{
    self as knowledge, Alias, Claim, ClaimStatus, Concept, ConceptStatus, Forget, Forgetting,
    KnowledgeError, Node, Relation, RelationOrigin, RelationStatus, ReviewDecision, Space,
    SpaceScope,
};
use rikuri_ledger::{EVENT_SCHEMA, Event, EventStatus};
use rikuri_sources::{Source, SourceError};
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::content::{content_failure, forgotten, rows};
use super::ledger_failure;
use super::sources::source_failure;
use super::spec::{differing, expect};
use crate::entities::{Owner, ProjectionEdit};
use crate::kernel::forget::{asked, event_of};
use crate::kernel::knowledge::{Write, source_of};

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

/// The scope of everything the owner owns; none before `system.init`.
pub(crate) fn scope(tx: &Tx<'_>) -> Result<Option<SpaceScope>, StorageError> {
    let owner = SqliteRepository::<Owner>::new().list(tx, 1)?;
    let scope = |id| SpaceScope::for_owner(tx, id).map_err(knowledge_failure);
    owner.first().map(|v| scope(v.value.id)).transpose()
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
    /// The strictest class of the concepts that the concepts a new claim or
    /// relation names were merged into.
    merged_into: PrivacyClass,
    claims: Vec<Claim>,
    /// Sources and passages, each with its source.
    evidence: Vec<(Node, Source)>,
    relation: Option<Relation>,
    aliases: Vec<Alias>,
    forget: Option<BeforeForget>,
}

/// What a forget takes and changes, as it is before.
struct BeforeForget {
    rows: Forgetting,
    /// How many names the concepts have besides their labels.
    aliases: usize,
    /// The kept edits of the pages that go.
    edits: Vec<(UnitRow, Vec<ItemRow>)>,
}

impl BeforeForget {
    /// None if there is no such row, which the plan refuses.
    fn read(
        tx: &Tx<'_>,
        scope: &SpaceScope,
        what: &Forget,
    ) -> Result<Option<BeforeForget>, StorageError> {
        let rows = match knowledge::to_forget(tx, scope, what) {
            Err(KnowledgeError::NotFound { .. }) => return Ok(None),
            other => other.map_err(knowledge_failure)?,
        };
        let mut aliases = 0;
        for c in &rows.concepts {
            let its = knowledge::aliases(tx, scope, c.id).map_err(knowledge_failure)?;
            aliases += its.len();
        }
        let gone: BTreeSet<AnyId> = rows.rows().into_iter().map(|(id, _)| id).collect();
        let mut edits = vec![];
        for edit in SqliteRepository::<ProjectionEdit>::new().list(tx, u32::MAX)? {
            let unit = edit.value.deletion_unit_id;
            if edit.value.page.is_some_and(|p| gone.contains(&p))
                && scope.contains(edit.value.space_id)
                && let Some(row) = content::unit(tx, unit).map_err(content_failure)?
                && row.forgotten_at.is_none()
            {
                edits.push((row, content::items(tx, unit).map_err(content_failure)?));
            }
        }
        Ok(Some(BeforeForget {
            rows,
            aliases,
            edits,
        }))
    }
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            concepts: vec![],
            merged_into: PrivacyClass::Normal,
            claims: vec![],
            evidence: vec![],
            relation: None,
            aliases: vec![],
            forget: None,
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
            | Write::Correct { .. }
            | Write::Forget(_) => {
                vec![]
            }
            Write::AcceptConcept { concept }
            | Write::DeprecateConcept { concept }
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
                Node::Span(_) | Node::Source(_) => match source_of(tx, &scope, node) {
                    Err(SourceError::NotFound { .. }) => {}
                    found => before
                        .evidence
                        .extend(found.map_err(source_failure)?.map(|s| (node, s))),
                },
            }
        }
        if let Write::Review { relation, .. } | Write::Correct { relation, .. } = w {
            before.relation =
                knowledge::get_relation(tx, &scope, *relation).map_err(knowledge_failure)?;
        }
        let mut next: Vec<ConceptId> = match (w, &before.relation) {
            (Write::CreateClaim { .. } | Write::CreateRelation { .. }, _) => {
                before.concepts.iter().map(|c| c.id).collect()
            }
            (Write::Correct { .. }, Some(r)) => [r.from, r.to]
                .iter()
                .filter_map(|n| match n {
                    Node::Concept(id) => Some(*id),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        };
        let mut seen = BTreeSet::new();
        while let Some(id) = next.pop() {
            // a loop, in a damaged store, is the plan's to report
            if seen.insert(id)
                && let Some(c) =
                    knowledge::get_concept(tx, &scope, id).map_err(knowledge_failure)?
            {
                before.merged_into = before.merged_into.combine(c.privacy_class);
                next.extend(c.merged_into);
            }
        }
        if let Write::AddAlias { concept, .. } = w {
            before.aliases = knowledge::aliases(tx, &scope, *concept).map_err(knowledge_failure)?;
        }
        if let Write::Forget(what) = w {
            before.forget = BeforeForget::read(tx, &scope, what)?;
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

    /// The strictest class among the rows the command names, and those the
    /// concepts among them were merged into.
    fn strictest(&self) -> PrivacyClass {
        let concepts = self.concepts.iter().map(|c| c.privacy_class);
        let claims = self.claims.iter().map(|c| c.privacy_class);
        let evidence = self.evidence.iter().map(|(_, s)| s.privacy_class);
        concepts
            .chain(claims)
            .chain(evidence)
            .fold(self.merged_into, PrivacyClass::combine)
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
                    || rikuri_content::unit(self.tx, u)
                        .map_err(content_failure)?
                        .is_some()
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
                if !matches!(
                    was.status,
                    ConceptStatus::Candidate | ConceptStatus::Deprecated
                ) {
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
            Write::DeprecateConcept { concept: id } => {
                let Some(was) = before.concept(*id) else {
                    return Ok(None);
                };
                if !matches!(
                    was.status,
                    ConceptStatus::Candidate | ConceptStatus::Accepted
                ) {
                    problems.push(format!("{id} was deprecated but was {}", was.status));
                }
                let expected = Concept {
                    status: ConceptStatus::Deprecated,
                    ..was.clone()
                };
                Self::row(problems, *id, &expected, concept(*id)?.as_ref());
                Some(Effect {
                    event: "concept.deprecated",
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
                    Node::Span(_) | Node::Source(_) => before.evidence.iter().any(|(e, _)| e == n),
                };
                if !known(from) || !known(to) {
                    return Ok(None);
                }
                for (end, source) in &before.evidence {
                    if source.forgotten_at.is_some() {
                        problems.push(format!("{} was forgotten but is used", end.id()));
                    }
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
                Some(Effect {
                    event: "relation.created",
                    subjects: vec![id.into()],
                    inputs: vec![from.id(), to.id()],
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
                    privacy_class: was.privacy_class.combine(before.merged_into),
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
            Write::Forget(what) => match &before.forget {
                Some(was) => Some(self.forgotten(what, was, problems)?),
                None => None,
            },
        })
    }

    /// The effect of a forget. That it takes neither less nor more than it
    /// should is checked here by the rule, not by how the rows were found; a
    /// row that still refers to one that is gone, the schema refuses.
    fn forgotten(
        &self,
        what: &Forget,
        was: &BeforeForget,
        problems: &mut Vec<String>,
    ) -> Result<Effect, StorageError> {
        let (tx, scope, at) = (self.tx, self.scope, self.at());
        let concept = |id| knowledge::get_concept(tx, scope, id).map_err(knowledge_failure);
        let claim = |id| knowledge::get_claim(tx, scope, id).map_err(knowledge_failure);
        let BeforeForget {
            rows: all,
            aliases,
            edits,
        } = was;
        let gone: BTreeSet<AnyId> = all.rows().into_iter().map(|(id, _)| id).collect();
        let goes = |id: AnyId| gone.contains(&id);
        let about_gone = |c: &Claim| {
            let mut subjects = c.subjects.iter();
            !c.subjects.is_empty() && subjects.all(|s| goes((*s).into()))
        };
        let mut wrong: Vec<AnyId> = vec![];
        for c in &all.concepts {
            let right = match what {
                Forget::Concept(id) => *id == c.id || c.merged_into.is_some_and(|m| goes(m.into())),
                Forget::Claim(_) => false,
                Forget::Units(units) => c.deletion_unit.is_some_and(|u| units.contains(&u)),
            };
            wrong.extend((!right || concept(c.id)?.is_some()).then_some(AnyId::from(c.id)));
        }
        for c in &all.claims {
            let right = match what {
                Forget::Concept(_) => about_gone(c),
                Forget::Claim(id) => *id == c.id,
                Forget::Units(units) => c.deletion_unit.is_some_and(|u| units.contains(&u)),
            };
            wrong.extend((!right || claim(c.id)?.is_some()).then_some(AnyId::from(c.id)));
        }
        for r in &all.relations {
            let listed = match what {
                Forget::Units(units) => r.deletion_unit.is_some_and(|u| units.contains(&u)),
                _ => false,
            };
            let now = knowledge::get_relation(tx, scope, r.id).map_err(knowledge_failure)?;
            let right = listed || goes(r.from.id()) || goes(r.to.id());
            wrong.extend((!right || now.is_some()).then_some(AnyId::from(r.id)));
        }

        if !wrong.is_empty() {
            let wrong: Vec<String> = wrong.iter().map(AnyId::to_string).collect();
            problems.push(format!("a forget is wrong about: {}", wrong.join(", ")));
        }

        // what stays, as it should be now
        let mut stays: BTreeMap<ClaimId, Claim> = BTreeMap::new();
        let mut links = all.claims.iter().map(|c| c.subjects.len()).sum::<usize>();
        for c in all.unlinked.iter().chain(&all.superseded) {
            stays.insert(c.id, c.clone());
        }
        for c in &all.unlinked {
            if matches!(what, Forget::Concept(_)) && about_gone(c) {
                problems.push(format!("{} is about nothing else, but stays", c.id));
            }
            let left = |s: &ConceptId| !goes((*s).into());
            let left: Vec<ConceptId> = c.subjects.iter().copied().filter(left).collect();
            links += c.subjects.len() - left.len();
            stays.entry(c.id).and_modify(|now| now.subjects = left);
        }
        for c in &all.superseded {
            let next = all.successor(c);
            stays.entry(c.id).and_modify(|now| {
                now.superseded_by = next;
                now.status = match next {
                    Some(_) => ClaimStatus::Superseded,
                    None => ClaimStatus::Active,
                };
            });
        }
        for (id, expected) in &stays {
            Self::row(problems, *id, expected, claim(*id)?.as_ref());
        }
        for c in &all.unmerged {
            let expected = Concept {
                status: c.status_before_merge.unwrap_or(c.status),
                merged_into: None,
                status_before_merge: None,
                ..c.clone()
            };
            Self::row(problems, c.id, &expected, concept(c.id)?.as_ref());
        }

        // no backup may bring one back
        let mut units: Vec<AnyId> = vec![];
        for (id, unit) in all.rows() {
            let Some(unit) = unit else {
                problems.push(format!("{id} had no deletion unit"));
                continue;
            };
            let tombstone = UnitRow {
                id: unit,
                space_id: all.space_id,
                created_at: at,
                has_key: false,
                forgotten_at: Some(at),
                purged_at: None,
            };
            rows(tx, &tombstone, &[], problems)?;
            units.push(unit.into());
        }
        let own = units.len();
        let mut items = 0;
        for (unit, held) in edits {
            items += forgotten(tx, unit, held, at, problems)?;
            units.push(unit.id.into());
        }

        let ids = |claims: &[Claim]| claims.iter().map(|c| c.id.into()).collect::<Vec<AnyId>>();
        let mut inputs = ids(&all.unlinked);
        inputs.extend(ids(&all.superseded));
        inputs.extend(all.unmerged.iter().map(|c| AnyId::from(c.id)));
        let mut answer = asked(what);
        answer["forgotten_at"] = json!(at);
        answer["concepts"] = json!(all.concepts.len());
        answer["claims"] = json!(all.claims.len());
        answer["relations"] = json!(all.relations.len());
        answer["edits_forgotten"] = json!(edits.len());
        Ok(Effect {
            event: event_of(what),
            subjects: all.rows().into_iter().map(|(id, _)| id).collect(),
            inputs,
            results: units,
            metadata: json!({"space_id": all.space_id, "unlinked": all.unlinked.len()}),
            answer,
            // the rows with their names and links, those changed, a tombstone
            // each, and of each edit its key, its unit and its texts
            rows: gone.len()
                + aliases
                + links
                + all.superseded.len()
                + all.unmerged.len()
                + own
                + 2 * edits.len()
                + items,
        })
    }
}
