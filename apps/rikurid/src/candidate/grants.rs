//! Each grant command's exact effect (S01.15), checked before it commits, as
//! `knowledge.rs` does for the other knowledge tables: the rows the command
//! names as they were ([`Before`]), the grant now, the one event, the answer,
//! and how many rows the whole transaction changed.

use std::collections::BTreeSet;

use rikuri_domain::{ActorId, AnyId, GrantId, PrivacyClass};
use rikuri_knowledge::{self as knowledge, Grant, Node, SpaceScope};
use rikuri_ledger::Event;
use rikuri_sources::SourceError;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde_json::{Value, json};

use super::content::content_failure;
use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::sources::source_failure;
use super::spec::expect;
use crate::entities::Owner;
use crate::kernel::grants::{Write, recorded};
use crate::kernel::knowledge::source_of;

/// What a grant command starts from.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceScope)>,
    /// Of the objects it names, those that can be shared, with their class.
    objects: Vec<(AnyId, PrivacyClass)>,
    /// The grant it revokes.
    grant: Option<Grant>,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            objects: vec![],
            grant: None,
        };
        let owners = SqliteRepository::<Owner>::new().list(tx, 1)?;
        let Some(owner) = owners.first().map(|o| o.value.id) else {
            return Ok(before);
        };
        let scope = SpaceScope::for_owner(tx, owner).map_err(knowledge_failure)?;
        match w {
            Write::Create { objects, .. } => {
                for id in objects {
                    let class = class_of(tx, &scope, *id)?;
                    before.objects.extend(class.map(|c| (*id, c)));
                }
            }
            Write::Revoke { grant } => {
                before.grant =
                    knowledge::get_grant(tx, &scope, *grant).map_err(knowledge_failure)?;
            }
        }
        before.owner = Some((owner, scope));
        Ok(before)
    }
}

/// The class of an object of the scope; none if it is not there, or was
/// forgotten.
fn class_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: AnyId,
) -> Result<Option<PrivacyClass>, StorageError> {
    if let Ok(id) = id.downcast() {
        let relation = knowledge::get_relation(tx, scope, id).map_err(knowledge_failure)?;
        return Ok(relation.map(|r| r.privacy_class));
    }
    let Some(node) = Node::of(id) else {
        return Ok(None);
    };
    Ok(match node {
        Node::Concept(id) => knowledge::get_concept(tx, scope, id)
            .map_err(knowledge_failure)?
            .map(|c| c.privacy_class),
        Node::Claim(id) => knowledge::get_claim(tx, scope, id)
            .map_err(knowledge_failure)?
            .map(|c| c.privacy_class),
        Node::Span(_) | Node::Source(_) => match source_of(tx, scope, node) {
            Err(SourceError::NotFound { .. }) => None,
            found => found
                .map_err(source_failure)?
                .filter(|s| s.forgotten_at.is_none())
                .map(|s| s.privacy_class),
        },
    })
}

/// The problems with what grant command `w` wrote, appended and answers,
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
            "a grant command appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, scope)) = &before.owner else {
        return Ok(vec!["a grant command ran in a store with no owner".into()]);
    };
    let named = e.subject_ids.first().and_then(|id| id.downcast().ok());
    let now = match named {
        Some(id) => knowledge::get_grant(tx, scope, id).map_err(knowledge_failure)?,
        None => None,
    };
    let effect = match (w, &now) {
        (Write::Create { .. }, Some(now)) => {
            created(tx, w, before, (*owner, scope), e, now, &mut problems)?
        }
        (Write::Revoke { grant }, Some(now)) => {
            revoked(*grant, before, *owner, e, now, &mut problems)
        }
        _ => None,
    };
    let Some(effect) = effect else {
        problems.push(format!(
            "this command does not name, in {} event {}, a grant it could have written",
            e.event_type, e.event_id
        ));
        return Ok(problems);
    };
    effect.compare(*owner, e, done, answer, &mut problems);
    Ok(problems)
}

fn created(
    tx: &Tx<'_>,
    w: &Write,
    before: &Before,
    (owner, scope): (ActorId, &SpaceScope),
    e: &Event,
    now: &Grant,
    problems: &mut Vec<String>,
) -> Result<Option<Effect>, StorageError> {
    let Write::Create {
        recipient_kind,
        recipient,
        objects,
        uses,
        expires_at,
    } = w
    else {
        return Ok(None);
    };
    let Some(space_id) = scope.spaces().next() else {
        return Ok(None);
    };
    let there: BTreeSet<AnyId> = before.objects.iter().map(|(id, _)| *id).collect();
    for gone in objects.difference(&there) {
        problems.push(format!("a grant names {gone}, which cannot be shared"));
    }
    // a unit of its own, so forgetting one thing never touches a grant; that
    // no other grant has it, the schema says
    let unit = now.deletion_unit;
    if deletion_unit_size(tx, unit)? != 0
        || !knowledge::units_here(tx, scope, &BTreeSet::from([unit]))
            .map_err(knowledge_failure)?
            .is_empty()
        || rikuri_content::unit(tx, unit)
            .map_err(content_failure)?
            .is_some()
    {
        problems.push(format!("{} has no deletion unit of its own", now.id));
    }
    let classes = before.objects.iter().map(|(_, class)| *class);
    let expected = Grant {
        id: now.id,
        space_id,
        recipient_kind: *recipient_kind,
        recipient: *recipient,
        objects: objects.clone(),
        uses: uses.clone(),
        expires_at: *expires_at,
        created_by: owner,
        created_at: e.recorded_at,
        privacy_class: classes.fold(PrivacyClass::Normal, PrivacyClass::combine),
        deletion_unit: unit,
        revoked_by: None,
        revoked_at: None,
    };
    expect(problems, now.id.to_string(), &expected, now);
    Ok(Some(Effect {
        event: "grant.created",
        subjects: vec![now.id.into()],
        inputs: objects.iter().copied().collect(),
        results: vec![now.id.into()],
        metadata: Value::Object(recorded(&expected)),
        answer: json!({"grant_id": now.id, "privacy_class": expected.privacy_class,
                       "inert": true}),
        rows: 1 + objects.len(),
    }))
}

fn revoked(
    asked: GrantId,
    before: &Before,
    owner: ActorId,
    e: &Event,
    now: &Grant,
    problems: &mut Vec<String>,
) -> Option<Effect> {
    let was = before.grant.as_ref().filter(|g| g.id == now.id)?;
    if was.revoked_at.is_some() {
        problems.push(format!("{asked} was revoked already"));
    }
    let expected = Grant {
        revoked_by: Some(owner),
        revoked_at: Some(e.recorded_at),
        ..was.clone()
    };
    expect(problems, asked.to_string(), &expected, now);
    Some(Effect {
        event: "grant.revoked",
        subjects: vec![asked.into()],
        inputs: vec![],
        results: vec![],
        metadata: json!({}),
        answer: json!({"grant_id": asked, "revoked_at": e.recorded_at}),
        rows: 1,
    })
}
