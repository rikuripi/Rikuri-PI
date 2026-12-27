//! The exact effect of saving an artifact (S01.02), checked before it
//! commits, as `ideas.rs` does for an idea: its row, its name and its bytes
//! read back, its one event, its answer, and that nothing else changed.

use rikuri_content::{self as content, ContentStore, ItemRow, UnitRow};
use rikuri_domain::{ActorId, ArtifactId, ContentId, DeletionUnitId, SpaceId};
use rikuri_knowledge::SpaceScope;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde_json::{Value, json};

use super::content::{content_failure, rows};
use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::projects::row;
use crate::entities::{Artifact, Owner};
use crate::kernel::artifacts::Save;

/// The owner and their space, before the command runs.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceId)>,
    space_key: bool,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            space_key: false,
        };
        let owners = SqliteRepository::<Owner>::new().list(tx, 1)?;
        let Some(owner) = owners.first().map(|v| v.value.id) else {
            return Ok(before);
        };
        let scope = SpaceScope::for_owner(tx, owner).map_err(knowledge_failure)?;
        if let Some(space) = scope.spaces().next() {
            before.owner = Some((owner, space));
            before.space_key = content::has_space_key(tx, space).map_err(content_failure)?;
        }
        Ok(before)
    }
}

/// The problems with what saving `w` wrote, appended and answers, against its
/// spec. Empty when they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    store: &ContentStore,
    w: &Save<'_>,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let mut problems = vec![];
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let [e] = appended.as_slice() else {
        return Ok(vec![format!(
            "saving an artifact appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, space_id)) = before.owner else {
        return Ok(vec!["an artifact was saved without a space".into()]);
    };
    let made = (
        e.subject_ids.first().and_then(|i| i.downcast().ok()),
        e.subject_ids.get(1).and_then(|i| i.downcast().ok()),
        e.result_refs.get(1).and_then(|i| i.downcast().ok()),
        e.result_refs.get(2).and_then(|i| i.downcast().ok()),
    );
    let (Some(id), Some(unit_id), Some(name), Some(file)): (
        Option<ArtifactId>,
        Option<DeletionUnitId>,
        Option<ContentId>,
        Option<ContentId>,
    ) = made
    else {
        return Ok(vec![format!(
            "event {} does not name the artifact, its unit, its name and its file",
            e.event_id
        )]);
    };
    let artifact = Artifact {
        id,
        space_id,
        name_content_id: name,
        content_id: file,
        created_by: owner,
        privacy_class: w.privacy,
        deletion_unit_id: unit_id,
    };
    row(tx, id, &artifact, None, e, &mut problems)?;
    let unit = UnitRow {
        id: unit_id,
        space_id,
        created_at: e.recorded_at,
        has_key: true,
        forgotten_at: None,
        purged_at: None,
    };
    // in the order of their IDs, as they are stored
    let items = [file, name].map(|id| ItemRow {
        id,
        deletion_unit_id: unit_id,
        space_id,
        created_by: owner,
        privacy_class: w.privacy,
        created_at: e.recorded_at,
        erased: false,
    });
    rows(tx, &unit, &items, &mut problems)?;
    // a unit of its own, so forgetting this one forgets nothing else
    if deletion_unit_size(tx, unit_id)? != 1 {
        problems.push(format!("{unit_id} also holds another object"));
    }
    for (id, given, what) in [(name, w.name.as_bytes(), "name"), (file, &w.bytes, "file")] {
        let stored = store
            .materialize(tx, space_id, id)
            .map_err(content_failure)?;
        if stored.bytes() != given {
            problems.push(format!("{id} does not read back as the {what} given"));
        }
    }
    let effect = Effect {
        event: "artifact.saved",
        subjects: vec![id.into(), unit_id.into()],
        inputs: vec![],
        results: vec![id.into(), name.into(), file.into()],
        metadata: json!({"space_id": space_id, "privacy_class": w.privacy}),
        answer: json!({"artifact_id": id, "name_content_id": name, "content_id": file,
                       "deletion_unit_id": unit_id, "privacy_class": w.privacy}),
        // the unit's key, the unit, both items, the artifact, and the space's
        // first key
        rows: 5 + usize::from(!before.space_key),
    };
    effect.compare(owner, e, done, answer, &mut problems);
    Ok(problems)
}
