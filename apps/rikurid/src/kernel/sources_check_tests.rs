//! A defect in a source command is refused before it commits (S01.02), as
//! `content_check_tests.rs` shows for content: each test plants one, and the
//! command must be refused for that reason and keep nothing.

use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{PrivacyClass, SystemClock, SystemIdSource, Timestamp};
use rikuri_sources::{MessageRole, SourceKind, SpanTarget};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::sources::{Capture, Write};
use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

const GHOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn keyed(cmd: &str, params: Value, key: &str) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("source-key-{key}"))
}

fn id<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).expect("an ID")
}

/// A home with a chat of two messages, and an honest request of each kind.
struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    source: Value,
    messages: [Value; 2],
    capture: Request,
    update: Request,
    add: Request,
    span: Request,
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
    ok(k.handle(&keyed(command::SPACE_CREATE, json!({"name": "P"}), "space")));
    let capture = |key| {
        keyed(
            command::SOURCE_CAPTURE,
            json!({"kind": "chatgpt_conversation", "text": "t", "title": "T",
                   "importer": "i/1", "captured_at": 5, "privacy_class": "private"}),
            key,
        )
    };
    let source = ok(k.handle(&capture("first")));
    let add = |text: &str, parent: Option<&Value>, key| {
        let mut p = json!({"conversation_id": source["conversation_id"], "role": "user",
                           "source_version_id": source["source_version_id"],
                           "sent_at": 6, "text": text});
        if let Some(m) = parent {
            p["parent"] = m["message_id"].clone();
        }
        keyed(command::MESSAGE_ADD, p, key)
    };
    let one = ok(k.handle(&add("one", None, "one")));
    let two = ok(k.handle(&add("two", Some(&one), "two")));
    World {
        capture: capture("a"),
        update: keyed(
            command::SOURCE_UPDATE,
            json!({"source_id": source["source_id"], "text": "t", "title": "T"}),
            "b",
        ),
        add: add("t", Some(&two), "c"),
        span: keyed(
            command::SPAN_CREATE,
            json!({"of": one["message_id"], "start": 0, "end": 2}),
            "d",
        ),
        _dir: dir,
        k,
        source,
        messages: [one, two],
    }
}

