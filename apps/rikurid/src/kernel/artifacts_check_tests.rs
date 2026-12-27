//! A defect in saving an artifact is refused before it commits (S01.02), as
//! `ideas_check_tests.rs` shows for an idea: each test plants one, and the
//! command must be refused for that reason and keep nothing.

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{ActorId, ContentId, EventId, PrivacyClass, SystemClock, SystemIdSource};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::artifacts::Save;
use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn keyed(cmd: &str, params: Value, key: &str) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("file-key-{key}"))
}

struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
}

/// A home with one artifact, unless `empty`.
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
    let w = World { _dir: dir, k };
    if !empty {
        ok(w.save("first"));
    }
    w
}

impl World {
    /// The honest request: `n.txt`, holding `b`.
    fn save(&self, key: &str) -> Response {
        let file = PayloadFile {
            path: "n.txt".into(),
            bytes: b"b",
        };
        let sent = payload::join(&[file]).expect("a payload");
        let params = json!({"privacy_class": "private"});
        let mut req = keyed(command::ARTIFACT_SAVE, params, key);
        req.payload_bytes = Some(sent.len().try_into().expect("a size"));
        self.k.handle_with(&req, &sent)
    }

    /// The honest request with the planted defect; it must be refused for
    /// `reason`.
    fn refused(&self, reason: &str) {
        let before = snapshot(&self.k);
        let r = self.save("planted");
        plant::clear();
        let e = r.error.unwrap_or_else(|| panic!("{reason}: not refused"));
        assert_ne!(e.code, ErrorCode::IdempotencyConflict);
        assert!(e.message.contains(reason), "expected {reason:?} in {e:?}");
        assert!(
            snapshot(&self.k) == before,
            "{reason}: something was promoted"
        );
        assert!(self.k.quarantined().is_none(), "{reason}: quarantined");
    }

    /// The honest request still works, and the ledger agrees.
    fn works(&self) {
        ok(self.save("planted"));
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

#[test]
fn a_plan_that_keeps_something_else_is_refused() {
    let w = world(false);
    let file = |name: &'static str, bytes: &'static [u8], privacy| Save {
        name: name.into(),
        bytes: bytes.into(),
        privacy,
    };
    for (instead, reason) in [
        (
            file("other", b"b", PrivacyClass::Private),
            "does not read back as the name given",
        ),
        (
            file("n.txt", b"other", PrivacyClass::Private),
            "does not read back as the file given",
        ),
        (
            file("n.txt", b"b", PrivacyClass::Normal),
            "in: privacy_class",
        ),
    ] {
        plant::swap_artifact(instead);
        w.refused(reason);
    }
    w.works();
}

/// A row changed, added or taken away beside the honest write.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let w = world(false);
    let row = |which: &str, set: &str| {
        format!(
            "UPDATE objects SET {set}
              WHERE id = (SELECT {which}(id) FROM objects WHERE kind = 'artifact')"
        )
    };
    let item = |set: &str| {
        format!("UPDATE content_item SET {set} WHERE rowid = (SELECT max(rowid) FROM content_item)")
    };
    let shared = "INSERT INTO objects
            (id, kind, schema_version, version, created_at_ms, updated_at_ms, privacy_class,
             deletion_unit_id, body)
          SELECT 'artifact_01ARZ3NDEKTSV4RRFFQ69G5FAV', kind, schema_version, version,
             created_at_ms, updated_at_ms, privacy_class, deletion_unit_id, body
            FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'artifact')";
    let gone =
        "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'artifact')";
    let same = "body = json_set(body, '$.name_content_id', json_extract(body, '$.content_id'))";
    let swapped = "body = json_set(body, '$.content_id', json_extract(body, '$.name_content_id'))";
    let author = "body = json_set(body, '$.created_by', 'actor_01ARZ3NDEKTSV4RRFFQ69G5FAV')";
    for (statement, reason) in [
        (row("max", same), "in: name_content_id"),
        (row("max", swapped), "in: content_id"),
        (row("max", author), "in: created_by"),
        (row("max", "version = 2"), "in: version"),
        (row("max", "created_at_ms = 7"), "in: created_at"),
        (row("max", "updated_at_ms = 7"), "in: updated_at"),
        (item("created_at_ms = 7"), "in: created_at"),
        (
            item("privacy_class = 'normal'"),
            "does not decrypt with its key and labels",
        ),
        (shared.to_owned(), "also holds another object"),
        (gone.to_owned(), "is not stored"),
        (row("min", "updated_at_ms = 7"), "rows changed"),
    ] {
        plant::alter(move |tx: &Tx<'_>, _| {
            tx.execute_batch("DROP TRIGGER IF EXISTS content_item_erase_only")
                .expect("trigger dropped");
            let changed = tx.execute(&statement, []).expect(&statement);
            assert_eq!(changed, 1, "{statement}");
        });
        w.refused(reason);
    }
    w.works();
}

#[test]
fn an_event_or_answer_that_misreports_is_refused() {
    let w = world(false);
    type Change = fn(&mut Planned);
    let changes: [(Change, &str); 11] = [
        (
            |p| {
                p.events[0].event_type =
                    rikuri_ledger::EventType::new("artifact.made").expect("a type")
            },
            "artifact.saved",
        ),
        (
            |p| p.events[0].subject_ids.truncate(1),
            "does not name the artifact",
        ),
        (
            |p| p.events[0].result_refs.truncate(2),
            "does not name the artifact",
        ),
        // the name and the file the wrong way round
        (|p| p.events[0].result_refs.swap(1, 2), "in: "),
        (
            |p| {
                p.events[0].result_refs.push(
                    ContentId::generate(&SystemIdSource::new())
                        .expect("an ID")
                        .into(),
                );
            },
            "result_refs",
        ),
        (
            |p| {
                p.events[0].metadata.remove("privacy_class");
            },
            "metadata",
        ),
        (
            |p| {
                p.events[0].metadata.insert("bytes".into(), json!(1));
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
        (|p| p.result["name"] = json!("n.txt"), "answer"),
        (
            |p| p.result["name_content_id"] = p.result["content_id"].clone(),
            "answer",
        ),
    ];
    for (change, reason) in changes {
        plant::alter(move |_, p| change(p));
        w.refused(reason);
    }
    w.works();
}

/// The first content of a space also makes the space's key.
#[test]
fn the_first_artifact_of_a_space_makes_its_key() {
    let w = world(true);
    w.works();
}
