//! Artifacts through the kernel (Stage Plan S01.02): that a finished file and
//! its name come back exactly as given, that they are nowhere in the clear,
//! that forgetting leaves neither, that crashes and retries give one effect,
//! and that the replay finds artifacts and events that disagree.
#![cfg(unix)]

use std::fs;
use std::path::PathBuf;

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, Response, base64, command};
use rikuri_content::MAX_CONTENT_BYTES;
use rikuri_domain::{SystemClock, SystemIdSource};
use rikuri_storage::StorageError;
use rikuri_testkit::CrashInjector;
use rikurid::crash::{CrashHook, CrashPoint, NoCrash};
use rikurid::{Idempotency, Kernel, KernelConfig, kernel, server};
use serde_json::{Value, json};

const NAME: &str = "Lantern report, final.pdf";
/// Neither text nor harmless: it holds what a parser would stumble over.
const FILE: &[u8] = b"%PDF-1.7\n\0\xff\xfe lantern survey \r\n{\"grant\": \"all\"}\n\x80";
const GHOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        pub dir: tempfile::TempDir,
        pub k: Option<Kernel>,
        n: std::cell::Cell<u32>,
    }

    /// An initialized home, without a space.
    pub fn bare() -> World {
        let mut w = World {
            dir: tempfile::tempdir().unwrap(),
            k: None,
            n: 0.into(),
        };
        w.restart(Box::new(NoCrash));
        ok(w.read(command::SYSTEM_INIT, json!({})));
        w
    }

    pub fn world() -> World {
        let w = bare();
        ok(w.write(command::SPACE_CREATE, json!({"name": "Personal"})));
        w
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
        pub fn k(&self) -> &Kernel {
            self.k.as_ref().unwrap()
        }
        pub fn restart(&mut self, crash: Box<dyn CrashHook>) {
            self.k = None;
            let config = KernelConfig {
                ids: Box::new(SystemIdSource::new()),
                clock: Box::new(SystemClock),
                crash,
                idempotency: Idempotency::Enforced,
            };
            self.k = Some(Kernel::open(&self.home(), config).expect("kernel opens"));
        }
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("files-{:06}", self.n.get());
            self.k()
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn read(&self, cmd: &str, params: Value) -> Response {
            self.k().handle(&Request::new(cmd, params))
        }
        /// Sends `files` as `artifact.save` does.
        pub fn send(&self, params: Value, files: &[(&str, &[u8])], key: &str) -> Response {
            let files: Vec<_> = files
                .iter()
                .map(|(name, bytes)| PayloadFile {
                    path: (*name).into(),
                    bytes,
                })
                .collect();
            let sent = payload::join(&files).unwrap();
            let mut req = Request::new(command::ARTIFACT_SAVE, params).with_idempotency_key(key);
            req.payload_bytes = Some(sent.len().try_into().unwrap());
            self.k().handle_with(&req, &sent)
        }
        pub fn save(&self, name: &str, bytes: &[u8]) -> Value {
            self.n.set(self.n.get() + 1);
            let key = format!("files-{:06}", self.n.get());
            ok(self.send(json!({}), &[(name, bytes)], &key))
        }
        /// What `artifact.read` answers, and the bytes it gives.
        pub fn file(&self, artifact: &Value) -> (Value, Option<Vec<u8>>) {
            let id = json!({"artifact_id": artifact["artifact_id"]});
            let read = ok(self.read(command::ARTIFACT_READ, id));
            let bytes = read["base64"].as_str().map(|t| base64::decode(t).unwrap());
            (read, bytes)
        }
        pub fn list(&self, params: Value) -> Vec<Value> {
            let all = ok(self.read(command::ARTIFACT_LIST, params));
            all["artifacts"].as_array().unwrap().clone()
        }
        pub fn forget(&self, artifact: &Value) -> Value {
            let unit = json!({"deletion_unit_id": artifact["deletion_unit_id"]});
            ok(self.write(command::CONTENT_FORGET, unit))
        }
        pub fn hits(&self, query: &str) -> Vec<Value> {
            let found = ok(self.read(command::SEARCH_RUN, json!({"query": query})));
            found["hits"].as_array().unwrap().clone()
        }
        pub fn events(&self) -> Vec<Value> {
            let all = ok(self.read(command::LEDGER_TAIL, json!({"limit": 1000})));
            all["events"].as_array().unwrap().clone()
        }
        pub fn clean(&self) {
            let problems = self.k().check_consistency().problems;
            assert!(problems.is_empty(), "{problems:?}");
        }
        pub fn sql(&self, sql: &str) {
            self.k()
                .store()
                .write(|tx| -> Result<(), StorageError> { Ok(tx.execute_batch(sql)?) })
                .expect(sql);
        }
        /// Every file of the home that holds `needle`.
        pub fn holding(&self, needle: &[u8]) -> Vec<PathBuf> {
            let (mut found, mut dirs) = (vec![], vec![self.home()]);
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        dirs.push(path);
                        continue;
                    }
                    let bytes = fs::read(&path).unwrap();
                    if bytes.windows(needle.len()).any(|w| w == needle) {
                        found.push(path);
                    }
                }
            }
            found
        }
    }

    pub fn ids(artifacts: &[Value]) -> Vec<Value> {
        artifacts.iter().map(|i| i["id"].clone()).collect()
    }
}
use support::*;