impl World {
    /// Every honest request still works, and the ledger agrees.
    fn works(&self) {
        for req in [&self.capture, &self.update, &self.add, &self.span] {
            ok(self.k.handle(req));
        }
        assert!(self.k.check_consistency().problems.is_empty());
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
                "conversation",
                "message",
                "source_span",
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
    let version = |text: &str, title: Option<&str>| Capture {
        text: text.into(),
        title: title.map(str::to_owned),
        importer: Some("i/1".into()),
        captured_at: Some(Timestamp(5)),
    };
    let capture = |kind, privacy, version| Write::Capture {
        kind,
        privacy,
        version,
    };
    let (chat, private) = (SourceKind::ChatgptConversation, PrivacyClass::Private);
    let honest = || version("t", Some("T"));
    let add = |found_in: &Value, parent: Option<usize>, role, text: &str| Write::AddMessage {
        conversation: id(&w.source["conversation_id"]),
        found_in: id(found_in),
        parent: parent.map(|p| id(&w.messages[p]["message_id"])),
        role,
        sent_at: Some(Timestamp(6)),
        text: text.into(),
    };
    let first = &w.source["source_version_id"];
    let other = ok(w.k.handle(&keyed(
        command::SOURCE_CAPTURE,
        json!({"kind": "markdown_note", "text": "n"}),
        "note",
    )));
    let span = |m: usize, start, end| Write::CreateSpan {
        of: SpanTarget::Message(id(&w.messages[m]["message_id"])),
        start,
        end,
    };
    let update = |source: &Value, version| Write::Update {
        source: id(source),
        version,
    };
    let mut no_tag = honest();
    no_tag.importer = None;
    let mut later = honest();
    later.captured_at = Some(Timestamp(7));
    let user = MessageRole::User;
    for (req, instead, reason) in [
        (
            &w.capture,
            capture(chat, private, version("u", Some("T"))),
            "does not read back as the text given",
        ),
        (
            &w.capture,
            capture(chat, private, version("t", Some("U"))),
            "does not read back as the text given",
        ),
        (
            &w.capture,
            capture(chat, private, version("t", None)),
            "does not name",
        ),
        (&w.capture, capture(chat, private, no_tag), "in: importer"),
        (&w.capture, capture(chat, private, later), "in: captured_at"),
        (
            &w.capture,
            capture(chat, PrivacyClass::Normal, honest()),
            "in: privacy_class",
        ),
        (
            &w.capture,
            capture(SourceKind::MarkdownNote, private, honest()),
            "in: kind",
        ),
        (
            &w.capture,
            update(&w.source["source_id"], honest()),
            "does not name",
        ),
        (
            &w.update,
            update(&w.source["source_id"], version("u", Some("T"))),
            "does not read back as the text given",
        ),
        (
            &w.update,
            update(&other["source_id"], version("t", Some("T"))),
            "in: ",
        ),
        (
            &w.add,
            add(first, Some(1), user, "u"),
            "does not read back as the text given",
        ),
        (
            &w.add,
            add(first, Some(1), MessageRole::System, "t"),
            "in: role",
        ),
        (&w.add, add(first, Some(0), user, "t"), "in: parent"),
        (&w.add, add(first, None, user, "t"), "in: parent"),
        (&w.span, span(0, 0, 3), "in: end"),
        (&w.span, span(0, 1, 2), "in: start"),
        (&w.span, span(1, 0, 2), "in: target"),
    ] {
        plant::swap_sources(instead);
        refused(&w.k, req, reason);
    }
    w.works();
}

/// A row changed, added or taken away beside the honest write.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let w = world();
    let sql = |tx: &Tx<'_>, statement: &str| {
        tx.execute_batch(
            "DROP TRIGGER source_no_update; DROP TRIGGER source_version_no_update;
             DROP TRIGGER conversation_no_update; DROP TRIGGER message_no_update;
             DROP TRIGGER source_span_no_update; DROP TRIGGER content_item_erase_only;",
        )
        .expect("triggers dropped");
        assert!(
            tx.execute(statement, []).expect(statement) > 0,
            "changed nothing: {statement}"
        );
    };
    let newest = |table: &str, set: &str| {
        let key = match table {
            "content_item" => "content",
            t => t,
        };
        format!("UPDATE {table} SET {set} WHERE {key}_id = (SELECT max({key}_id) FROM {table})")
    };
    let oldest = |table: &str, set: &str| newest(table, set).replace("max(", "min(");
    let extra_text = format!(
        "INSERT INTO content_item SELECT 'content_{GHOST}', deletion_unit_id, space_id, created_by,
            privacy_class, created_at_ms, format, nonce, ciphertext_hash
           FROM content_item ORDER BY content_id DESC LIMIT 1"
    );
    let task_unit = "INSERT INTO objects (id, kind, version, schema_version, privacy_class,
             deletion_unit_id, created_at_ms, updated_at_ms, body)
         SELECT 'task_01ARZ3NDEKTSV4RRFFQ69G5FAV', 'task', 1, 1, 'normal', deletion_unit_id, 1, 1, '{}'
           FROM source ORDER BY source_id DESC LIMIT 1";
    let unlisted = format!(
        "INSERT INTO source_span SELECT 'span_{GHOST}', source_id, space_id, message_id,
            source_version_id, 1, 0, 1, created_by, created_at_ms FROM message LIMIT 1"
    )
    .replace(
        "message_id,\n            source_version_id, 1",
        "message_id, NULL, 1",
    );
    for (req, statement, reason) in [
        (
            &w.capture,
            newest("source", "created_at_ms = 7"),
            "in: created_at",
        ),
        (
            &w.capture,
            newest("source_version", "created_at_ms = 7"),
            "in: created_at",
        ),
        (
            &w.capture,
            newest("conversation", "created_at_ms = 7"),
            "in: created_at",
        ),
        (
            &w.capture,
            newest("content_item", "created_at_ms = 7"),
            "in: created_at",
        ),
        (&w.capture, extra_text.clone(), "holds 3 item(s), not 2"),
        (&w.capture, task_unit.to_owned(), "also holds an object"),
        (
            &w.capture,
            oldest("source", "created_at_ms = 7"),
            "rows changed",
        ),
        (
            &w.update,
            newest("source_version", "created_at_ms = 7"),
            "in: created_at",
        ),
        (
            &w.update,
            newest("content_item", "created_at_ms = 7"),
            "in: created_at",
        ),
        (&w.update, extra_text.clone(), "rows changed"),
        (
            &w.update,
            oldest("source_version", "captured_at_ms = 7"),
            "rows changed",
        ),
        (
            &w.add,
            newest("message", "created_at_ms = 7"),
            "in: created_at",
        ),
        (
            &w.add,
            newest("content_item", "created_at_ms = 7"),
            "in: created_at",
        ),
        (&w.add, extra_text.clone(), "rows changed"),
        (&w.add, oldest("message", "role = 'system'"), "rows changed"),
        (&w.add, unlisted.clone(), "rows changed"),
        (
            &w.span,
            newest("source_span", "created_at_ms = 7"),
            "in: created_at",
        ),
        (&w.span, unlisted.clone(), "rows changed"),
        (
            &w.span,
            oldest("message", "role = 'system'"),
            "rows changed",
        ),
    ] {
        plant::alter(move |tx, _| sql(tx, &statement));
        refused(&w.k, req, reason);
    }
    w.works();
}

