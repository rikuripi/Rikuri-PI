//! Each content write's exact effect (S01.01), checked before it commits, as
//! `knowledge.rs` does for knowledge: the rows the command names before and
//! after, its one event, its answer, and how many rows changed in all. A
//! stored text is also read back through its keys and file.

use rikuri_content::{self as content, ContentError, ContentStore, ItemRow, UnitRow};
use rikuri_domain::{ActorId, AnyId, ContentId, DeletionUnitId, SpaceId, Timestamp};
use rikuri_knowledge::SpaceScope;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde_json::{Value, json};

use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::sources::source_failure;
use super::spec::expect;
use crate::entities::{Owner, ProjectionEdit};
use crate::kernel::content::Write;

/// A content read that fails: a storage failure stays one; anything else
/// means what is stored is not what should be.
pub(crate) fn content_failure(e: ContentError) -> StorageError {
    match e {
        ContentError::Storage(s) => s,
        other => StorageError::Corrupt {
            kind: "content",
            id: "row".into(),
            reason: other.to_string(),
        },
    }
}

/// The owner, their space and the unit a command names, before it runs.
/// Empty before there is a space, when every content write is refused.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceId)>,
    /// Whether the space had a key: its first content makes one.
    space_key: bool,
    unit: Option<UnitRow>,
    items: Vec<ItemRow>,
    /// The kept edits of the page of the chat or note the unit holds, which
    /// go with it.
    edits: Vec<(UnitRow, Vec<ItemRow>)>,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            space_key: false,
            unit: None,
            items: vec![],
            edits: vec![],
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
        if let Write::Forget { unit } = w {
            before.unit = content::unit(tx, *unit).map_err(content_failure)?;
            before.items = content::items(tx, *unit).map_err(content_failure)?;
            let its_page = |page: Option<AnyId>| -> Result<bool, StorageError> {
                let Some(id) = page.and_then(|p| p.downcast().ok()) else {
                    return Ok(false);
                };
                let source = rikuri_sources::get_source(tx, &scope, id).map_err(source_failure)?;
                Ok(source.deletion_unit_id == *unit)
            };
            for edit in SqliteRepository::<ProjectionEdit>::new().list(tx, u32::MAX)? {
                let its = edit.value.deletion_unit_id;
                if !scope.contains(edit.value.space_id) {
                    continue;
                }
                if let Some(row) = content::unit(tx, its).map_err(content_failure)?
                    && row.forgotten_at.is_none()
                    && its_page(edit.value.page)?
                {
                    let items = content::items(tx, its).map_err(content_failure)?;
                    before.edits.push((row, items));
                }
            }
        }
        Ok(before)
    }
}

/// The problems with what content command `w` wrote, appended and answers,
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
            "a content command appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, space_id)) = before.owner else {
        return Ok(vec!["a content command ran without a space".into()]);
    };
    let at = e.recorded_at;
    let effect = match w {
        Write::Put { text, privacy } => {
            let ids = (
                e.subject_ids.first().and_then(|i| i.downcast().ok()),
                e.subject_ids.get(1).and_then(|i| i.downcast().ok()),
            );
            let (Some(id), Some(unit_id)): (Option<ContentId>, Option<DeletionUnitId>) = ids else {
                return Ok(vec![format!(
                    "event {} does not name the content and the unit it stored",
                    e.event_id
                )]);
            };
            let unit = UnitRow {
                id: unit_id,
                space_id,
                created_at: at,
                has_key: true,
                forgotten_at: None,
                purged_at: None,
            };
            let item = ItemRow {
                id,
                deletion_unit_id: unit_id,
                space_id,
                created_by: owner,
                privacy_class: *privacy,
                created_at: at,
                erased: false,
            };
            rows(tx, &unit, &[item], &mut problems)?;
            if deletion_unit_size(tx, unit_id)? != 0 {
                problems.push(format!("{unit_id} also holds an object"));
            }
            let stored = store
                .materialize(tx, space_id, id)
                .map_err(content_failure)?;
            if stored.bytes() != text.as_bytes() {
                problems.push(format!("{id} does not read back as the text given"));
            }
            Effect {
                event: "content.stored",
                subjects: vec![id.into(), unit_id.into()],
                inputs: vec![],
                results: vec![id.into()],
                metadata: json!({"space_id": space_id, "privacy_class": privacy}),
                answer: json!({"content_id": id, "deletion_unit_id": unit_id,
                               "privacy_class": privacy}),
                // the unit's key, the unit, the item, and the space's first key
                rows: 3 + usize::from(!before.space_key),
            }
        }
        Write::Forget { unit: unit_id } => {
            let Some(was) = before.unit.as_ref().filter(|u| u.space_id == space_id) else {
                return Ok(vec![format!("{unit_id} was not in the owner's space")]);
            };
            if was.forgotten_at.is_some() {
                problems.push(format!("{unit_id} was already forgotten"));
            }
            let mut units = vec![(*unit_id).into()];
            let mut items = forgotten(tx, was, &before.items, at, &mut problems)?;
            for (unit, held) in &before.edits {
                units.push(unit.id.into());
                items += forgotten(tx, unit, held, at, &mut problems)?;
            }
            Effect {
                event: "content.forgotten",
                results: vec![],
                inputs: vec![],
                metadata: json!({ "items": items }),
                answer: json!({"deletion_unit_id": unit_id, "forgotten_at": at,
                               "items": items, "edits_forgotten": before.edits.len()}),
                // of each unit its key and its row, and all their items
                rows: 2 * units.len() + items,
                subjects: units,
            }
        }
    };
    effect.compare(owner, e, done, answer, &mut problems);
    Ok(problems)
}

/// Checks that a unit's key is gone, and that its row and its items say so.
/// How many items it has.
pub(super) fn forgotten(
    tx: &Tx<'_>,
    was: &UnitRow,
    items: &[ItemRow],
    at: Timestamp,
    problems: &mut Vec<String>,
) -> Result<usize, StorageError> {
    let unit = UnitRow {
        has_key: false,
        forgotten_at: Some(at),
        ..was.clone()
    };
    let erased = |i: &ItemRow| ItemRow {
        erased: true,
        ..i.clone()
    };
    let items: Vec<ItemRow> = items.iter().map(erased).collect();
    rows(tx, &unit, &items, problems)?;
    Ok(items.len())
}

/// The unit's row and all its items must be exactly these.
pub(super) fn rows(
    tx: &Tx<'_>,
    unit: &UnitRow,
    items: &[ItemRow],
    problems: &mut Vec<String>,
) -> Result<(), StorageError> {
    match content::unit(tx, unit.id).map_err(content_failure)? {
        Some(now) => expect(problems, unit.id.to_string(), unit, &now),
        None => problems.push(format!("{} does not exist", unit.id)),
    }
    let now = content::items(tx, unit.id).map_err(content_failure)?;
    if now.len() != items.len() {
        problems.push(format!(
            "{} holds {} item(s), not {}",
            unit.id,
            now.len(),
            items.len()
        ));
    }
    for (expected, now) in items.iter().zip(&now) {
        expect(problems, expected.id.to_string(), expected, now);
    }
    Ok(())
}