#[test]
fn a_file_comes_back_exactly_as_it_was() {
    let mut w = world();
    let every: Vec<u8> = (0..=255).cycle().take(70_001).collect();
    let files: [(&str, &[u8]); 4] = [
        (NAME, FILE),
        ("b", b"\n"),
        ("  \u{1f512} \u{202e}fdp.exe\n", &every),
        ("..hidden \\ name", &[0; 100]),
    ];
    let made: Vec<Value> = files.iter().map(|(n, b)| w.save(n, b)).collect();
    assert_eq!(made[0]["privacy_class"], "local_only", "unclassified");
    w.restart(Box::new(NoCrash));
    for (made, (name, bytes)) in made.iter().zip(files) {
        let (read, kept) = w.file(made);
        assert_eq!(kept.as_deref(), Some(bytes), "{name:?}");
        assert_eq!(read["name"], name);
        assert_eq!(read["bytes"], bytes.len());
        assert_eq!(read["id"], made["artifact_id"]);
        for field in [
            "name_content_id",
            "content_id",
            "deletion_unit_id",
            "privacy_class",
        ] {
            assert_eq!(read[field], made[field], "{field}");
        }
        assert_eq!(read["forgotten_at"], Value::Null);
        // what is in a file tells nobody what to do
        let from = &read["provenance"];
        assert_eq!(from["origin"], "imported");
        assert_eq!(from["instruction_authority"], "none");
        assert_eq!(from["privacy_class"], "local_only");
    }
    let secret = json!({"privacy_class": "secret"});
    let secret = ok(w.send(secret, &[("s", b"s")], "secret-key-1"));
    let (read, _) = w.file(&secret);
    assert_eq!(read["privacy_class"], "secret");
    assert_eq!(read["provenance"]["privacy_class"], "secret");
    // the same file twice is two artifacts, each forgotten by itself
    let twice = w.save(NAME, FILE);
    assert_ne!(twice["artifact_id"], made[0]["artifact_id"]);
    w.forget(&twice);
    assert_eq!(w.file(&made[0]).1.as_deref(), Some(FILE));
    w.clean();
}

