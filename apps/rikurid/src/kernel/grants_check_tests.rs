//! A defect in a grant command is refused before it commits (S01.15), as
//! `projects_check_tests.rs` shows for the registry: each test plants one, and
//! the command must be refused for that reason and keep nothing.

use std::collections::BTreeSet;

use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{AnyId, SystemClock, SystemIdSource, Timestamp};
use rikuri_knowledge::{GrantUse, RecipientKind};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::grants::Write;
use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

const FRIEND: &str = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV";
const END: i64 = 9_000_000_000_000;

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn keyed(cmd: &str, params: Value, key: &str) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("grant-key-{key}"))
}

fn id<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).expect("an ID")
}

/// A home with a normal and a private concept, a note, two grants of which
/// the second is revoked, and an honest request of each kind.
struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    concept: Value,
    private: Value,
    note: Value,
    first: Value,
    second: Value,
    create: Request,
    revoke: Request,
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
    let made = |cmd: &str, params: Value, key: &str| ok(k.handle(&keyed(cmd, params, key)));
    made(command::SPACE_CREATE, json!({"name": "P"}), "space");
    let concept = |label: &str, class: &str| {
        let params = json!({"label": label, "privacy_class": class});
        made(command::CONCEPT_CREATE, params, label)["concept_id"].clone()
    };
    let (normal, private) = (concept("Tea", "normal"), concept("Wine", "private"));
    let note = made(
        command::SOURCE_CAPTURE,
        json!({"kind": "markdown_note", "text": "words"}),
        "note",
    );
    let grant = |key: &str| {
        keyed(
            command::GRANT_CREATE,
            json!({"recipient_kind": "person", "recipient": FRIEND, "uses": ["read"],
                   "objects": [normal, private], "expires_at": END}),
            key,
        )
    };
    let first = ok(k.handle(&grant("first")))["grant_id"].clone();
    let second = ok(k.handle(&grant("second")))["grant_id"].clone();
    let revoke = |g: &Value, key: &str| keyed(command::GRANT_REVOKE, json!({"grant_id": g}), key);
    ok(k.handle(&revoke(&second, "gone")));
    World {
        create: grant("a"),
        revoke: revoke(&first, "b"),
        _dir: dir,
        k,
        concept: normal,
        private,
        note,
        first,
        second,
    }
}

impl World {
    /// What `create` asks for.
    fn asked(&self) -> Write {
        Write::Create {
            recipient_kind: RecipientKind::Person,
            recipient: FRIEND.parse().expect("an ID"),
            objects: BTreeSet::from([id(&self.concept), id(&self.private)]),
            uses: BTreeSet::from([GrantUse::Read]),
            expires_at: Some(Timestamp(END)),
        }
    }

