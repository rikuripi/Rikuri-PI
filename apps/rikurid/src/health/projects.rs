//! Projects and their locations against the ledger (S01.06), in both
//! directions: every row is the one its events say, and every row an event
//! created is there. No event changes a project's trust or intent yet, so
//! any but the first is a problem.
//!
//! What the ledger does not record (a name, an address) cannot be compared.
//! An address that breaks its own rules does not decode.

use std::collections::BTreeMap;

use rikuri_domain::{AnyId, ExecutionIntent, LocationId, ProjectId, ProjectTrust, Timestamp};
use rikuri_ledger::Event;
use rikuri_projects::PlaceKind;
use rikuri_storage::{StorageError, Tx};
use serde::Serialize;

use crate::candidate::differing;
use crate::entities::LocationStatus;
use crate::kernel::projects::{locations, projects};

/// A row as far as the ledger describes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Known {
    version: u64,
    created_at: Timestamp,
    updated_at: Timestamp,
    #[serde(flatten)]
    now: Now,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
enum Now {
    Project {
        trust: ProjectTrust,
        intent: ExecutionIntent,
    },
    Location {
        project: ProjectId,
        kind: PlaceKind,
        status: LocationStatus,
        authoritative: bool,
    },
}

/// The rows the ledger's events add up to.
#[derive(Default)]
pub(super) struct ProjectHistory {
    rows: BTreeMap<AnyId, Known>,
}

impl ProjectHistory {
    /// Applies `e` if it is about the registry. An event that cannot follow
    /// the ones before it is a problem.
    pub(super) fn apply(&mut self, e: &Event, problems: &mut Vec<String>) {
        let kind = e.event_type.as_str();
        let ours = kind == "system.initialized"
            || kind.starts_with("project.")
            || kind.starts_with("location.");
        if ours && self.step(e).is_none() {
            problems.push(format!(
                "{kind} event {} does not follow from the events before it",
                e.event_id
            ));
        }
    }

    fn add(&mut self, id: AnyId, at: Timestamp, now: Now) -> Option<()> {
        let row = Known {
            version: 1,
            created_at: at,
            updated_at: at,
            now,
        };
        self.rows.insert(id, row).is_none().then_some(())
    }

    /// The location of `of` that `id` names, now changed at `at`.
    fn change(
        &mut self,
        id: AnyId,
        of: ProjectId,
        at: Timestamp,
    ) -> Option<(&mut LocationStatus, &mut bool)> {
        let row = self.rows.get_mut(&id)?;
        match &mut row.now {
            Now::Location {
                project,
                status,
                authoritative,
                ..
            } if *project == of && *status == LocationStatus::Current => {
                row.version += 1;
                row.updated_at = at;
                Some((status, authoritative))
            }
            _ => None,
        }
    }

    /// The authoritative location, which must be the one the event names
    /// (none if it names none), stops being so.
    fn release(&mut self, of: ProjectId, e: &Event) -> Option<()> {
        let was: Vec<AnyId> = self
            .rows
            .iter()
            .filter(|(_, r)| {
                matches!(r.now, Now::Location { project, authoritative: true, .. } if project == of)
            })
            .map(|(id, _)| *id)
            .collect();
        if was != e.input_refs {
            return None;
        }
        for id in was {
            *self.change(id, of, e.recorded_at)?.1 = false;
        }
        Some(())
    }

    fn step(&mut self, e: &Event) -> Option<()> {
        let (of, at) = (e.project_id?, e.recorded_at);
        let id = *e.subject_ids.first()?;
        match e.event_type.as_str() {
            "system.initialized" | "project.created" => {
                let first = Now::Project {
                    trust: ProjectTrust::UntrustedRead,
                    intent: ExecutionIntent::Auto,
                };
                self.add(of.into(), at, first)
            }
            "location.added" => {
                self.rows.get(&of.into())?;
                id.downcast::<LocationId>().ok()?;
                let authoritative = e.metadata.get("authoritative")?.as_bool()?;
                if authoritative {
                    self.release(of, e)?;
                }
                let place = Now::Location {
                    project: of,
                    kind: e.metadata.get("kind")?.as_str()?.parse().ok()?,
                    status: LocationStatus::Current,
                    authoritative,
                };
                self.add(id, at, place)
            }
            "location.chosen" => {
                self.release(of, e)?;
                *self.change(id, of, at)?.1 = true;
                Some(())
            }
            "location.retired" => {
                let (status, authoritative) = self.change(id, of, at)?;
                *status = LocationStatus::Retired;
                *authoritative = false;
                Some(())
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
        let projects = projects(tx)?.into_iter().map(|p| {
            let now = Now::Project {
                trust: p.value.trust,
                intent: p.value.intent,
            };
            let known = Known {
                version: p.version,
                created_at: p.created_at,
                updated_at: p.updated_at,
                now,
            };
            (AnyId::from(p.value.id), known)
        });
        let locations = locations(tx, None)?.into_iter().map(|l| {
            let now = Now::Location {
                project: l.value.project_id,
                kind: l.value.place.kind(),
                status: l.value.status,
                authoritative: l.value.authoritative,
            };
            let known = Known {
                version: l.version,
                created_at: l.created_at,
                updated_at: l.updated_at,
                now,
            };
            (AnyId::from(l.value.id), known)
        });
        for (id, stored) in projects.chain(locations) {
            match self.rows.remove(&id) {
                None => problems.push(format!("{id} exists but the ledger never created it")),
                Some(expected) if expected != stored => problems.push(format!(
                    "{id} differs from its ledger history in: {}",
                    differing(&expected, &stored)
                )),
                Some(_) => {}
            }
        }
        for id in self.rows.keys() {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}
