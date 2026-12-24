//! The Project Registry through the kernel (Stage Plan S01.06): what each
//! command does and refuses, that nothing raises a project's trust, that the
//! owner's words stay out of history, and that the replay finds rows and
//! events that disagree.
#![cfg(unix)]

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use rikuri_api::{Request, Response, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikuri_storage::StorageError;
use rikurid::crash::NoCrash;
use rikurid::{Idempotency, Kernel, KernelConfig};
use serde_json::{Value, json};

const GHOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

#[cfg(test)]
mod support {
    use super::*;

    pub fn open(home: &Path) -> Kernel {
        Kernel::open(
            home,
            KernelConfig {
                ids: Box::new(SystemIdSource::new()),
                clock: Box::new(SystemClock),
                crash: Box::new(NoCrash),
                idempotency: Idempotency::Enforced,
            },
        )
        .expect("kernel opens")
    }

    pub struct World {
        pub dir: tempfile::TempDir,
        pub k: Kernel,
        pub n: std::cell::Cell<u32>,
    }

    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let k = open(&dir.path().join("home"));
        ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
        World {
            dir,
            k,
            n: std::cell::Cell::new(0),
        }
    }

    pub fn ok(r: Response) -> Value {
        assert!(r.error.is_none(), "refused: {r:?}");
        r.result.unwrap_or(Value::Null)
    }

    pub fn code(r: &Response) -> &'static str {
        r.error.as_ref().map_or("ok", |e| e.code.as_str())
    }

    impl World {
        pub fn home(&self) -> PathBuf {
            self.dir.path().join("home")
        }
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("projects-{:06}", self.n.get());
            self.k
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn read(&self, cmd: &str, params: Value) -> Response {
            self.k.handle(&Request::new(cmd, params))
        }
        pub fn project(&self, name: &str) -> Value {
            ok(self.write(command::PROJECT_CREATE, json!({"name": name})))["project_id"].clone()
        }
        pub fn add(&self, project: &Value, address: &str, main: bool) -> Value {
            let p = json!({"project_id": project, "kind": "git_remote", "address": address,
                           "authoritative": main});
            ok(self.write(command::LOCATION_ADD, p))["location_id"].clone()
        }
        pub fn resolve(&self, project: &Value) -> Response {
            self.read(command::PROJECT_RESOLVE, json!({"project_id": project}))
        }
        /// The one place that counts, or why there is none.
        pub fn place(&self, project: &Value) -> String {
            let r = self.resolve(project);
            match &r.result {
                Some(v) => v["location"]["address"].as_str().unwrap().to_owned(),
                None => code(&r).to_owned(),
            }
        }
        pub fn events(&self) -> Vec<Value> {
            let tail = ok(self.read(command::LEDGER_TAIL, json!({"limit": 1000})));
            tail["events"].as_array().unwrap().clone()
        }
        pub fn clean(&self) {
            let problems = self.k.check_consistency().problems;
            assert!(problems.is_empty(), "{problems:?}");
        }
        pub fn sql(&self, statement: &str) {
            self.k
                .store()
                .write(|tx| -> Result<(), StorageError> {
                    tx.execute_batch(statement)?;
                    Ok(())
                })
                .expect(statement);
        }
    }
}
use support::*;

