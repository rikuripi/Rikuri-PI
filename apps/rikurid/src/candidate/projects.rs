//! Each registry command's exact effect (S01.06), checked before it commits,
//! as `knowledge.rs` does for the knowledge tables: the rows the command
//! names as they were ([`Before`]), the same rows now, the one event, the
//! answer, and how many rows the whole transaction changed.

use rikuri_domain::{ActorId, AnyId, ExecutionIntent, LocationId, ProjectId, ProjectTrust};
use rikuri_ledger::Event;
use rikuri_storage::{
    Entity, Repository, SqliteRepository, StorageError, Tx, Versioned, deletion_unit_size,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::knowledge::{Done, Effect};
use super::ledger_failure;
use super::spec::expect;
use crate::entities::{Location, LocationStatus, Owner, Project};
use crate::kernel::projects::{Write, authoritative, locations, projects, same_name};

/// What a registry command starts from.
pub(crate) struct Before {
    owner: Option<ActorId>,
    /// The project the command is about; none for a new one.
    project: Option<ProjectId>,
    /// All locations of that project.
    locations: Vec<Versioned<Location>>,
    /// Whether what the command makes is there already.
    taken: bool,
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let owner = SqliteRepository::<Owner>::new().list(tx, 1)?;
        let of = match w {
            Write::CreateProject { .. } => None,
            Write::AddLocation { project, .. } => SqliteRepository::<Project>::new()
                .get(tx, *project)?
                .map(|p| p.value.id),
            Write::Choose { location } | Write::Retire { location } => {
                SqliteRepository::<Location>::new()
                    .get(tx, *location)?
                    .map(|l| l.value.project_id)
            }
        };
        let locations = match of {
            Some(p) => locations(tx, Some(p))?,
            None => vec![],
        };
        let taken = match w {
            Write::CreateProject { name } => {
                projects(tx)?.iter().any(|p| same_name(&p.value.name, name))
            }
            Write::AddLocation { place, .. } => locations
                .iter()
                .any(|l| l.value.place == *place && l.value.status == LocationStatus::Current),
            Write::Choose { .. } | Write::Retire { .. } => false,
        };
        Ok(Before {
            owner: owner.into_iter().next().map(|o| o.value.id),
            project: of,
            locations,
            taken,
        })
    }

    fn current(&self, id: LocationId) -> Option<&Versioned<Location>> {
        self.locations
            .iter()
            .find(|l| l.value.id == id && l.value.status == LocationStatus::Current)
    }
}

