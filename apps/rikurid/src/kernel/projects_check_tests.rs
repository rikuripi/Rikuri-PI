//! A defect in a registry command is refused before it commits (S01.06), as
//! `sources_check_tests.rs` shows for sources: each test plants one, and the
//! command must be refused for that reason and keep nothing.

use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{ProjectId, SystemClock, SystemIdSource};
use rikuri_projects::{Place, PlaceKind};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::projects::Write;
use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn keyed(cmd: &str, params: Value, key: &str) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("project-key-{key}"))
}

fn id<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).expect("an ID")
}

fn place(address: &str) -> Place {
    Place::new(PlaceKind::GitRemote, None, address).expect("a place")
}

/// A home with a project in two places, the first authoritative, a second
/// project, and an honest request of each kind.
struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    project: ProjectId,
    other: ProjectId,
    first: Value,
    second: Value,
    create: Request,
    add: Request,
    add_main: Request,
    choose: Request,
    retire: Request,
}

fn world() -> World {
    let dir = tempfile::tempdir().expect("tempdir");
    let k = Kernel::open(
        &dir.path().join("home"),
        KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash: Box::new(NoCrash),
            idempotency: Idempotency::Enforced,
        },
    )
    .expect("kernel opens");
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    let project = |name: &str| {
        let made = ok(k.handle(&keyed(command::PROJECT_CREATE, json!({"name": name}), name)));
        id::<ProjectId>(&made["project_id"])
    };
    let (project, other) = (project("One"), project("Two"));
    let add = |address: &str, main: bool, key: &str| {
        keyed(
            command::LOCATION_ADD,
            json!({"project_id": project, "kind": "git_remote", "address": address,
                   "authoritative": main}),
            key,
        )
    };
    let first = ok(k.handle(&add("h:first", true, "first")))["location_id"].clone();
    let second = ok(k.handle(&add("h:second", false, "second")))["location_id"].clone();
    World {
        create: keyed(command::PROJECT_CREATE, json!({"name": "New"}), "a"),
        add: add("h:third", false, "b"),
        add_main: add("h:fourth", true, "c"),
        choose: keyed(
            command::LOCATION_CHOOSE,
            json!({"location_id": second}),
            "d",
        ),
        retire: keyed(
            command::LOCATION_RETIRE,
            json!({"location_id": second}),
            "e",
        ),
        _dir: dir,
        k,
        project,
        other,
        first,
        second,
    }
}

impl World {
    /// Every honest request still works, and the ledger agrees.
    fn works(&self) {
        for req in [
            &self.create,
            &self.add,
            &self.add_main,
            &self.choose,
            &self.retire,
        ] {
            ok(self.k.handle(req));
        }
        let problems = self.k.check_consistency().problems;
        assert!(problems.is_empty(), "{problems:?}");
    }
}

fn snapshot(k: &Kernel) -> Vec<String> {
    k.store()
        .read(|tx| -> Result<Vec<String>, StorageError> {
            let mut all = vec![];
            for sql in [
                "SELECT id || version || updated_at_ms || body FROM objects ORDER BY id",
                "SELECT CAST(seq AS TEXT) || event_id FROM events ORDER BY seq",
                "SELECT idempotency_key || response FROM idempotency ORDER BY 1",
            ] {
                let mut st = tx.prepare(sql)?;
                let rows = st.query_map([], |r| r.get::<_, String>(0))?;
                all.extend(rows.collect::<Result<Vec<_>, _>>()?);
            }
            Ok(all)
        })
        .expect("snapshot reads")
}

/// Sends `req` with the planted defect; it must be refused for `reason`.
fn refused(k: &Kernel, req: &Request, reason: &str) {
    let before = snapshot(k);
    let r = k.handle(req);
    plant::clear();
    let e = r.error.unwrap_or_else(|| panic!("{reason}: not refused"));
    assert_eq!(e.code, ErrorCode::Internal, "{e:?}");
    assert!(e.message.contains(reason), "expected {reason:?} in {e:?}");
    assert!(snapshot(k) == before, "{reason}: something was promoted");
    assert!(k.quarantined().is_none(), "{reason}: quarantined");
}