#[test]
fn a_project_resolves_to_the_place_that_counts() {
    let w = world();
    let p = w.project("  KV-cache experiment ");
    let shown = ok(w.read(command::PROJECT_SHOW, json!({"project_id": p})));
    assert_eq!(shown["project"]["name"], "KV-cache experiment");
    assert_eq!(shown["project"]["trust"], "untrusted_read");
    assert_eq!(shown["locations"], json!([]));

    // no place, then a place nobody chose: never a guess
    assert_eq!(w.place(&p), "invalid_state");
    let git = w.add(&p, "git@github.com:me/kv.git", false);
    let r = w.resolve(&p);
    assert_eq!(code(&r), "invalid_state");
    assert_eq!(r.error.unwrap().details["current_locations"], 1);

    let folder = json!({"project_id": p, "kind": "folder", "device": "Ryzen.local",
                        "address": "/home/me/kv", "authoritative": true});
    let added = ok(w.write(command::LOCATION_ADD, folder));
    assert_eq!(added["instead_of"], Value::Null);
    let folder = added["location_id"].clone();
    // by its ID, and by its name in any capitals
    for by in [
        json!({"project_id": p}),
        json!({"name": " kv-CACHE experiment"}),
    ] {
        let r = ok(w.read(command::PROJECT_RESOLVE, by));
        assert_eq!(r["project_id"], p);
        assert_eq!(r["trust"], "untrusted_read");
        assert_eq!(
            r["location"],
            json!({"location_id": folder, "kind": "folder", "device": "ryzen",
                   "address": "/home/me/kv", "status": "current", "authoritative": true})
        );
    }

    // another place counts now, and the answer names the one before
    let chosen = ok(w.write(command::LOCATION_CHOOSE, json!({"location_id": git})));
    assert_eq!(chosen["instead_of"], folder);
    assert_eq!(w.place(&p), "git@github.com:me/kv.git");
    // once retired there is none again, though the folder is still known
    let retired = ok(w.write(command::LOCATION_RETIRE, json!({"location_id": git})));
    assert_eq!(retired["was_authoritative"], true);
    assert_eq!(w.place(&p), "invalid_state");
    // back at the same address: a new location; the old one stays as it was
    let again = w.add(&p, "git@github.com:me/kv.git", true);
    assert_ne!(again, git);
    let shown = ok(w.read(command::PROJECT_SHOW, json!({"project_id": p})));
    let rows: Vec<_> = shown["locations"].as_array().unwrap().iter().collect();
    let ids: Vec<_> = rows.iter().map(|l| l["location_id"].clone()).collect();
    assert_eq!(ids, [folder, again, git]);
    assert_eq!(rows[2]["status"], "retired");
    w.clean();
    // the same after a restart
    let home = w.home();
    let World { dir: _dir, k, .. } = w;
    drop(k);
    let k = open(&home);
    let r = ok(k.handle(&Request::new(
        command::PROJECT_RESOLVE,
        json!({"project_id": p}),
    )));
    assert_eq!(r["location"]["address"], "git@github.com:me/kv.git");
}

#[test]
fn every_project_is_listed_with_its_place() {
    let w = world();
    let (a, b) = (w.project("A"), w.project("B"));
    w.add(&a, "h:a", true);
    w.add(&a, "h:a2", false);
    w.add(&b, "h:b", false);
    let list = ok(w.read(command::PROJECT_LIST, json!({})));
    let rows: Vec<_> = list["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap(),
                p["authoritative"]["address"].as_str(),
            )
        })
        .collect();
    assert_eq!(rows, [("Inbox", None), ("A", Some("h:a")), ("B", None)]);
    assert_eq!(list["truncated"], false);
    let list = ok(w.read(command::PROJECT_LIST, json!({"limit": 2})));
    assert_eq!(list["projects"].as_array().unwrap().len(), 2);
    assert_eq!(list["truncated"], true);
    for limit in [0, 201] {
        let r = w.read(command::PROJECT_LIST, json!({"limit": limit}));
        assert_eq!(code(&r), "invalid_request");
    }
}