/// The problems with what registry command `w` wrote, appended and answers,
/// against its spec. Empty when they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    w: &Write,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let mut problems = vec![];
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let [e] = appended.as_slice() else {
        return Ok(vec![format!(
            "a registry command appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some(owner) = before.owner else {
        return Ok(vec![
            "a registry command ran in a store with no owner".into(),
        ]);
    };
    if before.taken {
        problems.push("a registry command made something that was there already".into());
    }
    let Some((project, effect)) = effect(tx, w, before, e, &mut problems)? else {
        problems.push(format!(
            "this command does not name, in {} event {}, rows it could have written",
            e.event_type, e.event_id
        ));
        return Ok(problems);
    };
    if e.project_id != Some(project) {
        problems.push(format!(
            "event {} is not about project {project}",
            e.event_id
        ));
    }
    // compared above: an `Effect` knows no project
    let e = Event {
        project_id: None,
        ..e.clone()
    };
    effect.compare(owner, &e, done, answer, &mut problems);
    Ok(problems)
}

/// The project the command is about and its effect, with the rows checked on
/// the way; `None` when the event or the rows before do not name what the
/// command needs.
fn effect(
    tx: &Tx<'_>,
    w: &Write,
    before: &Before,
    e: &Event,
    problems: &mut Vec<String>,
) -> Result<Option<(ProjectId, Effect)>, StorageError> {
    let Some(&subject) = e.subject_ids.first() else {
        return Ok(None);
    };
    let one = |event, inputs: Option<LocationId>, metadata, answer, rows| Effect {
        event,
        subjects: vec![subject],
        inputs: inputs.into_iter().map(AnyId::from).collect(),
        results: vec![subject],
        metadata,
        answer,
        rows,
    };
    if let Write::CreateProject { name } = w {
        let Ok(id) = subject.downcast() else {
            return Ok(None);
        };
        let project = Project {
            id,
            name: name.clone(),
            trust: ProjectTrust::UntrustedRead,
            intent: ExecutionIntent::Auto,
        };
        row(tx, id, &project, None, e, problems)?;
        let answer = json!({"project_id": id, "trust": project.trust});
        let effect = one("project.created", None, json!({}), answer, 1);
        return Ok(Some((id, effect)));
    }
    let (Some(of), Ok(id)) = (before.project, subject.downcast::<LocationId>()) else {
        return Ok(None);
    };
    // the place that counted until now, if this command names another
    let was = match w {
        Write::Choose { .. }
        | Write::AddLocation {
            authoritative: true,
            ..
        } => authoritative(&before.locations).next(),
        _ => None,
    };
    if let Some(old) = was {
        let released = Location {
            authoritative: false,
            ..old.value.clone()
        };
        row(tx, old.value.id, &released, Some(old), e, problems)?;
    }
    let (rows, was) = (1 + usize::from(was.is_some()), was.map(|l| l.value.id));
    let effect = match w {
        Write::CreateProject { .. } => return Ok(None),
        Write::AddLocation {
            place,
            authoritative,
            ..
        } => {
            let Some(now) = SqliteRepository::<Location>::new().get(tx, id)? else {
                return Ok(None);
            };
            // a unit of its own, so forgetting this one forgets nothing else
            let unit = now.value.deletion_unit_id;
            if deletion_unit_size(tx, unit)? != 1 {
                problems.push(format!("{id} has no deletion unit of its own"));
            }
            let expected = Location {
                id,
                project_id: of,
                place: place.clone(),
                status: LocationStatus::Current,
                authoritative: *authoritative,
                deletion_unit_id: unit,
            };
            row(tx, id, &expected, None, e, problems)?;
            one(
                "location.added",
                was,
                json!({"kind": place.kind(), "authoritative": authoritative}),
                json!({"location_id": id, "project_id": of, "authoritative": authoritative,
                       "instead_of": was}),
                rows,
            )
        }
        Write::Choose { location } => {
            let old = before
                .current(*location)
                .filter(|l| l.value.id == id && !l.value.authoritative);
            let Some(old) = old else {
                return Ok(None);
            };
            let expected = Location {
                authoritative: true,
                ..old.value.clone()
            };
            row(tx, id, &expected, Some(old), e, problems)?;
            one(
                "location.chosen",
                was,
                json!({}),
                json!({"location_id": id, "project_id": of, "authoritative": true,
                       "instead_of": was}),
                rows,
            )
        }
        Write::Retire { location } => {
            let Some(old) = before.current(*location).filter(|l| l.value.id == id) else {
                return Ok(None);
            };
            let expected = Location {
                status: LocationStatus::Retired,
                authoritative: false,
                ..old.value.clone()
            };
            row(tx, id, &expected, Some(old), e, problems)?;
            one(
                "location.retired",
                None,
                json!({}),
                json!({"location_id": id, "project_id": of,
                       "was_authoritative": old.value.authoritative}),
                rows,
            )
        }
    };
    Ok(Some((of, effect)))
}

/// The stored row must be `expected`, one version after `old` or new, and
/// written at the event's time.
fn row<T: Entity + PartialEq + Clone>(
    tx: &Tx<'_>,
    id: T::Id,
    expected: &T,
    old: Option<&Versioned<T>>,
    e: &Event,
    problems: &mut Vec<String>,
) -> Result<(), StorageError> {
    #[derive(PartialEq, Serialize)]
    struct Row<T> {
        #[serde(flatten)]
        value: T,
        version: u64,
        created_at: rikuri_domain::Timestamp,
        updated_at: rikuri_domain::Timestamp,
    }
    let Some(now) = SqliteRepository::<T>::new().get(tx, id)? else {
        problems.push(format!("{id} is not stored"));
        return Ok(());
    };
    let expected = Row {
        value: expected.clone(),
        version: old.map_or(1, |o| o.version + 1),
        created_at: old.map_or(e.recorded_at, |o| o.created_at),
        updated_at: e.recorded_at,
    };
    let now = Row {
        value: now.value,
        version: now.version,
        created_at: now.created_at,
        updated_at: now.updated_at,
    };
    expect(problems, id.to_string(), &expected, &now);
    Ok(())
}
