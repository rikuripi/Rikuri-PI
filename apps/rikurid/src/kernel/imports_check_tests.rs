//! A defect in `import.run` is refused before it commits (S01.03), as
//! `sources_check_tests.rs` shows for one source: each test plants one, and
//! the import must be refused for that reason and keep nothing.

use std::collections::BTreeSet;

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{ActorId, PrivacyClass, SystemClock, SystemIdSource, Timestamp};
use rikuri_import::ChatGpt;
use rikuri_storage::{StorageError, Tx};
use rikuri_testkit::chatgpt;
use rikuri_testkit::importers::ToyChat;
use serde_json::{Value, json};

use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

const GHOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

const SAME: &str = "chat same\tSame\nmsg - user 1\tone\n";
const GROWS: &str = "chat grows\tGrows\nmsg - user 1\tone\nmsg 0 user 2\ttwo\n";
const GROWN: &str =
    "chat grows\tGrows\nmsg - user 1\tone\nmsg 0 user 2\ttwo\nmsg 1 user 3\tthree\n";
const BACK: &str = "chat back\tBack\nmsg - user 1\tone\n";
const GONE: &str = "chat gone\tGone\nmsg - user 1\tone\n";
const NEW: &str = "chat new\tNew\nmsg - user 1\tone\nmsg 0 assistant 2\ttwo\n";

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn export(chats: &[&str]) -> Vec<u8> {
    packed(&format!("toychat 1\n{}end\n", chats.concat()))
}

fn packed(text: &str) -> Vec<u8> {
    let file = PayloadFile {
        path: "e".into(),
        bytes: text.as_bytes(),
    };
    payload::join(&[file]).expect("a payload")
}

/// A home where an import has one chat to leave alone, one that grew, one to
/// bring back, one to skip and one that is new.
struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    req: Request,
    export: Vec<u8>,
    /// The chat it leaves alone.
    same: Value,
}