#[test]
fn an_event_or_answer_that_misreports_is_refused() {
    type Defect = fn(&mut Planned);
    fn note(p: &mut Planned, field: &str, v: Value) {
        p.events[0].metadata.insert(field.into(), v);
    }
    let w = world();
    let cases: [(&Request, Defect, &str); 21] = [
        (
            &w.capture,
            |p| p.events[0].subject_ids.truncate(2),
            "does not name",
        ),
        (
            &w.capture,
            |p| p.events[0].subject_ids.truncate(3),
            "does not name",
        ),
        (
            &w.capture,
            |p| p.events[0].result_refs.truncate(1),
            "does not name",
        ),
        (
            &w.capture,
            |p| p.events[0].result_refs.clear(),
            "does not name",
        ),
        (&w.capture, |p| note(p, "title", json!("T")), "in: metadata"),
        (
            &w.capture,
            |p| note(p, "kind", json!("markdown_note")),
            "in: metadata",
        ),
        (&w.capture, |p| p.result["title"] = json!("T"), "in: title"),
        (
            &w.capture,
            |p| p.result["conversation_id"] = json!(null),
            "in: conversation_id",
        ),
        (&w.capture, |p| p.events.clear(), "produced no event"),
        (
            &w.update,
            |p| p.events[0].subject_ids.truncate(1),
            "does not name",
        ),
        (&w.update, |p| note(p, "ordinal", json!(3)), "in: metadata"),
        (&w.update, |p| p.result["ordinal"] = json!(3), "in: ordinal"),
        (&w.add, |p| p.events[0].subject_ids.clear(), "does not name"),
        (&w.add, |p| p.events[0].result_refs.clear(), "does not name"),
        (&w.add, |p| p.events[0].input_refs.clear(), "in: input_refs"),
        (&w.add, |p| note(p, "sent_at", json!(7)), "in: metadata"),
        (&w.add, |p| p.result["text"] = json!("t"), "in: text"),
        (
            &w.span,
            |p| p.events[0].subject_ids.clear(),
            "does not name",
        ),
        (
            &w.span,
            |p| p.events[0].subject_ids.truncate(1),
            "in: subject_ids",
        ),
        (&w.span, |p| note(p, "end", json!(3)), "in: metadata"),
        (
            &w.span,
            |p| p.result["source_id"] = json!(null),
            "in: source_id",
        ),
    ];
    for (req, change, reason) in cases {
        plant::alter(move |_, p| change(p));
        refused(&w.k, req, reason);
    }
    // one event, no more
    plant::alter(|_, p| {
        let mut again = p.events[0].clone();
        again.event_id = id(&json!(format!("evt_{GHOST}")));
        p.events.push(again);
    });
    refused(&w.k, &w.span, "appended 2");
    w.works();
}
