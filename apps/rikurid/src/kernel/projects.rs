//! The Project Registry and the daemon's half of the Resource Resolver
//! (Stage Plan S01.06, Architecture §24).
//!
//! The daemon says where a project is, by the owner's word, and opens
//! nothing there: it may not open a path a client names (ADR 0021 §5), and a
//! drive that does not answer would stop it. A client on that device looks
//! (`rikuri_projects::look`).
//!
//! No command here changes a project's trust; that is Stage 03's (S03.04).

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode};
use rikuri_domain::{
    AnyId, DeletionUnitId, ExecutionIntent, LocationId, ProjectId, ProjectTrust, Timestamp,
};
use rikuri_ledger::{IdempotencyKey, NewEvent};
use rikuri_projects::{Place, PlaceKind};
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, Versioned};
use serde_json::{Value, json};

use super::knowledge::{about, listed, page, word};
use super::{Fail, Kernel, MAX_TITLE_CHARS, Planned, id_failure, invalid, not_initialized, owner};
use crate::entities::{Location, LocationStatus, Project};

/// A registry write, parsed from its request. The plan and the candidate
/// spec both start from this.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Write {
    CreateProject {
        name: String,
    },
    AddLocation {
        project: ProjectId,
        place: Place,
        authoritative: bool,
    },
    Choose {
        location: LocationId,
    },
    Retire {
        location: LocationId,
    },
}

pub(super) fn create(p: api::ProjectCreate) -> Result<Write, Fail> {
    let name = p.name.trim();
    if name.is_empty()
        || name.chars().count() > MAX_TITLE_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(invalid(format!(
            "name must be 1–{MAX_TITLE_CHARS} characters without control characters"
        ))
        .into());
    }
    Ok(Write::CreateProject { name: name.into() })
}

pub(super) fn add(p: api::LocationAdd) -> Result<Write, Fail> {
    let kind = word("kind", &p.kind, PlaceKind::ALL, PlaceKind::as_str)?;
    Ok(Write::AddLocation {
        project: p.project_id,
        place: Place::new(kind, p.device.as_deref(), &p.address)
            .map_err(|e| invalid(e.to_string()))?,
        authoritative: p.authoritative,
    })
}

/// Whether two names are the same but for their capitals.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub(crate) fn projects(tx: &Tx<'_>) -> Result<Vec<Versioned<Project>>, StorageError> {
    SqliteRepository::new().list(tx, u32::MAX)
}

/// The locations of one project, or of all, oldest first.
pub(crate) fn locations(
    tx: &Tx<'_>,
    of: Option<ProjectId>,
) -> Result<Vec<Versioned<Location>>, StorageError> {
    let mut all = SqliteRepository::<Location>::new().list(tx, u32::MAX)?;
    all.retain(|l| of.is_none_or(|p| l.value.project_id == p));
    Ok(all)
}

pub(crate) fn authoritative(
    locations: &[Versioned<Location>],
) -> impl Iterator<Item = &Versioned<Location>> {
    locations.iter().filter(|l| l.value.authoritative)
}

fn project(tx: &Tx<'_>, id: ProjectId) -> Result<Project, Fail> {
    match SqliteRepository::<Project>::new().get(tx, id)? {
        Some(p) => Ok(p.value),
        None => Err(StorageError::NotFound {
            kind: "project",
            id: id.to_string(),
        }
        .into()),
    }
}

/// A location that is still current.
fn current(tx: &Tx<'_>, id: LocationId) -> Result<Versioned<Location>, Fail> {
    let found = SqliteRepository::<Location>::new()
        .get(tx, id)?
        .ok_or(StorageError::NotFound {
            kind: "location",
            id: id.to_string(),
        })?;
    if found.value.status == LocationStatus::Retired {
        return Err(refuse(
            "this location is retired; add the place again if the project is back there",
            json!({"id": id}),
        ));
    }
    Ok(found)
}

fn refuse(why: &str, details: Value) -> Fail {
    ApiError::new(ErrorCode::InvalidState, why)
        .with_details(details)
        .into()
}

/// The project's authoritative location, if any, stops being so.
fn release(tx: &Tx<'_>, now: Timestamp, of: ProjectId) -> Result<Option<LocationId>, Fail> {
    let all = locations(tx, Some(of))?;
    let Some(old) = authoritative(&all).next() else {
        return Ok(None);
    };
    let released = Location {
        authoritative: false,
        ..old.value.clone()
    };
    SqliteRepository::new().update(tx, &released, old.version, now)?;
    Ok(Some(old.value.id))
}