#[test]
fn a_plan_that_does_something_else_is_refused() {
    let w = world();
    let name = |n: &str| Write::CreateProject { name: n.into() };
    let add = |project, address: &str, authoritative| Write::AddLocation {
        project,
        place: place(address),
        authoritative,
    };
    let (first, second) = (id(&w.first), id(&w.second));
    for (req, instead, reason) in [
        (&w.create, name("Other"), "in: name"),
        (&w.create, add(w.project, "h:third", false), "does not name"),
        (&w.add, name("New"), "does not name"),
        (&w.add, add(w.project, "h:else", false), "in: place"),
        (&w.add, add(w.other, "h:third", false), "in: project_id"),
        (&w.add, add(w.project, "h:third", true), "in: authoritative"),
        (
            &w.add_main,
            add(w.project, "h:fourth", false),
            "in: authoritative",
        ),
        (&w.choose, Write::Retire { location: second }, "in: "),
        (&w.choose, Write::Retire { location: first }, "in: "),
        (
            &w.retire,
            Write::Retire { location: first },
            "does not name",
        ),
        (&w.retire, Write::Choose { location: second }, "in: "),
    ] {
        plant::swap_projects(instead);
        refused(&w.k, req, reason);
    }
    w.works();
}

/// A row changed, added or taken away beside the honest write.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let w = world();
    let newest = |kind: &str, set: &str| {
        format!(
            "UPDATE objects SET {set} WHERE id = (SELECT max(id) FROM objects WHERE kind = '{kind}')"
        )
    };
    let body = |path: &str, value: &str| format!("body = json_set(body, '$.{path}', {value})");
    let first = w.first.as_str().expect("an ID");
    let of_first = |set: &str| format!("UPDATE objects SET {set} WHERE id = '{first}'");
    let shared = "UPDATE objects SET (deletion_unit_id, body) =
            (SELECT o.deletion_unit_id, json_set(objects.body, '$.deletion_unit_id', o.deletion_unit_id)
               FROM objects o WHERE o.kind = 'location' AND o.id < objects.id LIMIT 1)
          WHERE id = (SELECT max(id) FROM objects WHERE kind = 'location')";
    for (req, statement, reason) in [
        (
            &w.create,
            newest("project", &body("trust", "'trusted_scoped_execute'")),
            "in: trust",
        ),
        (
            &w.create,
            newest("project", &body("intent", "'private'")),
            "in: intent",
        ),
        (&w.create, newest("project", "version = 2"), "in: version"),
        (
            &w.create,
            newest("project", "created_at_ms = 7"),
            "in: created_at",
        ),
        (
            &w.create,
            newest("project", "updated_at_ms = 7"),
            "in: updated_at",
        ),
        (&w.create, of_first("updated_at_ms = 7"), "rows changed"),
        (
            &w.add,
            newest("location", &body("status", "'retired'")),
            "in: status",
        ),
        (&w.add, shared.to_owned(), "no deletion unit of its own"),
        (&w.add, of_first("updated_at_ms = 7"), "rows changed"),
        // the place that counted before must stop, and only that
        (
            &w.add_main,
            of_first(&body("authoritative", "json('true')")),
            "in: authoritative",
        ),
        (
            &w.choose,
            of_first(&body("status", "'retired'")),
            "in: status",
        ),
        (&w.choose, of_first("version = 9"), "in: version"),
        (
            &w.retire,
            of_first(&body("authoritative", "json('false')")),
            "rows changed",
        ),
        (
            &w.retire,
            newest("location", "created_at_ms = 7"),
            "in: created_at",
        ),
    ] {
        plant::alter(move |tx: &Tx<'_>, _| {
            assert_eq!(
                tx.execute(&statement, []).expect("planted"),
                1,
                "{statement}"
            );
        });
        refused(&w.k, req, reason);
    }
    for (req, kind) in [(&w.create, "project"), (&w.add, "location")] {
        plant::alter(move |tx: &Tx<'_>, _| {
            tx.execute(
                "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = ?1)",
                [kind],
            )
            .expect("planted");
        });
        let reason = if kind == "project" {
            "is not stored"
        } else {
            "does not name"
        };
        refused(&w.k, req, reason);
    }
    w.works();
}

