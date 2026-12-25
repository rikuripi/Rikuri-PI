//! A defect in keeping an edit of a generated page is refused before it
//! commits (S01.08), as `projects_check_tests.rs` shows for the registry:
//! each test plants one. The build must then leave the page as the owner
//! left it, say why, and keep nothing.

use std::path::PathBuf;

use rikuri_api::{Request, Response, command};
use rikuri_domain::{PrivacyClass, SystemClock, SystemIdSource};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::{Idempotency, Kernel, KernelConfig, Planned, plant};
use crate::crash::NoCrash;

const MINE: &str = "My own words about tea.\n";

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

fn build(k: &Kernel) -> Value {
    ok(k.handle(&Request::new(command::PROJECTION_BUILD, json!({}))))
}

/// A home with one page about a concept that the owner rewrote.
struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    page: PathBuf,
}

fn world() -> World {
    let dir = tempfile::tempdir().expect("tempdir");
    let home = dir.path().join("home");
    let k = Kernel::open(
        &home,
        KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash: Box::new(NoCrash),
            idempotency: Idempotency::Enforced,
        },
    )
    .expect("kernel opens");
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    for (cmd, params, key) in [
        (command::SPACE_CREATE, json!({"name": "P"}), "keep-space"),
        (
            command::CONCEPT_CREATE,
            json!({"label": "Tea", "language": "en", "privacy_class": "normal"}),
            "keep-concept",
        ),
    ] {
        ok(k.handle(&Request::new(cmd, params).with_idempotency_key(key)));
    }
    build(&k);
    let concepts = home.join("knowledge/projection/concepts");
    let page = std::fs::read_dir(concepts)
        .expect("the folder")
        .next()
        .expect("a page")
        .expect("an entry")
        .path();
    std::fs::write(&page, MINE).expect("edited");
    World { _dir: dir, k, page }
}

fn snapshot(k: &Kernel) -> Vec<String> {
    k.store()
        .read(|tx| -> Result<Vec<String>, StorageError> {
            let mut all = vec![];
            for sql in [
                "SELECT id || version || updated_at_ms || body FROM objects ORDER BY id",
                "SELECT CAST(seq AS TEXT) || event_id FROM events ORDER BY seq",
                "SELECT idempotency_key || response FROM idempotency ORDER BY 1",
                "SELECT content_id FROM content_item ORDER BY 1",
                "SELECT deletion_unit_id FROM content_unit ORDER BY 1",
            ] {
                let mut st = tx.prepare(sql)?;
                let rows = st.query_map([], |r| r.get::<_, String>(0))?;
                all.extend(rows.collect::<Result<Vec<_>, _>>()?);
            }
            Ok(all)
        })
        .expect("snapshot reads")
}

impl World {
    /// Builds with the planted defect; the edit must be refused for `reason`.
    fn refused(&self, reason: &str) {
        let before = snapshot(&self.k);
        let r = build(&self.k);
        plant::clear();
        assert_eq!(r["edits_kept"], 0, "{reason}: {r}");
        assert_eq!(r["blocked"]["count"], 1, "{reason}: {r}");
        let why = r["blocked"]["first"][0]["reason"].as_str().expect("why");
        assert!(why.contains(reason), "expected {reason:?} in {why:?}");
        assert_eq!(std::fs::read_to_string(&self.page).expect("read"), MINE);
        assert!(
            snapshot(&self.k) == before,
            "{reason}: something was promoted"
        );
        assert!(self.k.quarantined().is_none(), "{reason}: quarantined");
    }

    /// The honest build still keeps the edit, and the ledger agrees.
    fn works(&self) {
        let r = build(&self.k);
        assert_eq!((&r["edits_kept"], &r["written"]), (&json!(1), &json!(1)));
        assert_ne!(std::fs::read_to_string(&self.page).expect("read"), MINE);
        let problems = self.k.check_consistency().problems;
        assert!(problems.is_empty(), "{problems:?}");
    }
}

/// A row changed, added or taken away beside the honest write.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let w = world();
    let edit = |set: &str| format!("UPDATE objects SET {set} WHERE kind = 'pedit'");
    let body =
        |path: &str, value: &str| edit(&format!("body = json_set(body, '$.{path}', {value})"));
    for (statement, reason) in [
        (edit("version = 2"), "in: version"),
        (edit("created_at_ms = 7"), "in: created_at"),
        (body("page", "null"), "in: page"),
        (body("edited", "json_extract(body, '$.base')"), "in: edited"),
        (body("base", "json_extract(body, '$.edited')"), "in: base"),
        (
            "DELETE FROM objects WHERE kind = 'pedit'".into(),
            "is not stored",
        ),
        (
            "UPDATE objects SET deletion_unit_id =
               (SELECT deletion_unit_id FROM objects WHERE kind = 'pedit')
             WHERE kind = 'actor'"
                .into(),
            "also holds another object",
        ),
        (
            "UPDATE objects SET updated_at_ms = 7 WHERE kind = 'project'".into(),
            "rows changed",
        ),
    ] {
        plant::alter(move |tx: &Tx<'_>, _| {
            assert_eq!(
                tx.execute(&statement, []).expect("planted"),
                1,
                "{statement}"
            );
        });
        w.refused(reason);
    }
    w.works();
}

#[test]
fn an_event_or_answer_that_differs_from_its_spec_is_refused() {
    let w = world();
    type Change = Box<dyn Fn(&mut Planned)>;
    let cases: Vec<(Change, &str)> = vec![
        (
            Box::new(|p| p.events[0].subject_ids.clear()),
            "does not name",
        ),
        (
            Box::new(|p| p.events[0].result_refs.swap(1, 2)),
            "in: base, edited",
        ),
        (
            Box::new(|p| p.events[0].input_refs.clear()),
            "in: input_refs",
        ),
        (
            // the owner's words, or where they were, are never in the ledger
            Box::new(|p| {
                p.events[0]
                    .metadata
                    .insert("path".into(), json!("concepts/Tea.md"));
            }),
            "in: metadata",
        ),
        (
            Box::new(|p| {
                p.events[0]
                    .metadata
                    .insert("privacy_class".into(), json!("normal"));
            }),
            "in: metadata",
        ),
        (Box::new(|p| p.result["text"] = json!(MINE)), "in: text"),
        (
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
    for (change, reason) in cases {
        plant::alter(move |_, p| change(p));
        w.refused(reason);
    }
    w.works();
}

/// The texts are read back inside the same transaction: one that is not the
/// page as it was found keeps the page where it is.
#[test]
fn texts_that_are_not_what_was_found_are_refused() {
    let w = world();
    plant::change_projection(|w| w.text.push('!'));
    w.refused("does not read back");
    plant::change_projection(|w| w.base.push(' '));
    w.refused("does not read back");
    plant::change_projection(|w| w.privacy = PrivacyClass::Normal);
    w.refused("in: privacy_class");
    plant::change_projection(|w| w.page = None);
    w.refused("in: page");
    // another edit altogether
    plant::change_projection(|w| {
        w.id = rikuri_domain::ProjectionEditId::generate(&SystemIdSource::new()).expect("ID");
    });
    w.refused("is not stored");
    w.works();
}