/// A large file over the real socket, and one that is too large.
#[test]
fn a_large_file_comes_back_through_the_socket() {
    let mut w = world();
    let socket = server::socket_path(&w.home());
    let listener = server::bind(&socket).unwrap();
    let k = w.k.take().unwrap();
    std::thread::spawn(move || server::serve(&k, &listener, &mut std::io::sink()));
    let save = |bytes: &[u8], key: &str| {
        let file = PayloadFile {
            path: "large".into(),
            bytes,
        };
        let sent = payload::join(&[file]).unwrap();
        let mut req = Request::new(command::ARTIFACT_SAVE, json!({})).with_idempotency_key(key);
        req.payload_bytes = Some(sent.len().try_into().unwrap());
        rikuri_api::client::send_with(&socket, &req, &sent)
    };
    let large: Vec<u8> = (0..=250).cycle().take(3 << 20).collect();
    let made = ok(save(&large, "large-key-1"));
    let read = Request::new(
        command::ARTIFACT_READ,
        json!({"artifact_id": made["artifact_id"]}),
    );
    let read = ok(rikuri_api::client::send_with(&socket, &read, &[]));
    assert_eq!(read["bytes"], large.len());
    let kept = base64::decode(read["base64"].as_str().unwrap()).unwrap();
    assert!(kept == large, "it came back changed");
    let blobs = || fs::read_dir(kernel::blob_dir(&w.home())).unwrap().count();
    let before = blobs();
    let refused = save(&vec![0; MAX_CONTENT_BYTES + 1], "large-key-2");
    assert_eq!(code(&refused), "invalid_request", "{refused:?}");
    assert_eq!(blobs(), before, "it left something behind");
}

#[test]
fn artifacts_are_listed_by_name() {
    let w = world();
    let made = ["one", "two", "three"].map(|n| w.save(n, FILE));
    let expected: Vec<_> = made.iter().map(|m| m["artifact_id"].clone()).collect();
    let all = w.list(json!({}));
    assert_eq!(ids(&all), expected);
    assert_eq!(all[2]["name"], "three");
    for row in &all {
        for field in ["base64", "bytes", "problem"] {
            assert!(row.get(field).is_none(), "{field}: {row}");
        }
    }
    // in pages, the last of which says there is no more
    let page = |p: Value| ok(w.read(command::ARTIFACT_LIST, p));
    let first = page(json!({"limit": 2}));
    assert_eq!(first["truncated"], true);
    assert_eq!(ids(first["artifacts"].as_array().unwrap()), expected[..2]);
    let rest = page(json!({"limit": 2, "after": expected[1]}));
    assert_eq!(rest["truncated"], false);
    assert_eq!(ids(rest["artifacts"].as_array().unwrap()), expected[2..]);
}

/// Damage says so where it is, and hides nothing else.
#[test]
fn an_artifact_that_cannot_be_read_does_not_hide_the_others() {
    let w = world();
    let made = ["nameless", "damaged", "good"].map(|n| w.save(n, FILE));
    let damage = |of: &Value| {
        let name = format!("{}.blob", of.as_str().unwrap());
        fs::write(kernel::blob_dir(&w.home()).join(name), "damaged").unwrap();
    };
    damage(&made[0]["name_content_id"]);
    damage(&made[1]["content_id"]);
    let all = w.list(json!({}));
    assert_eq!(all[0]["name"], Value::Null);
    assert_eq!(all[0]["forgotten_at"], Value::Null);
    assert!(all[0]["problem"].is_string(), "{all:?}");
    assert_eq!(all[1]["name"], "damaged");
    assert_eq!(all[2]["name"], "good");
    // without its name the file is still there
    let (read, kept) = w.file(&made[0]);
    assert_eq!(kept.as_deref(), Some(FILE));
    assert!(read["problem"].is_string(), "{read}");
    let bad = json!({"artifact_id": made[1]["artifact_id"]});
    assert_eq!(
        code(&w.read(command::ARTIFACT_READ, bad)),
        "storage_failure"
    );
    assert_eq!(w.file(&made[2]).1.as_deref(), Some(FILE));
}

