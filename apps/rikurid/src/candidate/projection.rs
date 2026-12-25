//! The exact effect of keeping an edit of a generated page (S01.08), checked
//! before it commits: the kept edit's row, its two encrypted texts read back,
//! its one event, its answer, and that nothing else changed.

use rikuri_content::{self as content, ContentStore, ItemRow, UnitRow};
use rikuri_domain::{ActorId, ContentId, DeletionUnitId, SpaceId};
use rikuri_knowledge::SpaceScope;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde_json::{Value, json};

use super::content::{content_failure, rows};
use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::projects::row;
use crate::entities::{Owner, ProjectionEdit};
use crate::kernel::projection::Keep;

/// The owner and their space before the edit is kept.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceId)>,
    space_key: bool,
    /// Whether this edit was kept already.
    taken: bool,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Keep) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            space_key: false,
            taken: SqliteRepository::<ProjectionEdit>::new()
                .get(tx, w.id)?
                .is_some(),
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

/// The problems with what keeping `w` wrote, appended and answers. Empty when
/// they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    store: &ContentStore,
    w: &Keep,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let mut problems = vec![];
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let [e] = appended.as_slice() else {
        return Ok(vec![format!(
            "keeping an edit appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, space_id)) = before.owner else {
        return Ok(vec!["an edit was kept without a space".into()]);
    };
    if before.taken {
        problems.push(format!("{} was kept already", w.id));
    }
    let made = (
        e.subject_ids.get(1).and_then(|i| i.downcast().ok()),
        e.result_refs.get(1).and_then(|i| i.downcast().ok()),
        e.result_refs.get(2).and_then(|i| i.downcast().ok()),
    );
    let (Some(unit_id), Some(edited), Some(base)): (
        Option<DeletionUnitId>,
        Option<ContentId>,
        Option<ContentId>,
    ) = made
    else {
        problems.push(format!(
            "event {} does not name the unit and the texts it stored",
            e.event_id
        ));
        return Ok(problems);
    };
    let edit = ProjectionEdit {
        id: w.id,
        space_id,
        page: w.page,
        edited,
        base,
        privacy_class: w.privacy,
        deletion_unit_id: unit_id,
    };
    row(tx, w.id, &edit, None, e, &mut problems)?;
    let unit = UnitRow {
        id: unit_id,
        space_id,
        created_at: e.recorded_at,
        has_key: true,
        forgotten_at: None,
        purged_at: None,
    };
    let item = |id| ItemRow {
        id,
        deletion_unit_id: unit_id,
        space_id,
        created_by: owner,
        privacy_class: w.privacy,
        created_at: e.recorded_at,
        erased: false,
    };
    rows(tx, &unit, &[item(edited), item(base)], &mut problems)?;
    if deletion_unit_size(tx, unit_id)? != 1 {
        problems.push(format!("{unit_id} also holds another object"));
    }
    for (id, text) in [(edited, &w.text), (base, &w.base)] {
        let stored = store
            .materialize(tx, space_id, id)
            .map_err(content_failure)?;
        if stored.bytes() != text.as_bytes() {
            problems.push(format!("{id} does not read back as it was given"));
        }
    }
    let effect = Effect {
        event: "projection.edit_kept",
        subjects: vec![w.id.into(), unit_id.into()],
        inputs: w.page.into_iter().collect(),
        results: vec![w.id.into(), edited.into(), base.into()],
        metadata: json!({"space_id": space_id, "privacy_class": w.privacy}),
        answer: json!({"projection_edit_id": w.id, "deletion_unit_id": unit_id}),
        // the unit's key, the unit, two items, the edit, and the space's
        // first key
        rows: 5 + usize::from(!before.space_key),
    };
    effect.compare(owner, e, done, answer, &mut problems);
    Ok(problems)
}