fn import(params: Value, export: &[u8], key: &str) -> Request {
    let mut req = Request::new(command::IMPORT_RUN, params)
        .with_idempotency_key(&format!("import-key-{key}"));
    req.payload_bytes = u64::try_from(export.len()).ok();
    req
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
    .expect("kernel opens")
    .with_importers(vec![Box::new(ToyChat), Box::new(ChatGpt)]);
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    let write = |cmd: &str, params: Value, key: &str| {
        let key = format!("import-key-{key}");
        ok(k.handle(&Request::new(cmd, params).with_idempotency_key(&key)))
    };
    write(command::SPACE_CREATE, json!({"name": "P"}), "space");
    let first = export(&[BACK, GONE, SAME, GROWS]);
    let params = json!({"importer": "toychat", "privacy_class": "private"});
    ok(k.handle_with(&import(params, &first, "first"), &first));
    let tail = ok(k.handle(&Request::new(command::LEDGER_TAIL, json!({"limit": 100}))));
    let captured: Vec<Value> = tail["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["event_type"] == "source.captured")
        .map(|e| e["subject_ids"].clone())
        .collect();
    for (n, source) in captured.iter().take(2).enumerate() {
        write(
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": source[1]}),
            &format!("forget-{n}"),
        );
    }
    let export = export(&[SAME, GROWN, BACK, GONE, NEW]);
    let params = json!({"importer": "toychat", "captured_at": 5, "privacy_class": "private",
                        "bring_back": [captured[0][0]]});
    World {
        _dir: dir,
        req: import(params, &export, "second"),
        export,
        same: captured[2][0].clone(),
        k,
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
                "source",
                "source_version",
                "source_identity",
                "conversation",
                "message",
            ] {
                let mut st = tx.prepare(&format!("SELECT * FROM {table} ORDER BY 1"))?;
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

impl World {
    /// Imports with the planted defect; it must be refused for `reason`.
    fn refused(&self, reason: &str) {
        let before = snapshot(&self.k);
        let r = self.k.handle_with(&self.req, &self.export);
        plant::clear();
        let e = r.error.unwrap_or_else(|| panic!("{reason}: not refused"));
        let codes = [ErrorCode::Internal, ErrorCode::StorageFailure];
        assert!(codes.contains(&e.code), "{e:?}");
        assert!(e.message.contains(reason), "expected {reason:?} in {e:?}");
        assert!(
            snapshot(&self.k) == before,
            "{reason}: something was promoted"
        );
        assert!(self.k.quarantined().is_none(), "{reason}: quarantined");
    }

    /// The honest import still works, and the ledger agrees.
    fn works(&self) {
        let r = ok(self.k.handle_with(&self.req, &self.export));
        let counts = ["created", "updated", "unchanged", "skipped", "messages"].map(|f| &r[f]);
        assert_eq!(counts.map(Value::as_u64), [2, 1, 1, 1, 4].map(Some));
        assert_eq!(self.k.check_consistency().problems, Vec::<String>::new());
    }
}

#[test]
fn an_import_that_does_something_else_is_refused() {
    let w = world();
    type Change = fn(&mut rikuri_sources::ImportRequest);
    let cases: [(Change, &str); 4] = [
        (|r| r.captured_at = Timestamp(6), "in: captured_at"),
        (
            |r| r.privacy_class = PrivacyClass::Normal,
            "in: privacy_class",
        ),
        (|r| r.bring_back = BTreeSet::new(), "does not read back"),
        (
            |r| {
                r.created_by = format!("actor_{GHOST}")
                    .parse::<ActorId>()
                    .expect("an actor");
            },
            "in: created_by",
        ),
    ];
    for (change, reason) in cases {
        plant::change_import(change);
        w.refused(reason);
    }
    w.works();
}

/// Asked to bring back a chat that was never forgotten, the import does not
/// pass over it in silence.
#[test]
fn a_request_that_was_not_carried_out_is_refused() {
    let mut w = world();
    let honest = w.req.clone();
    let asked = honest.params["bring_back"][0].clone();
    w.req.params["bring_back"] = json!([asked, w.same]);
    let asked = [serde_json::from_value(asked).expect("a source ID")];
    plant::change_import(move |r| r.bring_back = BTreeSet::from(asked));
    w.refused("was not there to bring back");
    w.req = honest;
    w.works();
}

/// A row changed, added or taken away beside the honest import.
#[test]
fn a_row_the_export_does_not_explain_is_refused() {
    let w = world();
    let last = |table: &str, key: &str| format!("WHERE {key} = (SELECT max({key}) FROM {table})");
    let newest = last("source", "source_id");
    for (statement, reason) in [
        // the last source: its external ID, its mark, its rows
        (
            format!("UPDATE source_identity SET mark = zeroblob(32) {newest}"),
            "is not found by its external ID",
        ),
        (
            format!("DELETE FROM source_identity {newest}"),
            "does not have its external ID",
        ),
        (
            format!(
                "UPDATE source_identity SET external_content_id =
                   (SELECT content_id FROM source_version v
                     WHERE v.source_id = source_identity.source_id) {newest}"
            ),
            "do not agree",
        ),
        (
            format!("UPDATE source SET created_at_ms = 7 {newest}"),
            "in: created_at",
        ),
        (
            format!("UPDATE source SET privacy_class = 'normal' {newest}"),
            "does not carry the labels",
        ),
        (
            format!(
                "UPDATE message SET role = 'system' {}",
                last("message", "message_id")
            ),
            "was not stored",
        ),
        (
            format!(
                "UPDATE message SET sent_at_ms = 9 {}",
                last("message", "message_id")
            ),
            "was not stored",
        ),
        (
            format!(
                "UPDATE message SET parent_message_id = NULL {}",
                last("message", "message_id")
            ),
            "was not stored",
        ),
        (
            format!("DELETE FROM message {}", last("message", "message_id")),
            "was not stored",
        ),
        // a row of a source this import leaves alone
        (
            "UPDATE source_version SET captured_at_ms = 8
               WHERE source_version_id = (SELECT min(source_version_id) FROM source_version)"
                .into(),
            "rows changed",
        ),
        (
            format!(
                "INSERT INTO content_item SELECT 'content_{GHOST}', deletion_unit_id, space_id,
                    created_by, privacy_class, created_at_ms, format, nonce, ciphertext_hash
                   FROM content_item {}",
                last("content_item", "content_id")
            ),
            "item(s), not",
        ),
    ] {
        plant::alter(move |tx: &Tx<'_>, _| {
            tx.execute_batch(
                "PRAGMA defer_foreign_keys = ON;
                 DROP TRIGGER source_no_update; DROP TRIGGER source_version_no_update;
                 DROP TRIGGER message_no_update; DROP TRIGGER message_no_delete;
                 DROP TRIGGER source_identity_no_update; DROP TRIGGER source_identity_no_delete;",
            )
            .expect("triggers dropped");
            assert!(tx.execute(&statement, []).expect("runs") > 0, "{statement}");
        });
        w.refused(reason);
    }
    w.works();
}

/// A chat from an older export is left alone and counted (S01.04).
#[test]
fn an_older_chat_that_is_misreported_is_refused() {
    let mut w = world();
    let params = json!({"importer": "chatgpt", "privacy_class": "private"});
    let later = packed(chatgpt::LATER);
    ok(w.k.handle_with(&import(params.clone(), &later, "later"), &later));
    w.export = packed(chatgpt::REPRESENTATIVE);
    w.req = import(params, &w.export, "older");
    type Defect = fn(&mut Planned);
    let cases: [(Defect, &str); 3] = [
        (|p| p.result["older"] = json!(0), "in: older"),
        (
            |p| drop(p.events[0].metadata.insert("older".into(), json!(0))),
            "in: metadata",
        ),
        (
            |p| drop(p.events[0].metadata.insert("updated".into(), json!(1))),
            "in: metadata",
        ),
    ];
    for (change, reason) in cases {
        plant::alter(move |_, p| change(p));
        w.refused(reason);
    }
    let r = ok(w.k.handle_with(&w.req, &w.export));
    let counts = ["created", "updated", "unchanged", "older"].map(|f| r[f].as_u64());
    assert_eq!(counts, [0, 0, 1, 1].map(Some));
    assert_eq!(w.k.check_consistency().problems, Vec::<String>::new());
}

/// The events come in order: the import, the grown chat (a version and a
/// message), the one brought back (source, ID, message) and the new one
/// (source, ID, two messages).
#[test]
fn an_event_or_answer_that_misreports_is_refused() {
    type Defect = fn(&mut Planned);
    fn note(p: &mut Planned, e: usize, field: &str, v: Value) {
        p.events[e].metadata.insert(field.into(), v);
    }
    let w = world();
    let cases: [(Defect, &str); 26] = [
        (|p| p.events.clear(), "produced no event"),
        (|p| p.events.truncate(1), "importing item 1 could"),
        (|p| p.events.truncate(9), "importing item 4 could"),
        (|p| drop(p.events.remove(5)), "do not name"),
        (|p| drop(p.events.remove(4)), "does not read back"),
        (|p| p.events.swap(8, 9), "does not read back"),
        (
            |p| {
                let mut again = p.events[9].clone();
                again.event_id =
                    serde_json::from_value(json!(format!("evt_{GHOST}"))).expect("an event ID");
                p.events.push(again);
            },
            "is for nothing the export has",
        ),
        (|p| p.events[1].caused_by = None, "in: caused_by"),
        (|p| p.events[4].caused_by = None, "in: caused_by"),
        (
            |p| p.events[9].caused_by = Some(p.events[1].event_id),
            "in: caused_by",
        ),
        (|p| p.events[4].result_refs.clear(), "do not name"),
        (|p| p.events[4].subject_ids.clear(), "in: subject_ids"),
        (|p| note(p, 4, "external_id", json!("back")), "in: metadata"),
        (|p| note(p, 4, "mark", json!("00")), "in: metadata"),
        (|p| p.events[0].subject_ids.clear(), "in: subject_ids"),
        (|p| p.events[0].input_refs.clear(), "in: input_refs"),
        (|p| note(p, 0, "created", json!(3)), "in: metadata"),
        (|p| note(p, 0, "messages", json!(3)), "in: metadata"),
        (|p| note(p, 0, "file", json!("e")), "in: metadata"),
        (|p| p.result["updated"] = json!(0), "in: updated"),
        (|p| p.result["unchanged"] = json!(0), "in: unchanged"),
        (|p| p.result["older"] = json!(1), "in: older"),
        (|p| note(p, 0, "older", json!(1)), "in: metadata"),
        (|p| p.result["skipped"] = json!(0), "in: skipped"),
        (|p| p.result["importer"] = json!("t/2"), "in: importer"),
        (|p| p.result["title"] = json!("Back"), "in: title"),
    ];
    for (change, reason) in cases {
        plant::alter(move |_, p| change(p));
        w.refused(reason);
    }
    w.works();
}
