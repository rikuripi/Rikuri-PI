//! A defect in an idea command is refused before it commits (S01.02), as
//! `content_check_tests.rs` shows for content: each test plants one, and the
//! command must be refused for that reason and keep nothing.

use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{ActorId, EventId, IdeaId, PrivacyClass, SystemClock, SystemIdSource};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::ideas::Write;
use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;
use crate::entities::IdeaState;

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn keyed(cmd: &str, params: Value, key: &str) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("idea-key-{key}"))
}

/// A home with two ideas, unless `empty`, and an honest request of each kind.
struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    ideas: Vec<Value>,
    capture: Request,
}

fn world(empty: bool) -> World {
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
    ok(k.handle(&keyed(command::SPACE_CREATE, json!({"name": "P"}), "space")));
    let ideas = ["one", "two"][..if empty { 0 } else { 2 }]
        .iter()
        .map(|t| ok(k.handle(&keyed(command::IDEA_CAPTURE, json!({"text": t}), t))))
        .collect();
    let new = json!({"text": "t", "privacy_class": "private"});
    World {
        _dir: dir,
        k,
        ideas,
        capture: keyed(command::IDEA_CAPTURE, new, "capture"),
    }
}

impl World {
    fn id(&self, i: usize) -> IdeaId {
        serde_json::from_value(self.ideas[i]["idea_id"].clone()).expect("an ID")
    }

    /// Asks for idea `i` to become `state`.
    fn mark(&self, i: usize, state: &str) -> Request {
        let params = json!({"idea_id": self.id(i), "state": state});
        keyed(command::IDEA_MARK, params, &format!("mark-{i}-{state}"))
    }

    /// Both honest requests still work, and the ledger agrees.
    fn works(&self) {
        ok(self.k.handle(&self.capture));
        ok(self.k.handle(&self.mark(0, "exploring")));
        let problems = self.k.check_consistency().problems;
        assert!(problems.is_empty(), "{problems:?}");
    }
}

fn snapshot(k: &Kernel) -> Vec<String> {
    k.store()
        .read(|tx| -> Result<Vec<String>, StorageError> {
            let mut all = vec![];
            for table in [
                "objects",
                "events",
                "idempotency",
                "space",
                "content_space_key",
                "content_unit_key",
                "content_unit",
                "content_item",
            ] {
                let mut st = tx.prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))?;
                let width = st.column_count();
                let mut rows = st.query([])?;
                while let Some(r) = rows.next()? {
                    let cells: Result<Vec<_>, _> = (0..width)
                        .map(|i| r.get_ref(i).map(|v| format!("{v:?}")))
                        .collect();
                    all.push(format!("{table}: {}", cells?.join("|")));
                }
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
    assert_ne!(e.code, ErrorCode::IdempotencyConflict);
    assert!(e.message.contains(reason), "expected {reason:?} in {e:?}");
    assert!(snapshot(k) == before, "{reason}: something was promoted");
    assert!(k.quarantined().is_none(), "{reason}: quarantined");
}

#[test]
fn a_plan_that_does_something_else_is_refused() {
    let w = world(false);
    let text = |text: &str, privacy| Write::Capture {
        text: text.into(),
        privacy,
    };
    let to = |i: usize, state| Write::Mark {
        idea: w.id(i),
        state,
    };
    let (honest, adopt) = (&w.capture, &w.mark(0, "adopted"));
    for (req, instead, reason) in [
        (
            honest,
            text("other", PrivacyClass::Private),
            "does not read back as the idea given",
        ),
        (honest, text("t", PrivacyClass::Normal), "in: privacy_class"),
        (honest, to(0, IdeaState::Adopted), "does not name the idea"),
        (adopt, to(0, IdeaState::Rejected), "in: state"),
        (adopt, to(1, IdeaState::Adopted), "in: state"),
        (adopt, text("t", PrivacyClass::Private), "in: state"),
    ] {
        plant::swap_ideas(instead);
        refused(&w.k, req, reason);
    }
    w.works();
}

/// A row changed, added or taken away beside the honest write.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let w = world(false);
    let newest = |set: &str| {
        format!(
            "UPDATE objects SET {set} WHERE id = (SELECT max(id) FROM objects WHERE kind = 'idea')"
        )
    };
    let of = |i: usize, set: &str| format!("UPDATE objects SET {set} WHERE id = '{}'", w.id(i));
    let state = "body = json_set(body, '$.state', 'adopted')";
    let author = "body = json_set(body, '$.created_by', 'actor_01ARZ3NDEKTSV4RRFFQ69G5FAV')";
    let words = format!(
        "body = json_set(body, '$.content_id', '{}')",
        w.ideas[1]["content_id"].as_str().expect("an ID")
    );
    let item = |set: &str| {
        format!("UPDATE content_item SET {set} WHERE rowid = (SELECT max(rowid) FROM content_item)")
    };
    let shared = "INSERT INTO objects
            (id, kind, schema_version, version, created_at_ms, updated_at_ms, privacy_class,
             deletion_unit_id, body)
          SELECT 'idea_01ARZ3NDEKTSV4RRFFQ69G5FAV', kind, schema_version, version,
             created_at_ms, updated_at_ms, privacy_class, deletion_unit_id, body
            FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'idea')";
    let gone = "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'idea')";
    let (capture, mark) = (&w.capture, &w.mark(0, "exploring"));
    for (req, statement, reason) in [
        (capture, newest(state), "in: state"),
        (capture, newest(author), "in: created_by"),
        (capture, newest(&words), "in: content_id"),
        (capture, newest("version = 2"), "in: version"),
        (capture, newest("created_at_ms = 7"), "in: created_at"),
        (capture, newest("updated_at_ms = 7"), "in: updated_at"),
        (capture, item("created_at_ms = 7"), "in: created_at"),
        (
            capture,
            item("privacy_class = 'normal'"),
            "does not decrypt with its key and labels",
        ),
        (capture, shared.to_owned(), "also holds another object"),
        (capture, gone.to_owned(), "is not stored"),
        (capture, of(0, "updated_at_ms = 7"), "rows changed"),
        (mark, of(0, state), "in: state"),
        (mark, of(0, author), "in: created_by"),
        (mark, of(0, &words), "in: content_id"),
        (mark, of(0, "version = 9"), "in: version"),
        (mark, of(0, "created_at_ms = 7"), "in: created_at"),
        (mark, of(1, "updated_at_ms = 7"), "rows changed"),
    ] {
        plant::alter(move |tx: &Tx<'_>, _| {
            tx.execute_batch("DROP TRIGGER IF EXISTS content_item_erase_only")
                .expect("trigger dropped");
            let changed = tx.execute(&statement, []).expect(&statement);
            assert_eq!(changed, 1, "{statement}");
        });
        refused(&w.k, req, reason);
    }
    w.works();
}

