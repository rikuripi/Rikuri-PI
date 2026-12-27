//! Each idea write's exact effect (S01.02), checked before it commits, as
//! `projection.rs` does for a kept edit: the idea's row, its encrypted words
//! read back, its one event, its answer, and that nothing else changed.

use rikuri_content::{self as content, ContentStore, ItemRow, UnitRow};
use rikuri_domain::{ActorId, ContentId, DeletionUnitId, IdeaId, SpaceId};
use rikuri_knowledge::SpaceScope;
use rikuri_storage::{
    Repository, SqliteRepository, StorageError, Tx, Versioned, deletion_unit_size,
};
use serde_json::{Value, json};

use super::content::{content_failure, rows};
use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::projects::row;
use crate::entities::{Idea, IdeaState, Owner};
use crate::kernel::content::forgotten_at;
use crate::kernel::ideas::Write;

/// The owner, their space and the idea a command names, before it runs.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceId)>,
    space_key: bool,
    /// The idea, unless it was forgotten.
    idea: Option<Versioned<Idea>>,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            space_key: false,
            idea: None,
        };
        let owners = SqliteRepository::<Owner>::new().list(tx, 1)?;
        let Some(owner) = owners.first().map(|v| v.value.id) else {
            return Ok(before);
        };
        let scope = SpaceScope::for_owner(tx, owner).map_err(knowledge_failure)?;
        let Some(space) = scope.spaces().next() else {
            return Ok(before);
        };
        before.owner = Some((owner, space));
        before.space_key = content::has_space_key(tx, space).map_err(content_failure)?;
        if let Write::Mark { idea, .. } = w
            && let Some(found) = SqliteRepository::<Idea>::new().get(tx, *idea)?
            && found.value.space_id == space
            && forgotten_at(tx, found.value.deletion_unit_id)
                .map_err(content_failure)?
                .is_none()
        {
            before.idea = Some(found);
        }
        Ok(before)
    }
}

/// The problems with what idea command `w` wrote, appended and answers,
/// against its spec. Empty when they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    store: &ContentStore,
    w: &Write,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let mut problems = vec![];
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let [e] = appended.as_slice() else {
        return Ok(vec![format!(
            "an idea command appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, space_id)) = before.owner else {
        return Ok(vec!["an idea command ran without a space".into()]);
    };
    let effect = match w {
        Write::Capture { text, privacy } => {
            let made = (
                e.subject_ids.first().and_then(|i| i.downcast().ok()),
                e.subject_ids.get(1).and_then(|i| i.downcast().ok()),
                e.result_refs.get(1).and_then(|i| i.downcast().ok()),
            );
            let (Some(id), Some(unit_id), Some(words)): (
                Option<IdeaId>,
                Option<DeletionUnitId>,
                Option<ContentId>,
            ) = made
            else {
                return Ok(vec![format!(
                    "event {} does not name the idea, its unit and its words",
                    e.event_id
                )]);
            };
            let idea = Idea {
                id,
                space_id,
                content_id: words,
                state: IdeaState::Captured,
                created_by: owner,
                privacy_class: *privacy,
                deletion_unit_id: unit_id,
            };
            row(tx, id, &idea, None, e, &mut problems)?;
            let unit = UnitRow {
                id: unit_id,
                space_id,
                created_at: e.recorded_at,
                has_key: true,
                forgotten_at: None,
                purged_at: None,
            };
            let item = ItemRow {
                id: words,
                deletion_unit_id: unit_id,
                space_id,
                created_by: owner,
                privacy_class: *privacy,
                created_at: e.recorded_at,
                erased: false,
            };
            rows(tx, &unit, &[item], &mut problems)?;
            // a unit of its own, so forgetting this one forgets nothing else
            if deletion_unit_size(tx, unit_id)? != 1 {
                problems.push(format!("{unit_id} also holds another object"));
            }
            let stored = store
                .materialize(tx, space_id, words)
                .map_err(content_failure)?;
            if stored.bytes() != text.as_bytes() {
                problems.push(format!("{words} does not read back as the idea given"));
            }
            Effect {
                event: "idea.captured",
                subjects: vec![id.into(), unit_id.into()],
                inputs: vec![],
                results: vec![id.into(), words.into()],
                metadata: json!({"space_id": space_id, "privacy_class": privacy}),
                answer: json!({"idea_id": id, "content_id": words, "deletion_unit_id": unit_id,
                               "state": IdeaState::Captured, "privacy_class": privacy}),
                // the unit's key, the unit, the item, the idea, and the
                // space's first key
                rows: 4 + usize::from(!before.space_key),
            }
        }
        Write::Mark { idea: id, state } => {
            let Some(old) = &before.idea else {
                return Ok(vec![format!("{id} was not an idea that can be marked")]);
            };
            let was = old.value.state;
            if was == *state {
                problems.push(format!("{id} was {was} already"));
            }
            let expected = Idea {
                state: *state,
                ..old.value.clone()
            };
            row(tx, *id, &expected, Some(old), e, &mut problems)?;
            Effect {
                event: "idea.marked",
                subjects: vec![(*id).into()],
                inputs: vec![],
                results: vec![(*id).into()],
                metadata: json!({"from": was, "to": state}),
                answer: json!({"idea_id": id, "from": was, "state": state}),
                rows: 1,
            }
        }
    };
    effect.compare(owner, e, done, answer, &mut problems);
    Ok(problems)
}