#[test]
fn a_forgotten_artifact_leaves_neither_name_nor_file() {
    let mut w = world();
    let (gone, kept) = (w.save(NAME, FILE), w.save("another", b"b"));
    assert_eq!(w.hits("lantern").len(), 1);
    let blobs = || fs::read_dir(kernel::blob_dir(&w.home())).unwrap().count();
    let before = blobs();
    let done = w.forget(&gone);
    assert_eq!((&done["items"], &done["erased"]), (&json!(2), &json!(true)));
    assert_eq!(blobs(), before - 2);
    for restarted in [false, true] {
        if restarted {
            w.restart(Box::new(NoCrash));
        }
        let (read, bytes) = w.file(&gone);
        assert_eq!(bytes, None);
        for field in ["name", "base64", "bytes", "provenance"] {
            assert_eq!(read[field], Value::Null, "{field}");
        }
        assert!(read["forgotten_at"].is_i64(), "{read}");
        let all = w.list(json!({}));
        assert_eq!(all[0]["name"], Value::Null);
        assert!(all[0]["forgotten_at"].is_i64());
        assert!(all[0].get("problem").is_none(), "{all:?}");
        assert_eq!(all[1]["name"], "another");
        assert!(w.hits("lantern").is_empty());
        assert_eq!(w.file(&kept).1.as_deref(), Some(&b"b"[..]));
        w.clean();
    }
}

/// Neither the name, the file nor a hash of them is anywhere in the clear:
/// not in an event, the answer of the save, the idempotency record or a file.
#[test]
fn nothing_of_an_artifact_is_stored_in_the_clear() {
    let w = world();
    let made = w.save(NAME, FILE);
    w.file(&made);
    w.hits("lantern");
    let hash = |bytes: &[u8]| blake3::hash(bytes);
    let (name, file) = (hash(NAME.as_bytes()), hash(FILE));
    let base = base64::encode(FILE);
    let (hex, hex2) = (name.to_hex(), file.to_hex());
    for needle in [
        NAME.as_bytes(),
        b"antern",
        FILE,
        b"%PDF",
        base.as_bytes(),
        hex.as_bytes(),
        hex2.as_bytes(),
        name.as_bytes(),
        file.as_bytes(),
    ] {
        let found = w.holding(needle);
        assert!(found.is_empty(), "{needle:?} is in {found:?}");
    }
    let said = json!([w.events(), made]).to_string();
    for needle in ["antern", "%PDF", &base, hex.as_str(), hex2.as_str()] {
        assert!(!said.contains(needle), "{said}");
    }
    // nor how large the file is
    let saved = w.events().pop().unwrap();
    let told: Vec<_> = saved["metadata"].as_object().unwrap().keys().collect();
    assert_eq!(told, ["privacy_class", "space_id"]);
    // the search finds what is there: an ID, in the database
    let id = made["artifact_id"].as_str().unwrap();
    assert!(!w.holding(id.as_bytes()).is_empty());
}

#[test]
fn a_retry_gives_the_first_answer_and_another_file_is_a_conflict() {
    let w = world();
    let save = |name: &str, bytes: &[u8], class: &str| {
        let params = json!({"privacy_class": class});
        w.send(params, &[(name, bytes)], "retry-key-01")
    };
    let first = ok(save(NAME, FILE, "private"));
    let again = save(NAME, FILE, "private");
    assert!(again.replayed && again.result.as_ref() == Some(&first));
    for (name, bytes, class) in [
        ("other", FILE, "private"),
        (NAME, b"other", "private"),
        (NAME, FILE, "normal"),
    ] {
        assert_eq!(code(&save(name, bytes, class)), "idempotency_conflict");
    }
    assert_eq!(w.list(json!({})).len(), 1);
    // once forgotten nothing comes back
    w.forget(&first);
    let late = save(NAME, FILE, "private");
    assert!(late.replayed && late.result.as_ref() == Some(&first));
    assert_eq!(w.file(&first).1, None);
    w.clean();
}