    /// Both honest requests still work, and the ledger agrees.
    fn works(&self) {
        for req in [&self.create, &self.revoke] {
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
                "SELECT json_array(grant_id, recipient_id, may_read, object_count,
                        privacy_class, revoked_at_ms) FROM grant ORDER BY 1",
                "SELECT grant_id || object_id FROM grant_object ORDER BY 1",
                "SELECT concept_id || status FROM concept ORDER BY 1",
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
    assert_eq!(e.code, ErrorCode::Internal, "{reason}: {e:?}");
    assert!(e.message.contains(reason), "expected {reason:?} in {e:?}");
    assert!(snapshot(k) == before, "{reason}: something was promoted");
    assert!(k.quarantined().is_none(), "{reason}: quarantined");
}

#[test]
fn a_plan_that_does_something_else_is_refused() {
    let w = world();
    let with = |change: &dyn Fn(&mut Write)| {
        let mut asked = w.asked();
        change(&mut asked);
        asked
    };
    let other: AnyId = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().expect("an ID");
    let cases: Vec<(&Request, Write, &str)> = vec![
        (
            &w.create,
            with(&|w| {
                if let Write::Create { recipient, .. } = w {
                    *recipient = other;
                }
            }),
            "in: recipient",
        ),
        (
            &w.create,
            with(&|w| {
                if let Write::Create { recipient_kind, .. } = w {
                    *recipient_kind = RecipientKind::Agent;
                }
            }),
            "in: recipient_kind",
        ),
        (
            &w.create,
            with(&|w| {
                if let Write::Create { uses, .. } = w {
                    uses.insert(GrantUse::Reshare);
                }
            }),
            "in: uses",
        ),
        (
            &w.create,
            with(&|w| {
                if let Write::Create { expires_at, .. } = w {
                    *expires_at = None;
                }
            }),
            "in: expires_at",
        ),
        (
            &w.create,
            with(&|to| {
                if let Write::Create { objects, .. } = to {
                    objects.remove(&id(&w.concept));
                }
            }),
            "in: objects",
        ),
        (
            &w.create,
            with(&|to| {
                if let Write::Create { objects, .. } = to {
                    objects.insert(id(&w.note["source_id"]));
                }
            }),
            "in: objects",
        ),
        (
            &w.create,
            Write::Revoke {
                grant: id(&w.first),
            },
            "in: ",
        ),
        (&w.revoke, w.asked(), "does not name"),
    ];
    for (req, instead, reason) in cases {
        plant::swap_grants(instead);
        refused(&w.k, req, reason);
    }
    w.works();
}

/// A row changed beside the honest write.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let w = world();
    let newest = |set: &str| {
        format!(
            "DROP TRIGGER grant_immutable;
             UPDATE grant SET {set} WHERE grant_id = (SELECT max(grant_id) FROM grant)"
        )
    };
    let first = w.first.as_str().expect("an ID");
    let concept = w.concept.as_str().expect("an ID");
    let note_unit = w.note["deletion_unit_id"].as_str().expect("an ID");
    for (req, sql, reason) in [
        (
            &w.create,
            newest("privacy_class = 'secret'"),
            "in: privacy_class",
        ),
        (&w.create, newest("created_at_ms = 7"), "in: created_at"),
        (
            &w.create,
            newest(&format!(
                "created_by = '{FRIEND}', recipient_id = created_by"
            )),
            "in: created_by, recipient",
        ),
        (
            &w.create,
            newest("revoked_by = created_by, revoked_at_ms = 7"),
            "in: revoked_at, revoked_by",
        ),
        (
            &w.create,
            newest(&format!("deletion_unit_id = '{note_unit}'")),
            "no deletion unit of its own",
        ),
        (
            &w.create,
            newest(&format!(
                "deletion_unit_id = (SELECT deletion_unit_id FROM concept WHERE concept_id = '{concept}')"
            )),
            "no deletion unit of its own",
        ),
        // another grant, or anything else
        (
            &w.create,
            format!(
                "UPDATE grant SET revoked_by = '{FRIEND}', revoked_at_ms = 7 WHERE grant_id = '{first}'"
            ),
            "rows changed",
        ),
        (
            &w.create,
            format!("UPDATE concept SET status = 'deprecated' WHERE concept_id = '{concept}'"),
            "rows changed",
        ),
        (
            &w.revoke,
            format!(
                "DROP TRIGGER grant_immutable; UPDATE grant SET revoked_at_ms = 7 WHERE grant_id = '{first}'"
            ),
            "in: revoked_at",
        ),
        (
            &w.revoke,
            format!(
                "DROP TRIGGER grant_immutable; UPDATE grant SET revoked_by = '{FRIEND}' WHERE grant_id = '{first}'"
            ),
            "in: revoked_by",
        ),
        (
            &w.revoke,
            format!(
                "DROP TRIGGER grant_immutable; UPDATE grant SET may_export = 1 WHERE grant_id = '{first}'"
            ),
            "in: uses",
        ),
        (
            &w.revoke,
            format!("UPDATE concept SET status = 'deprecated' WHERE concept_id = '{concept}'"),
            "rows changed",
        ),
    ] {
        // dropping the trigger goes with the refused transaction
        plant::alter(move |tx: &Tx<'_>, _| tx.execute_batch(&sql).expect("planted"));
        refused(&w.k, req, reason);
    }
    w.works();
}

/// What the refusals of the plan stand for is checked again from the rows
/// before the command.
#[test]
fn a_write_that_should_have_been_refused_is_refused() {
    let w = world();
    // revoked once: the plan revokes another, and the event names this one
    let again = keyed(
        command::GRANT_REVOKE,
        json!({"grant_id": w.second}),
        "again",
    );
    let first = Write::Revoke {
        grant: id(&w.first),
    };
    plant::swap_grants(first.clone());
    refused(&w.k, &again, "does not name");
    plant::swap_grants(first);
    let second: AnyId = id(&w.second);
    plant::alter(move |_, planned| planned.events[0].subject_ids = vec![second]);
    refused(&w.k, &again, "was revoked already");

    // a forgotten note: the plan leaves it out
    let unit = json!({"deletion_unit_id": w.note["deletion_unit_id"]});
    ok(w.k.handle(&keyed(command::CONTENT_FORGET, unit, "forget")));
    let note = &w.note["source_id"];
    let share = keyed(
        command::GRANT_CREATE,
        json!({"recipient_kind": "person", "recipient": FRIEND, "uses": ["read"],
               "objects": [note, w.concept, w.private], "expires_at": END}),
        "share-note",
    );
    plant::swap_grants(w.asked());
    refused(&w.k, &share, "which cannot be shared");
    w.works();
}

#[test]
fn an_event_or_answer_that_differs_from_its_spec_is_refused() {
    let w = world();
    type Change = Box<dyn Fn(&mut Planned)>;
    let said = |name: &'static str, value: Value| -> Change {
        Box::new(move |p| {
            p.events[0].metadata.insert(name.into(), value.clone());
        })
    };
    let cases: Vec<(&Request, Change, &str)> = vec![
        (&w.create, said("uses", json!(["export"])), "in: metadata"),
        (&w.create, said("expires_at", json!(null)), "in: metadata"),
        (&w.create, said("recipient_id", json!("x")), "in: metadata"),
        (&w.revoke, said("x", json!(1)), "in: metadata"),
        (
            &w.create,
            Box::new(|p| p.events[0].input_refs.truncate(1)),
            "in: input_refs",
        ),
        (
            &w.create,
            Box::new(|p| p.events[0].result_refs.clear()),
            "in: result_refs",
        ),
        (
            &w.create,
            Box::new(|p| p.events[0].subject_ids.clear()),
            "does not name",
        ),
        (
            &w.create,
            Box::new(|p| p.result["inert"] = json!(false)),
            "in: inert",
        ),
        (
            &w.create,
            Box::new(|p| p.result["privacy_class"] = json!("normal")),
            "in: privacy_class",
        ),
        (
            &w.revoke,
            Box::new(|p| p.result["revoked_at"] = json!(7)),
            "in: revoked_at",
        ),
        (
            &w.revoke,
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
