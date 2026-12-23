//! A defect in a content command is refused before it commits (S01.01), as
//! `knowledge_check_tests.rs` shows for knowledge: each test plants one, and
//! the command must be refused for that reason and keep nothing.

use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{DeletionUnitId, PrivacyClass, SystemClock, SystemIdSource};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::content::Write;
use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
}

/// A home with a space and, unless `empty`, two stored texts.
fn world(empty: bool) -> (World, Vec<Value>) {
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
    let stored = ["one", "two"][..if empty { 0 } else { 2 }]
        .iter()
        .map(|t| ok(k.handle(&keyed(command::CONTENT_PUT, json!({"text": t}), t))))
        .collect();
    (World { _dir: dir, k }, stored)
}

fn keyed(cmd: &str, params: Value, key: &str) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("content-key-{key}"))
}

fn put(key: &str) -> Request {
    keyed(
        command::CONTENT_PUT,
        json!({"text": "t", "privacy_class": "private"}),
        key,
    )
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

fn sql(tx: &Tx<'_>, statement: &str) {
    tx.execute_batch(
        "DROP TRIGGER IF EXISTS content_item_erase_only;
         DROP TRIGGER IF EXISTS content_unit_forward_only;
         DROP TRIGGER IF EXISTS content_unit_key_erase_only;
         DROP TRIGGER IF EXISTS content_item_insert;",
    )
    .expect("triggers dropped");
    assert!(
        tx.execute(statement, []).expect(statement) > 0,
        "changed nothing: {statement}"
    );
}

#[test]
fn a_plan_that_does_something_else_is_refused() {
    let (w, stored) = world(false);
    let unit = |i: usize| -> DeletionUnitId {
        serde_json::from_value(stored[i]["deletion_unit_id"].clone()).expect("a unit")
    };
    let text = |text: &str, privacy| Write::Put {
        text: text.into(),
        privacy,
    };
    let forget = keyed(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": unit(0)}),
        "forget",
    );
    for (req, instead, reason) in [
        (
            put("a"),
            text("other", PrivacyClass::Private),
            "does not read back as the text given",
        ),
        (
            put("a"),
            text("t", PrivacyClass::Normal),
            "in: privacy_class",
        ),
        (
            put("a"),
            Write::Forget { unit: unit(0) },
            "does not name the content and the unit",
        ),
        (
            forget.clone(),
            Write::Forget { unit: unit(1) },
            "in: forgotten_at, has_key",
        ),
        (
            forget.clone(),
            text("t", PrivacyClass::Private),
            "in: forgotten_at, has_key",
        ),
    ] {
        plant::swap_content(instead);
        refused(&w.k, &req, reason);
    }
    ok(w.k.handle(&put("a")));
    ok(w.k.handle(&forget));
    assert!(w.k.check_consistency().problems.is_empty());
}

#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let (w, stored) = world(false);
    let forget = keyed(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": stored[0]["deletion_unit_id"]}),
        "forget",
    );
    let newest = |table: &str, set: &str| {
        format!("UPDATE {table} SET {set} WHERE rowid = (SELECT max(rowid) FROM {table})")
    };
    let first = |table: &str, set: &str| {
        format!("UPDATE {table} SET {set} WHERE rowid = (SELECT min(rowid) FROM {table})")
    };
    let task_unit = "INSERT INTO objects (id, kind, version, schema_version, privacy_class,
             deletion_unit_id, created_at_ms, updated_at_ms, body)
         SELECT 'task_01ARZ3NDEKTSV4RRFFQ69G5FAV', 'task', 1, 1, 'normal', deletion_unit_id, 1, 1, '{}'
           FROM content_unit WHERE rowid = (SELECT max(rowid) FROM content_unit)";
    for (req, statement, reason) in [
        (put("a"), newest("content_unit", "created_at_ms = 7"), "in: created_at"),
        (put("a"), newest("content_item", "created_at_ms = 7"), "in: created_at"),
        (put("a"), task_unit.to_owned(), "also holds an object"),
        // a second item nobody asked for, in the new unit
        (
            put("a"),
            "INSERT INTO content_item SELECT 'content_01ARZ3NDEKTSV4RRFFQ69G5FAV', deletion_unit_id,
                space_id, created_by, privacy_class, created_at_ms, format, nonce, ciphertext_hash
               FROM content_item WHERE rowid = (SELECT max(rowid) FROM content_item)"
                .into(),
            "holds 2 item(s), not 1",
        ),
        // another text's row changed too
        (put("a"), first("content_item", "created_at_ms = 7"), "rows changed"),
        (forget.clone(), first("content_unit", "created_at_ms = 7"), "in: created_at"),
        (forget.clone(), first("content_unit", "purged_at_ms = 7"), "in: purged_at"),
        (forget.clone(), first("content_unit_key", "sealed = randomblob(72)"), "in: has_key"),
        (
            forget.clone(),
            first(
                "content_item",
                "format = 1, nonce = zeroblob(24), ciphertext_hash = hex(zeroblob(32))",
            ),
            "in: erased",
        ),
        (forget.clone(), newest("content_item", "created_at_ms = 7"), "rows changed"),
    ] {
        let s = statement.clone();
        plant::alter(move |tx, _| sql(tx, &s));
        refused(&w.k, &req, reason);
    }
    ok(w.k.handle(&put("a")));
    ok(w.k.handle(&forget));
    assert!(w.k.check_consistency().problems.is_empty());
}

#[test]
fn an_event_or_answer_that_misreports_is_refused() {
    type Defect = (bool, fn(&mut Planned), &'static str);
    let (w, stored) = world(false);
    let forget = keyed(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": stored[0]["deletion_unit_id"]}),
        "forget",
    );
    let defects: [Defect; 9] = [
        (
            true,
            |p| p.events[0].subject_ids.reverse(),
            "does not name the content and the unit",
        ),
        (true, |p| p.events[0].result_refs.clear(), "in: result_refs"),
        (
            true,
            |p| {
                p.events[0]
                    .metadata
                    .insert("hash".into(), json!("of the text"));
            },
            "in: metadata",
        ),
        (true, |p| p.result["text"] = json!("t"), "in: text"),
        (true, |p| p.events.clear(), "appended 0"),
        (false, |p| p.events[0].metadata.clear(), "in: metadata"),
        (
            false,
            |p| p.events[0].subject_ids.clear(),
            "in: subject_ids",
        ),
        (false, |p| p.result["items"] = json!(2), "in: items"),
        (false, |p| p.result["erased"] = json!(true), "in: erased"),
    ];
    for (storing, change, reason) in defects {
        let req = if storing { put("a") } else { forget.clone() };
        plant::alter(move |_, p| change(p));
        let reason = if reason == "appended 0" {
            "produced no event"
        } else {
            reason
        };
        refused(&w.k, &req, reason);
    }
}

/// The first text of a space makes the space's key: one row more.
#[test]
fn the_space_key_is_counted_only_for_the_first_text() {
    let (w, _) = world(true);
    plant::alter(|tx, _| {
        sql(tx, "UPDATE content_item SET created_at_ms = created_at_ms");
    });
    refused(
        &w.k,
        &put("a"),
        "changes 6 rows with its event and record, but 7 rows changed",
    );
    ok(w.k.handle(&put("a")));
    ok(w.k.handle(&put("b")));
}