#[test]
fn what_makes_no_sense_is_refused_and_changes_nothing() {
    let w = world();
    let p = w.project("One");
    let main = w.add(&p, "h:one", true);
    let gone = w.add(&p, "h:two", false);
    ok(w.write(command::LOCATION_RETIRE, json!({"location_id": gone})));
    let ghost = format!("project_{GHOST}");
    let no_place = format!("location_{GHOST}");
    let long = "x".repeat(201);
    let add = |more: Value| {
        let mut params = json!({"project_id": p, "kind": "git_remote", "address": "h:x"});
        for (k, v) in more.as_object().unwrap() {
            params[k] = v.clone();
        }
        (command::LOCATION_ADD, params)
    };
    let events = w.events();
    for ((cmd, params), expected) in [
        (
            (command::PROJECT_CREATE, json!({"name": " oNE "})),
            "invalid_state",
        ),
        (
            (command::PROJECT_CREATE, json!({"name": "inbox"})),
            "invalid_state",
        ),
        (
            (command::PROJECT_CREATE, json!({"name": "  "})),
            "invalid_request",
        ),
        (
            (command::PROJECT_CREATE, json!({"name": "a\nb"})),
            "invalid_request",
        ),
        (
            (command::PROJECT_CREATE, json!({"name": long})),
            "invalid_request",
        ),
        (add(json!({"project_id": ghost})), "not_found"),
        (add(json!({"address": "h:one"})), "invalid_state"),
        (add(json!({"kind": "website"})), "invalid_request"),
        (add(json!({"device": "ryzen"})), "invalid_request"),
        (
            add(json!({"kind": "folder", "address": "/x"})),
            "invalid_request",
        ),
        (
            (command::LOCATION_CHOOSE, json!({"location_id": main})),
            "invalid_state",
        ),
        (
            (command::LOCATION_CHOOSE, json!({"location_id": gone})),
            "invalid_state",
        ),
        (
            (command::LOCATION_RETIRE, json!({"location_id": gone})),
            "invalid_state",
        ),
        (
            (command::LOCATION_CHOOSE, json!({"location_id": no_place})),
            "not_found",
        ),
        (
            (command::LOCATION_RETIRE, json!({"location_id": no_place})),
            "not_found",
        ),
    ] {
        let r = w.write(cmd, params.clone());
        assert_eq!(code(&r), expected, "{cmd} {params}");
    }
    for (params, expected) in [
        (json!({}), "invalid_request"),
        (json!({"project_id": p, "name": "One"}), "invalid_request"),
        (json!({"name": "Two"}), "not_found"),
        (json!({"project_id": ghost}), "not_found"),
    ] {
        let r = w.read(command::PROJECT_RESOLVE, params.clone());
        assert_eq!(code(&r), expected, "{params}");
    }
    let r = w.read(command::PROJECT_SHOW, json!({"project_id": ghost}));
    assert_eq!(code(&r), "not_found");
    assert_eq!(w.events(), events);
    // 200 characters are a name
    w.project(&"é".repeat(200));
    w.clean();

    let dir = tempfile::tempdir().unwrap();
    let k = open(&dir.path().join("home"));
    let early = Request::new(command::PROJECT_CREATE, json!({"name": "x"}));
    let r = k.handle(&early.with_idempotency_key("early-000001"));
    assert_eq!(code(&r), "not_initialized");
}

/// Nothing a client sends can start a project trusted or make it so.
#[test]
fn no_command_raises_trust() {
    let w = world();
    let p = w.project("One");
    let l = w.add(&p, "h:one", true);
    for (cmd, params) in [
        (command::PROJECT_CREATE, json!({"name": "x"})),
        (
            command::LOCATION_ADD,
            json!({"project_id": p, "kind": "git_remote", "address": "h:x"}),
        ),
        (command::LOCATION_CHOOSE, json!({"location_id": l})),
        (command::LOCATION_RETIRE, json!({"location_id": l})),
    ] {
        for field in ["trust", "trusted", "permissions"] {
            let mut params = params.clone();
            params[field] = json!("trusted_scoped_execute");
            assert_eq!(
                code(&w.write(cmd, params)),
                "invalid_request",
                "{cmd} {field}"
            );
        }
    }
    let list = ok(w.read(command::PROJECT_LIST, json!({})));
    for p in list["projects"].as_array().unwrap() {
        assert_eq!(p["trust"], "untrusted_read", "{p}");
    }
}

