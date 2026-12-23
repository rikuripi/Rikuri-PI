//! The encrypted content's rows against the ledger (S01.01), in both
//! directions: every unit and item is the one its events say, and every one
//! an event stored is there. When a unit was purged is housekeeping on disk,
//! not history, and is not compared.

use std::collections::BTreeMap;

use rikuri_content::{AuditRow, ItemRow, UnitRow};
use rikuri_domain::{ContentId, DeletionUnitId};
use rikuri_ledger::Event;
use rikuri_storage::{StorageError, Tx};

use crate::candidate::{content_failure, differing};

/// The rows the ledger's events add up to.
#[derive(Default)]
pub(super) struct ContentHistory {
    units: BTreeMap<DeletionUnitId, UnitRow>,
    items: BTreeMap<ContentId, ItemRow>,
    /// What each unit holds, so a forget looks only at its own items.
    held: BTreeMap<DeletionUnitId, Vec<ContentId>>,
}

impl ContentHistory {
    /// Applies `e` if it is a content event. An event that cannot follow the
    /// ones before it is a problem.
    pub(super) fn apply(&mut self, e: &Event, problems: &mut Vec<String>) {
        if e.event_type.starts_with("content.") && self.step(e).is_none() {
            problems.push(format!(
                "{} event {} does not follow from the events before it",
                e.event_type, e.event_id
            ));
        }
    }

    fn step(&mut self, e: &Event) -> Option<()> {
        let text = |field: &str| e.metadata.get(field).and_then(|v| v.as_str());
        match e.event_type.as_str() {
            "content.stored" => {
                let id: ContentId = e.subject_ids.first()?.downcast().ok()?;
                let unit: DeletionUnitId = e.subject_ids.get(1)?.downcast().ok()?;
                let space_id = text("space_id")?.parse().ok()?;
                let item = ItemRow {
                    id,
                    deletion_unit_id: unit,
                    space_id,
                    created_by: e.actor_id,
                    privacy_class: text("privacy_class")?.parse().ok()?,
                    created_at: e.recorded_at,
                    erased: false,
                };
                let row = UnitRow {
                    id: unit,
                    space_id,
                    created_at: e.recorded_at,
                    has_key: true,
                    forgotten_at: None,
                    purged_at: None,
                };
                self.held.entry(unit).or_default().push(id);
                let fresh = self.items.insert(id, item).is_none();
                (self.units.insert(unit, row).is_none() && fresh).then_some(())
            }
            "content.forgotten" => {
                let unit = self
                    .units
                    .get_mut(&e.subject_ids.first()?.downcast().ok()?)?;
                if unit.forgotten_at.is_some() {
                    return None;
                }
                unit.has_key = false;
                unit.forgotten_at = Some(e.recorded_at);
                let held = self.held.get(&unit.id)?;
                for id in held {
                    self.items.get_mut(id)?.erased = true;
                }
                let erased = u64::try_from(held.len()).ok()?;
                (e.metadata.get("items").and_then(|v| v.as_u64()) == Some(erased)).then_some(())
            }
            _ => None,
        }
    }

    /// Compares every stored row with the row its events add up to.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        rikuri_content::audit(tx, |stored| match stored {
            AuditRow::Unit(now) => {
                let expected = self.units.remove(&now.id).map(|u| UnitRow {
                    purged_at: now.purged_at,
                    ..u
                });
                compare(now.id, expected, &now, problems);
            }
            AuditRow::Item(now) => compare(now.id, self.items.remove(&now.id), &now, problems),
        })
        .map_err(content_failure)?;
        let units = self.units.keys().map(ToString::to_string);
        for id in units.chain(self.items.keys().map(ToString::to_string)) {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}

fn compare<T: PartialEq + serde::Serialize>(
    id: impl std::fmt::Display,
    expected: Option<T>,
    now: &T,
    problems: &mut Vec<String>,
) {
    match expected {
        None => problems.push(format!("{id} exists but the ledger never created it")),
        Some(expected) if expected != *now => problems.push(format!(
            "{id} differs from its ledger history in: {}",
            differing(&expected, now)
        )),
        Some(_) => {}
    }
}
