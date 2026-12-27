//! Ideas against the ledger (S01.02), both ways. Their words are content, so
//! a forget is the content history's to follow; the row of the idea stays.

use std::collections::BTreeMap;

use rikuri_content::ItemRow;
use rikuri_domain::{IdeaId, Timestamp};
use rikuri_ledger::Event;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx};
use serde::Serialize;

use super::content::{ContentHistory, compare};
use crate::entities::{Idea, IdeaState};

#[derive(Debug, PartialEq, Serialize)]
struct Known {
    #[serde(flatten)]
    idea: Idea,
    version: u64,
    created_at: Timestamp,
    updated_at: Timestamp,
}

/// The ideas the ledger's events add up to.
#[derive(Default)]
pub(super) struct IdeaHistory {
    ideas: BTreeMap<IdeaId, Known>,
}

impl IdeaHistory {
    /// Applies `e` if it is about an idea, with the words it stored.
    pub(super) fn apply(
        &mut self,
        e: &Event,
        content: &mut ContentHistory,
        problems: &mut Vec<String>,
    ) {
        if e.event_type.starts_with("idea.") && self.step(e, content).is_none() {
            problems.push(format!(
                "{} event {} does not follow from the events before it",
                e.event_type, e.event_id
            ));
        }
    }

    fn step(&mut self, e: &Event, content: &mut ContentHistory) -> Option<()> {
        let text = |field: &str| e.metadata.get(field).and_then(|v| v.as_str());
        let id: IdeaId = e.subject_ids.first()?.downcast().ok()?;
        match e.event_type.as_str() {
            "idea.captured" => {
                let idea = Idea {
                    id,
                    space_id: text("space_id")?.parse().ok()?,
                    content_id: e.result_refs.get(1)?.downcast().ok()?,
                    state: IdeaState::Captured,
                    created_by: e.actor_id,
                    privacy_class: text("privacy_class")?.parse().ok()?,
                    deletion_unit_id: e.subject_ids.get(1)?.downcast().ok()?,
                };
                content.new_unit(idea.deletion_unit_id, idea.space_id, e)?;
                content.new_item(ItemRow {
                    id: idea.content_id,
                    deletion_unit_id: idea.deletion_unit_id,
                    space_id: idea.space_id,
                    created_by: idea.created_by,
                    privacy_class: idea.privacy_class,
                    created_at: e.recorded_at,
                    erased: false,
                })?;
                let known = Known {
                    idea,
                    version: 1,
                    created_at: e.recorded_at,
                    updated_at: e.recorded_at,
                };
                self.ideas.insert(id, known).is_none().then_some(())
            }
            "idea.marked" => {
                let (from, to) = (text("from")?.parse().ok()?, text("to")?.parse().ok()?);
                let known = self.ideas.get_mut(&id)?;
                if known.idea.state != from
                    || from == to
                    || !content.is_live(known.idea.deletion_unit_id)
                {
                    return None;
                }
                known.idea.state = to;
                known.version += 1;
                known.updated_at = e.recorded_at;
                Some(())
            }
            _ => None,
        }
    }

    /// Compares every stored idea with the one its events add up to.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        for stored in SqliteRepository::<Idea>::new().list(tx, u32::MAX)? {
            let now = Known {
                idea: stored.value,
                version: stored.version,
                created_at: stored.created_at,
                updated_at: stored.updated_at,
            };
            let id = now.idea.id;
            compare(id, self.ideas.remove(&id), &now, problems);
        }
        for id in self.ideas.keys() {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}