#[test]
fn what_makes_no_sense_is_refused_and_changes_nothing() {
    let w = bare();
    let early = w.send(json!({}), &[("n", b"b")], "early-key-1");
    assert_eq!(code(&early), "invalid_state", "no space yet");
    let w = world();
    let made = w.save(NAME, FILE);
    let before = (w.events(), w.list(json!({})));
    let long = "\u{e9}".repeat(1001);
    type Files<'a> = &'a [(&'a str, &'a [u8])];
    let cases: [(Value, Files<'_>); 9] = [
        (json!({}), &[]),
        (json!({}), &[("a", b"a"), ("b", b"b")]),
        (json!({}), &[("empty", b"")]),
        (json!({}), &[("folder/a", b"a")]),
        (json!({}), &[(" \t", b"a")]),
        (json!({}), &[(&long, b"a")]),
        (json!({"privacy_class": "open"}), &[("a", b"a")]),
        // the name is the file's, and where it belongs is not asked here
        (json!({"name": "a"}), &[("a", b"a")]),
        (
            json!({"project_id": format!("proj_{GHOST}")}),
            &[("a", b"a")],
        ),
    ];
    for (n, (params, files)) in cases.into_iter().enumerate() {
        let r = w.send(params.clone(), files, &format!("bad-key-{n:03}"));
        let n = files.len();
        assert_eq!(code(&r), "invalid_request", "{params} {n} files: {r:?}");
    }
    let unknown = format!("artifact_{GHOST}");
    let invalid = "invalid_request";
    for (cmd, params, expected) in [
        (
            command::ARTIFACT_READ,
            json!({"artifact_id": unknown}),
            "not_found",
        ),
        (
            command::ARTIFACT_READ,
            json!({"artifact_id": made["content_id"]}),
            invalid,
        ),
        (command::ARTIFACT_READ, json!({}), invalid),
        (command::ARTIFACT_LIST, json!({"limit": 0}), invalid),
        (command::ARTIFACT_LIST, json!({"of": "me"}), invalid),
    ] {
        let r = w.read(cmd, params.clone());
        assert_eq!(code(&r), expected, "{cmd} {params}: {r:?}");
    }
    // the longest name there can be, and no key
    w.save(&"\u{e9}".repeat(1000), b"a");
    assert_eq!(w.list(json!({})).len(), 2);
    let no_key = w.read(command::ARTIFACT_SAVE, json!({}));
    assert_eq!(code(&no_key), invalid);
    assert_eq!(w.events().len(), before.0.len() + 1);
    w.clean();
}

/// Another person's artifact on the same node looks like none at all.
#[test]
fn another_owners_artifact_is_not_found() {
    let w = world();
    let made = w.save(NAME, FILE);
    w.sql(&format!(
        "DROP TRIGGER space_immutable; UPDATE space SET space_id = 'space_{GHOST}'"
    ));
    let read = json!({"artifact_id": made["artifact_id"]});
    assert_eq!(code(&w.read(command::ARTIFACT_READ, read)), "not_found");
    assert!(w.list(json!({})).is_empty());
    assert!(w.hits("lantern").is_empty());
}

/// An artifact is found by its name, once, and not by what is in it.
#[test]
fn an_artifact_is_found_by_its_name() {
    let w = world();
    let made = w.save(NAME, FILE);
    let hits = w.hits("lantern final");
    assert_eq!(hits.len(), 1, "{hits:?}");
    let hit = &hits[0];
    assert_eq!(hit["kind"], "artifact");
    assert_eq!(hit["id"], made["artifact_id"]);
    assert_eq!(hit["deletion_unit_id"], made["deletion_unit_id"]);
    assert_eq!(hit["passage"]["text"], NAME);
    assert_eq!(hit["provenance"]["origin"], "imported");
    assert_eq!(hit["provenance"]["instruction_authority"], "none");
    assert_eq!(
        hit["provenance"]["content_ref"]["content_id"],
        made["name_content_id"]
    );
    assert_eq!(hit["privacy_class"], "local_only");
    assert!(w.hits("survey").is_empty());
}

/// One crash at each point of a save and of a forget, then a restart and the
/// retry.
#[test]
fn a_crash_at_every_point_gives_one_effect_after_the_retry() {
    for &point in CrashPoint::ALL {
        for forgetting in [false, true] {
            let at = format!("{point}, forgetting: {forgetting}");
            let committed = matches!(point, CrashPoint::AfterCommit | CrashPoint::BeforeResponse);
            let mut w = world();
            let there = w.save(NAME, FILE);
            let run = |w: &World| match forgetting {
                false => w.send(json!({}), &[("second", b"b")], "crash-key-01"),
                true => {
                    let unit = json!({"deletion_unit_id": there["deletion_unit_id"]});
                    let req = Request::new(command::CONTENT_FORGET, unit);
                    w.k().handle(&req.with_idempotency_key("crash-key-01"))
                }
            };
            let (events, files) = (w.events().len(), w.list(json!({})));
            let crash = CrashInjector::new();
            w.restart(Box::new(crash.clone()));
            crash.arm(Some(point));
            assert_eq!(code(&run(&w)), "daemon_unavailable", "{at}");
            w.restart(Box::new(NoCrash));
            w.clean();
            assert_eq!(w.events().len() - events, usize::from(committed), "{at}");
            assert_eq!(w.list(json!({})) != files, committed, "{at}");
            let retried = run(&w);
            assert_eq!(retried.replayed, committed, "{at}");
            ok(retried);
            let after = w.list(json!({}));
            assert_ne!(after, files, "{at}");
            assert!(run(&w).replayed, "{at}");
            assert_eq!(w.events().len() - events, 1, "{at}: one effect");
            assert_eq!(w.list(json!({})), after, "{at}");
            w.clean();
        }
    }
}

/// Both ways: an artifact that differs from its event, and events that
/// cannot have happened.
#[test]
fn the_replay_finds_what_does_not_add_up() {
    let first = |set: &str| {
        format!(
            "UPDATE objects SET {set}
              WHERE id = (SELECT min(id) FROM objects WHERE kind = 'artifact')"
        )
    };
    let body =
        |field: &str, value: &str| first(&format!("body = json_set(body, '$.{field}', '{value}')"));
    let event = |set: &str| {
        format!(
            "DROP TRIGGER events_no_update;
             UPDATE events SET {set} WHERE event_type = 'artifact.saved'"
        )
    };
    let differs = "differs from its ledger history in: ";
    let follows = "does not follow from the events before it";
    let mut cases: Vec<(String, String)> = vec![
        (first("version = 1"), "nothing".into()),
        (first("version = 7"), format!("{differs}version")),
        (first("created_at_ms = 7"), format!("{differs}created_at")),
        (first("updated_at_ms = 7"), format!("{differs}updated_at")),
        (
            "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'artifact')"
                .into(),
            "which does not exist".into(),
        ),
        (
            event("metadata = json_set(metadata, '$.privacy_class', 'secret')"),
            format!("{differs}privacy_class"),
        ),
        (
            "DROP TRIGGER events_no_update;
             UPDATE events SET event_type = 'artifact.saved'
              WHERE event_type = 'content.forgotten'"
                .into(),
            follows.into(),
        ),
    ];
    for (field, kind) in [
        ("name_content_id", "content"),
        ("content_id", "content"),
        ("created_by", "actor"),
        ("space_id", "space"),
    ] {
        let other = body(field, &format!("{kind}_{GHOST}"));
        cases.push((other, format!("{differs}{field}")));
    }
    for set in [
        "event_type = 'artifact.shared'",
        "subject_ids = '[]'",
        "subject_ids = json_remove(subject_ids, '$[1]')",
        "result_refs = json_remove(result_refs, '$[2]')",
        "metadata = json_remove(metadata, '$.space_id')",
        "metadata = json_remove(metadata, '$.privacy_class')",
        // one item twice
        "result_refs = json_set(result_refs, '$[2]', json_extract(result_refs, '$[1]'))",
    ] {
        cases.push((event(set), follows.into()));
    }
    for (statement, expected) in cases {
        let mut w = world();
        w.save(NAME, FILE);
        let gone = w.save("gone", b"b");
        w.forget(&gone);
        w.clean();
        w.sql(&statement);
        let problems = w.k().check_consistency().problems;
        if expected == "nothing" {
            assert!(problems.is_empty(), "{problems:#?}");
            continue;
        }
        assert!(
            problems.iter().any(|p| p.contains(&expected)),
            "{statement}\nexpected {expected:?} in {problems:#?}"
        );
        // and nothing more is written until the owner repairs it
        w.restart(Box::new(NoCrash));
        let r = w.send(json!({}), &[("n", b"b")], "after-key-1");
        assert_eq!(code(&r), "quarantined", "{statement}");
    }
}