impl Kernel {
    /// Carries out `w` in the command's transaction and says what it did.
    pub(super) fn plan_projects(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        w: &Write,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped_projects();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        let owner = owner(tx)?.ok_or_else(not_initialized)?.id;
        let ids = self.ids.as_ref();
        let event = |kind: &str, project: ProjectId, on: AnyId, was: Option<LocationId>| {
            let mut e = self.new_event(kind, owner, key)?;
            e.project_id = Some(project);
            about(
                &mut e,
                vec![on],
                was.into_iter().map(AnyId::from).collect(),
                vec![on],
            );
            Ok::<NewEvent, Fail>(e)
        };
        let (mut result, e) = match w {
            Write::CreateProject { name } => {
                if let Some(p) = projects(tx)?
                    .iter()
                    .find(|p| same_name(&p.value.name, name))
                {
                    return Err(refuse(
                        "there is already a project with this name",
                        json!({"id": p.value.id}),
                    ));
                }
                let project = Project {
                    id: ProjectId::generate(ids).map_err(id_failure)?,
                    name: name.clone(),
                    trust: ProjectTrust::default(),
                    intent: ExecutionIntent::default(),
                };
                SqliteRepository::new().insert(tx, &project, now)?;
                (
                    json!({"project_id": project.id, "trust": project.trust}),
                    event("project.created", project.id, project.id.into(), None)?,
                )
            }
            Write::AddLocation {
                project: of,
                place,
                authoritative,
            } => {
                project(tx, *of)?;
                let known = locations(tx, Some(*of))?
                    .into_iter()
                    .find(|l| l.value.place == *place && l.value.status == LocationStatus::Current);
                if let Some(l) = known {
                    return Err(refuse(
                        "the project already has this location",
                        json!({"id": l.value.id}),
                    ));
                }
                let was = if *authoritative {
                    release(tx, now, *of)?
                } else {
                    None
                };
                let location = Location {
                    id: LocationId::generate(ids).map_err(id_failure)?,
                    project_id: *of,
                    place: place.clone(),
                    status: LocationStatus::Current,
                    authoritative: *authoritative,
                    deletion_unit_id: DeletionUnitId::generate(ids).map_err(id_failure)?,
                };
                SqliteRepository::new().insert(tx, &location, now)?;
                let mut e = event("location.added", *of, location.id.into(), was)?;
                e.metadata.insert("kind".into(), json!(place.kind()));
                e.metadata
                    .insert("authoritative".into(), json!(authoritative));
                (
                    json!({"location_id": location.id, "project_id": of,
                           "authoritative": authoritative, "instead_of": was}),
                    e,
                )
            }
            Write::Choose { location } => {
                let chosen = current(tx, *location)?;
                let of = chosen.value.project_id;
                if chosen.value.authoritative {
                    return Err(refuse(
                        "this location is already the authoritative one",
                        json!({"id": location}),
                    ));
                }
                let was = release(tx, now, of)?;
                let next = Location {
                    authoritative: true,
                    ..chosen.value
                };
                SqliteRepository::new().update(tx, &next, chosen.version, now)?;
                (
                    json!({"location_id": location, "project_id": of,
                           "authoritative": true, "instead_of": was}),
                    event("location.chosen", of, (*location).into(), was)?,
                )
            }
            Write::Retire { location } => {
                let old = current(tx, *location)?;
                let (of, was) = (old.value.project_id, old.value.authoritative);
                let next = Location {
                    status: LocationStatus::Retired,
                    authoritative: false,
                    ..old.value
                };
                SqliteRepository::new().update(tx, &next, old.version, now)?;
                (
                    json!({"location_id": location, "project_id": of,
                           "was_authoritative": was}),
                    event("location.retired", of, (*location).into(), None)?,
                )
            }
        };
        if let Value::Object(answer) = &mut result {
            answer.insert("event_id".into(), json!(e.event_id));
        }
        Ok(Planned {
            result,
            events: vec![e],
        })
    }
}

fn shown(l: &Location) -> Value {
    json!({"location_id": l.id, "kind": l.place.kind(), "device": l.place.device(),
           "address": l.place.address(), "status": l.status, "authoritative": l.authoritative})
}

/// Every project, wherever it is, with its authoritative location.
pub(super) fn list(tx: &Tx<'_>, p: &api::ListLimit) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let found = SqliteRepository::<Project>::new().list(tx, limit + 1)?;
    let places = locations(tx, None)?;
    let rows = found
        .iter()
        .map(|p| {
            let place = authoritative(&places).find(|l| l.value.project_id == p.value.id);
            json!({"project_id": p.value.id, "name": p.value.name, "trust": p.value.trust,
                   "authoritative": place.map(|l| shown(&l.value))})
        })
        .collect();
    Ok(page("projects", rows, limit))
}

/// A project and its locations, the current ones first.
pub(super) fn show(tx: &Tx<'_>, p: &api::ProjectRef) -> Result<Value, Fail> {
    let project = project(tx, p.project_id)?;
    let mut places = locations(tx, Some(project.id))?;
    places.sort_by_key(|l| l.value.status == LocationStatus::Retired);
    let limit = super::knowledge::MAX_LISTED;
    let rows = places.iter().map(|l| shown(&l.value)).collect();
    let mut answer = page("locations", rows, limit);
    answer["project"] = json!({"project_id": project.id, "name": project.name,
                               "trust": project.trust, "intent": project.intent});
    Ok(answer)
}

/// The one place that counts. Without one this refuses: another copy may be
/// old, and nobody would notice.
pub(super) fn resolve(tx: &Tx<'_>, p: &api::ProjectResolve) -> Result<Value, Fail> {
    let project = match (p.project_id, &p.name) {
        (Some(id), None) => project(tx, id)?,
        (None, Some(name)) => projects(tx)?
            .into_iter()
            .map(|p| p.value)
            .find(|p| same_name(&p.name, name.trim()))
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "no project has this name"))?,
        _ => return Err(invalid("give project_id or name, one of them".into()).into()),
    };
    let places = locations(tx, Some(project.id))?;
    let Some(place) = authoritative(&places).next() else {
        let current = places
            .iter()
            .filter(|l| l.value.status == LocationStatus::Current);
        return Err(refuse(
            "the project has no authoritative location; add one, or choose one of those it has",
            json!({"project_id": project.id, "current_locations": current.count()}),
        ));
    };
    Ok(
        json!({"project_id": project.id, "name": project.name, "trust": project.trust,
             "location": shown(&place.value)}),
    )
}