/// What the refusals of the plan stand for is checked again from the rows
/// before the command.
#[test]
fn a_write_that_should_have_been_refused_is_refused() {
    let w = world();
    let rename = |table: &'static str, set: String| {
        move |tx: &Tx<'_>, _: &mut Planned| {
            let sql = format!(
                "UPDATE objects SET {set} WHERE id = (SELECT max(id) FROM objects WHERE kind = '{table}')"
            );
            assert_eq!(tx.execute(&sql, []).expect("planted"), 1);
        }
    };
    // asked for what is there, planned under another name, renamed back
    let twin = keyed(command::PROJECT_CREATE, json!({"name": "ONE"}), "twin");
    plant::swap_projects(Write::CreateProject { name: "x".into() });
    plant::alter(rename(
        "project",
        "body = json_set(body, '$.name', 'ONE')".into(),
    ));
    refused(&w.k, &twin, "was there already");
    let twin = keyed(
        command::LOCATION_ADD,
        json!({"project_id": w.project, "kind": "git_remote", "address": "h:first"}),
        "again",
    );
    plant::swap_projects(Write::AddLocation {
        project: w.project,
        place: place("h:x"),
        authoritative: false,
    });
    plant::alter(rename(
        "location",
        "body = json_set(body, '$.place.address', 'h:first')".into(),
    ));
    refused(&w.k, &twin, "was there already");
    // choosing what counts already, or what is retired
    let already = keyed(
        command::LOCATION_CHOOSE,
        json!({"location_id": w.first}),
        "f",
    );
    let second = || Write::Choose {
        location: id(&w.second),
    };
    plant::swap_projects(second());
    refused(&w.k, &already, "does not name");
    // the same, with the event naming it: it cannot have stopped counting
    plant::swap_projects(second());
    let first: rikuri_domain::LocationId = id(&w.first);
    plant::alter(move |_, planned| {
        planned.events[0].subject_ids = vec![first.into()];
    });
    refused(&w.k, &already, "in: ");
    w.works();
    let retired = keyed(
        command::LOCATION_RETIRE,
        json!({"location_id": w.second}),
        "g",
    );
    plant::swap_projects(Write::Retire {
        location: id(&w.first),
    });
    refused(&w.k, &retired, "does not name");
}

#[test]
fn an_event_or_answer_that_differs_from_its_spec_is_refused() {
    let w = world();
    let other = w.other;
    type Change = Box<dyn Fn(&mut Planned)>;
    let cases: Vec<(&Request, Change, &str)> = vec![
        (
            &w.add,
            Box::new(move |p| p.events[0].project_id = Some(other)),
            "is not about project",
        ),
        (
            &w.create,
            Box::new(|p| p.events[0].project_id = None),
            "is not about project",
        ),
        (
            &w.choose,
            Box::new(|p| p.events[0].input_refs.clear()),
            "in: input_refs",
        ),
        (
            &w.add,
            Box::new(|p| {
                p.events[0]
                    .metadata
                    .insert("address".into(), json!("h:third"));
            }),
            "in: metadata",
        ),
        (
            &w.retire,
            Box::new(|p| {
                p.events[0].metadata.insert("x".into(), json!(1));
            }),
            "in: metadata",
        ),
        (
            &w.add_main,
            Box::new(|p| p.events[0].subject_ids.clear()),
            "does not name",
        ),
        (
            &w.create,
            Box::new(|p| p.result["trust"] = json!("trusted_scoped_execute")),
            "in: trust",
        ),
        (
            &w.add_main,
            Box::new(|p| p.result["instead_of"] = json!(null)),
            "in: instead_of",
        ),
        (
            &w.choose,
            Box::new(|p| p.result["instead_of"] = json!(null)),
            "in: instead_of",
        ),
        (
            &w.retire,
            Box::new(|p| p.result["was_authoritative"] = json!(true)),
            "in: was_authoritative",
        ),
        (
            &w.create,
            Box::new(|p| {
                let twice = p.events[0].clone();
                p.events.push(rikuri_ledger::NewEvent {
                    event_id: rikuri_domain::EventId::generate(&SystemIdSource::new()).expect("ID"),
                    ..twice
                });
            }),
            "appended 2",
        ),
    ];
    for (req, change, reason) in cases {
        plant::alter(move |_, p| change(p));
        refused(&w.k, req, reason);
    }
    w.works();
}
