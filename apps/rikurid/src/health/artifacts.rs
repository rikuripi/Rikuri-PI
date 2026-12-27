//! Artifacts against the ledger (S01.02), both ways. Their names and bytes
//! are content, so a forget is the content history's to follow; the row of
//! the artifact stays.

use std::collections::BTreeMap;

use rikuri_content::ItemRow;
use rikuri_domain::{ArtifactId, Timestamp};
use rikuri_ledger::Event;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx};
use serde::Serialize;

use super::content::{ContentHistory, compare};
use crate::entities::Artifact;

#[derive(Debug, PartialEq, Serialize)]
struct Known {
    #[serde(flatten)]
    artifact: Artifact,
    version: u64,
    created_at: Timestamp,
    updated_at: Timestamp,
}

/// The artifacts the ledger's events add up to.
#[derive(Default)]
pub(super) struct ArtifactHistory {
    artifacts: BTreeMap<ArtifactId, Known>,
}

impl ArtifactHistory {
    /// Applies `e` if it is about an artifact, with what it stored.
    pub(super) fn apply(
        &mut self,
        e: &Event,
        content: &mut ContentHistory,
        problems: &mut Vec<String>,
    ) {
        if e.event_type.starts_with("artifact.") && self.step(e, content).is_none() {
            problems.push(format!(
                "{} event {} does not follow from the events before it",
                e.event_type, e.event_id
            ));
        }
    }

    fn step(&mut self, e: &Event, content: &mut ContentHistory) -> Option<()> {
        if e.event_type != "artifact.saved" {
            return None;
        }
        let text = |field: &str| e.metadata.get(field).and_then(|v| v.as_str());
        let artifact = Artifact {
            id: e.subject_ids.first()?.downcast().ok()?,
            space_id: text("space_id")?.parse().ok()?,
            name_content_id: e.result_refs.get(1)?.downcast().ok()?,
            content_id: e.result_refs.get(2)?.downcast().ok()?,
            created_by: e.actor_id,
            privacy_class: text("privacy_class")?.parse().ok()?,
            deletion_unit_id: e.subject_ids.get(1)?.downcast().ok()?,
        };
        content.new_unit(artifact.deletion_unit_id, artifact.space_id, e)?;
        for id in [artifact.name_content_id, artifact.content_id] {
            content.new_item(ItemRow {
                id,
                deletion_unit_id: artifact.deletion_unit_id,
                space_id: artifact.space_id,
                created_by: artifact.created_by,
                privacy_class: artifact.privacy_class,
                created_at: e.recorded_at,
                erased: false,
            })?;
        }
        let known = Known {
            version: 1,
            created_at: e.recorded_at,
            updated_at: e.recorded_at,
            artifact,
        };
        let earlier = self.artifacts.insert(known.artifact.id, known);
        earlier.is_none().then_some(())
    }

    /// Compares every stored artifact with the one its event adds up to.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        for stored in SqliteRepository::<Artifact>::new().list(tx, u32::MAX)? {
            let now = Known {
                artifact: stored.value,
                version: stored.version,
                created_at: stored.created_at,
                updated_at: stored.updated_at,
            };
            let id = now.artifact.id;
            compare(id, self.artifacts.remove(&id), &now, problems);
        }
        for id in self.artifacts.keys() {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}
