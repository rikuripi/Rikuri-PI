//! Kept edits of generated pages against the ledger (S01.08), both ways.
//! Their texts are content, so a forget is the content history's to follow;
//! the row of the edit stays. The pages themselves are not history.

use std::collections::BTreeMap;

use rikuri_content::ItemRow;
use rikuri_domain::{PrivacyClass, ProjectionEditId, Timestamp};
use rikuri_ledger::Event;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx};
use serde::Serialize;

use super::content::{ContentHistory, compare};
use crate::entities::ProjectionEdit;

#[derive(Debug, PartialEq, Serialize)]
struct Known {
    #[serde(flatten)]
    edit: ProjectionEdit,
    version: u64,
    created_at: Timestamp,
    updated_at: Timestamp,
}

/// The kept edits the ledger's events add up to.
#[derive(Default)]
pub(super) struct ProjectionHistory {
    edits: BTreeMap<ProjectionEditId, Known>,
}

impl ProjectionHistory {
    /// Applies `e` if it kept an edit, with the texts it stored.
    pub(super) fn apply(
        &mut self,
        e: &Event,
        content: &mut ContentHistory,
        problems: &mut Vec<String>,
    ) {
        if e.event_type.starts_with("projection.") && self.step(e, content).is_none() {
            problems.push(format!(
                "{} event {} does not follow from the events before it",
                e.event_type, e.event_id
            ));
        }
    }

    fn step(&mut self, e: &Event, content: &mut ContentHistory) -> Option<()> {
        if e.event_type != "projection.edit_kept" {
            return None;
        }
        let text = |field: &str| e.metadata.get(field).and_then(|v| v.as_str());
        let edit = ProjectionEdit {
            id: e.subject_ids.first()?.downcast().ok()?,
            space_id: text("space_id")?.parse().ok()?,
            page: e.input_refs.first().copied(),
            edited: e.result_refs.get(1)?.downcast().ok()?,
            base: e.result_refs.get(2)?.downcast().ok()?,
            privacy_class: text("privacy_class")?.parse::<PrivacyClass>().ok()?,
            deletion_unit_id: e.subject_ids.get(1)?.downcast().ok()?,
        };
        content.new_unit(edit.deletion_unit_id, edit.space_id, e)?;
        for id in [edit.edited, edit.base] {
            content.new_item(ItemRow {
                id,
                deletion_unit_id: edit.deletion_unit_id,
                space_id: edit.space_id,
                created_by: e.actor_id,
                privacy_class: edit.privacy_class,
                created_at: e.recorded_at,
                erased: false,
            })?;
        }
        let known = Known {
            edit,
            version: 1,
            created_at: e.recorded_at,
            updated_at: e.recorded_at,
        };
        self.edits
            .insert(known.edit.id, known)
            .is_none()
            .then_some(())
    }

    /// Compares every stored edit with the one its event says.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        for stored in SqliteRepository::<ProjectionEdit>::new().list(tx, u32::MAX)? {
            let now = Known {
                edit: stored.value,
                version: stored.version,
                created_at: stored.created_at,
                updated_at: stored.updated_at,
            };
            let id = now.edit.id;
            compare(id, self.edits.remove(&id), &now, problems);
        }
        for id in self.edits.keys() {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}