/// Names and addresses are the owner's words. A refused password is nowhere.
#[test]
fn words_stay_out_of_events_and_a_password_out_of_everything() {
    let w = world();
    let p = w.project("Divorce papers");
    let secret =
        json!({"project_id": p, "kind": "git_remote", "address": "https://me:hunter2@h/x"});
    let r = w.write(command::LOCATION_ADD, secret);
    assert_eq!(code(&r), "invalid_request");
    assert!(!format!("{r:?}").contains("hunter2"));
    let folder = json!({"project_id": p, "kind": "folder", "device": "ryzen",
                        "address": "/home/me/divorce", "authoritative": true});
    let first = ok(w.write(command::LOCATION_ADD, folder))["location_id"].clone();
    let git = w.add(&p, "h:divorce", false);
    ok(w.write(command::LOCATION_CHOOSE, json!({"location_id": git})));
    ok(w.write(command::LOCATION_RETIRE, json!({"location_id": first})));
    let events = serde_json::to_string(&w.events()).unwrap();
    for word in ["ivorce", "ryzen", "hunter2"] {
        assert!(!events.contains(word), "{word}: {events}");
    }
    let kinds: Vec<_> = w.events()[1..]
        .iter()
        .map(|e| {
            assert_eq!(e["project_id"], p);
            e["event_type"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "project.created",
            "location.added",
            "location.added",
            "location.chosen",
            "location.retired"
        ]
    );
    let home = w.home();
    let World { dir: _dir, k, .. } = w;
    drop(k);
    for file in std::fs::read_dir(home.join("state")).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(7).any(|b| b == b"hunter2"));
    }
}