#[test]
fn an_event_or_answer_that_misreports_is_refused() {
    let w = world(false);
    type Change = fn(&mut Planned);
    let on_capture: [(Change, &str); 9] = [
        (
            |p| {
                p.events[0].event_type =
                    rikuri_ledger::EventType::new("idea.marked").expect("a type")
            },
            "idea.captured",
        ),
        (
            |p| p.events[0].subject_ids.truncate(1),
            "does not name the idea",
        ),
        (
            |p| p.events[0].result_refs.truncate(1),
            "does not name the idea",
        ),
        (
            |p| {
                p.events[0].metadata.remove("privacy_class");
            },
            "metadata",
        ),
        (
            |p| {
                p.events[0].metadata.insert("text".into(), json!("t"));
            },
            "metadata",
        ),
        (
            |p| p.events[0].actor_id = ActorId::generate(&SystemIdSource::new()).expect("an ID"),
            "in: ",
        ),
        (
            |p| {
                let mut twice = p.events[0].clone();
                twice.event_id = EventId::generate(&SystemIdSource::new()).expect("an ID");
                p.events.push(twice);
            },
            "appended 2",
        ),
        (|p| p.result["state"] = json!("adopted"), "answer"),
        (|p| p.result["text"] = json!("t"), "answer"),
    ];
    for (change, reason) in on_capture {
        plant::alter(move |_, p| change(p));
        refused(&w.k, &w.capture, reason);
    }
    let on_mark: [(Change, &str); 3] = [
        (
            |p| {
                p.events[0]
                    .metadata
                    .insert("from".into(), json!("rejected"));
            },
            "metadata",
        ),
        (|p| p.events[0].result_refs.clear(), "result_refs"),
        (|p| p.result["from"] = json!("rejected"), "answer"),
    ];
    for (change, reason) in on_mark {
        plant::alter(move |_, p| change(p));
        refused(&w.k, &w.mark(0, "exploring"), reason);
    }
    w.works();
}

/// What the refusals of the plan stand for is checked again from the rows
/// before the command.
#[test]
fn a_write_that_should_have_been_refused_is_refused() {
    let w = world(false);
    // marked with the state it has, by a plan that saw another
    let same = w.mark(0, "captured");
    plant::swap_ideas(Write::Mark {
        idea: w.id(0),
        state: IdeaState::Adopted,
    });
    refused(&w.k, &same, "was captured already");
    // a forgotten idea, by a plan that marks another
    let unit = json!({"deletion_unit_id": w.ideas[1]["deletion_unit_id"]});
    ok(w.k.handle(&keyed(command::CONTENT_FORGET, unit, "forget")));
    plant::swap_ideas(Write::Mark {
        idea: w.id(0),
        state: IdeaState::Adopted,
    });
    refused(
        &w.k,
        &w.mark(1, "adopted"),
        "was not an idea that can be marked",
    );
    w.works();
}

/// The first text of a space also makes the space's key.
#[test]
fn the_first_idea_of_a_space_makes_its_key() {
    let w = world(true);
    ok(w.k.handle(&w.capture));
    let problems = w.k.check_consistency().problems;
    assert!(problems.is_empty(), "{problems:?}");
}