/// A row or event that changed behind the kernel's back.
#[test]
fn the_replay_finds_what_does_not_add_up() {
    let body = |kind: &str, path: &str, value: &str| {
        format!(
            "UPDATE objects SET body = json_set(body, '$.{path}', {value})
              WHERE id = (SELECT max(id) FROM objects WHERE kind = '{kind}')"
        )
    };
    let row = |kind: &str, set: &str| {
        format!(
            "UPDATE objects SET {set} WHERE id = (SELECT max(id) FROM objects WHERE kind = '{kind}')"
        )
    };
    let event = |kind: &str, set: &str| {
        format!(
            "DROP TRIGGER IF EXISTS events_no_update;
             UPDATE events SET {set} WHERE event_type = '{kind}'"
        )
    };
    let differs = "differs from its ledger history in: ";
    let follows = "does not follow from the events before it";
    let trusted = "'trusted_scoped_execute'";
    let cases = [
        (body("project", "trust", trusted), format!("{differs}trust")),
        (
            "UPDATE objects SET body = json_set(body, '$.trust', 'trusted_scoped_execute')
              WHERE id = (SELECT min(id) FROM objects WHERE kind = 'project')"
                .into(),
            format!("{differs}trust"),
        ),
        (
            body("project", "intent", "'private'"),
            format!("{differs}intent"),
        ),
        (row("project", "version = 2"), format!("{differs}version")),
        (
            row("project", "created_at_ms = 1"),
            format!("{differs}created_at"),
        ),
        (
            row("location", "updated_at_ms = 1"),
            format!("{differs}updated_at"),
        ),
        (
            body("location", "authoritative", "json('false')"),
            format!("{differs}authoritative"),
        ),
        (
            body("location", "status", "'retired'"),
            format!("{differs}status"),
        ),
        (
            body(
                "location",
                "place",
                "json('{\"kind\":\"storage\",\"device\":null,\"address\":\"s3://b\"}')",
            ),
            format!("{differs}kind"),
        ),
        (
            body(
                "location",
                "project_id",
                "(SELECT min(id) FROM objects WHERE kind = 'project')",
            ),
            format!("{differs}project"),
        ),
        (
            body("location", "place.address", "'https://token@h/x'"),
            "could not run".into(),
        ),
        (
            "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'location')"
                .into(),
            "which does not exist".into(),
        ),
        (
            "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'project')"
                .into(),
            "which does not exist".into(),
        ),
        (
            format!(
                "INSERT INTO objects SELECT 'project_{GHOST}', kind, version, schema_version,
                    privacy_class, deletion_unit_id, created_at_ms, updated_at_ms,
                    json_set(body, '$.id', 'project_{GHOST}')
                   FROM objects WHERE kind = 'project' LIMIT 1"
            ),
            "the ledger never created it".into(),
        ),
        (
            event("project.created", "event_type = 'project.trusted'"),
            follows.into(),
        ),
        (event("location.added", "project_id = NULL"), follows.into()),
        (
            event("location.chosen", "input_refs = '[]'"),
            follows.into(),
        ),
        (
            event(
                "location.chosen",
                &format!("project_id = 'project_{GHOST}'"),
            ),
            follows.into(),
        ),
        (
            event(
                "location.chosen",
                "event_type = 'location.retired', input_refs = '[]'",
            ),
            "authoritative".into(),
        ),
        // of another project, and one that is retired
        (
            event(
                "location.retired",
                "project_id = (SELECT min(id) FROM objects WHERE kind = 'project')",
            ),
            follows.into(),
        ),
        (
            event(
                "location.chosen",
                "subject_ids = (SELECT subject_ids FROM events
                                 WHERE event_type = 'location.retired')",
            ),
            follows.into(),
        ),
        (
            event("location.retired", "event_type = 'location.chosen'"),
            follows.into(),
        ),
        (
            event(
                "location.added",
                "metadata = '{\"kind\":\"folder\",\"authoritative\":false}'",
            ),
            follows.into(),
        ),
        (
            event("location.added", "metadata = '{\"kind\":\"git_remote\"}'"),
            follows.into(),
        ),
        (
            event("location.added", &format!("project_id = 'project_{GHOST}'")),
            follows.into(),
        ),
    ];
    for (statement, expected) in cases {
        let w = world();
        let p = w.project("One");
        w.add(&p, "h:1", true);
        let third = w.add(&p, "h:3", false);
        ok(w.write(command::LOCATION_RETIRE, json!({"location_id": third})));
        let second = w.add(&p, "h:2", false);
        ok(w.write(command::LOCATION_CHOOSE, json!({"location_id": second})));
        w.clean();
        w.sql(&statement);
        let problems = w.k.check_consistency().problems;
        assert!(
            problems.iter().any(|p| p.contains(&expected)),
            "{statement}\nexpected {expected:?} in {problems:#?}"
        );
        // and nothing more is written until the owner repairs it
        let r = w.write(command::PROJECT_CREATE, json!({"name": "x"}));
        assert_eq!(code(&r), "quarantined");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever the owner does in whatever order, at most one place counts:
    /// the one last chosen, unless it was retired.
    #[test]
    fn at_most_one_place_counts(steps in proptest::collection::vec((0u8..3, 0usize..6, any::<bool>()), 1..20)) {
        let w = world();
        let p = w.project("One");
        let mut known: Vec<(Value, bool)> = vec![];
        let mut counts: Option<usize> = None;
        for (i, (what, which, main)) in steps.into_iter().enumerate() {
            let which = if known.is_empty() { 0 } else { which % known.len() };
            match (what, known.get(which).cloned()) {
                (0, _) | (_, None) => {
                    known.push((w.add(&p, &format!("h:{i}"), main), true));
                    if main {
                        counts = Some(known.len() - 1);
                    }
                }
                (1, Some((id, current))) => {
                    let r = w.write(command::LOCATION_CHOOSE, json!({"location_id": id}));
                    prop_assert_eq!(r.ok, current && counts != Some(which));
                    if r.ok {
                        counts = Some(which);
                    }
                }
                (_, Some((id, current))) => {
                    let r = w.write(command::LOCATION_RETIRE, json!({"location_id": id}));
                    prop_assert_eq!(r.ok, current);
                    known[which].1 = false;
                    if counts == Some(which) {
                        counts = None;
                    }
                }
            }
            let resolved = w.resolve(&p).result.map(|r| r["location"]["location_id"].clone());
            prop_assert_eq!(resolved, counts.map(|c| known[c].0.clone()));
            let shown = ok(w.read(command::PROJECT_SHOW, json!({"project_id": p})));
            let marked = shown["locations"].as_array().unwrap().iter().filter(|l| l["authoritative"] == true).count();
            prop_assert_eq!(marked, usize::from(counts.is_some()));
        }
        w.clean();
    }
}
