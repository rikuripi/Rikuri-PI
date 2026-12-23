//! Encrypted content through the kernel (Stage Plan S01.01, second slice;
//! ADR 0020): what each command does and refuses, that no text or hash of it
//! is left anywhere, that crashes and retries give one effect, what a missing
//! or wrong master key stops, and that the replay finds rows and ledger
//! events that disagree.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use rikuri_api::{Request, Response, command};
use rikuri_domain::{DeletionUnitId, SystemClock, SystemIdSource};
use rikuri_storage::StorageError;
use rikuri_testkit::CrashInjector;
use rikurid::crash::{CrashPoint, NoCrash};
use rikurid::{Idempotency, Kernel, KernelConfig, kernel};
use serde_json::{Value, json};

const TEXT: &str = "the diary entry nobody else may read";

#[cfg(test)]
mod support {
    use super::*;

    pub fn open_with(home: &Path, crash: Box<dyn rikurid::crash::CrashHook>) -> Kernel {
        Kernel::open(
            home,
            KernelConfig {
                ids: Box::new(SystemIdSource::new()),
                clock: Box::new(SystemClock),
                crash,
                idempotency: Idempotency::Enforced,
            },
        )
        .expect("kernel opens")
    }

    pub struct World {
        pub dir: tempfile::TempDir,
        pub k: Option<Kernel>,
        pub n: std::cell::Cell<u32>,
    }

    /// An initialized home with the owner's space.
    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let k = open_with(&dir.path().join("home"), Box::new(NoCrash));
        ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
        let w = World {
            dir,
            k: Some(k),
            n: std::cell::Cell::new(0),
        };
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
        pub fn k(&self) -> &Kernel {
            self.k.as_ref().unwrap()
        }
        pub fn home(&self) -> PathBuf {
            self.dir.path().join("home")
        }
        pub fn key_file(&self) -> PathBuf {
            kernel::master_key_path(&self.home())
        }
        /// Stops the daemon, lets `change` at the home, starts it again.
        pub fn restart(&mut self, change: impl FnOnce(&World)) {
            self.k = None;
            change(self);
            self.k = Some(open_with(&self.home(), Box::new(NoCrash)));
        }
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("content-{:06}", self.n.get());
            self.k()
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn put(&self, text: &str) -> Value {
            ok(self.write(command::CONTENT_PUT, json!({"text": text})))
        }
        pub fn show(&self, stored: &Value) -> Response {
            self.k().handle(&Request::new(
                command::CONTENT_SHOW,
                json!({"content_id": stored["content_id"]}),
            ))
        }
        pub fn forget(&self, stored: &Value) -> Response {
            self.write(
                command::CONTENT_FORGET,
                json!({"deletion_unit_id": stored["deletion_unit_id"]}),
            )
        }
        pub fn blob(&self, stored: &Value) -> PathBuf {
            let name = format!("{}.blob", stored["content_id"].as_str().unwrap());
            kernel::blob_dir(&self.home()).join(name)
        }
        pub fn health(&self, component: &str) -> Value {
            let h = ok(self
                .k()
                .handle(&Request::new(command::SYSTEM_HEALTH, json!({}))));
            h["components"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["component"] == component)
                .unwrap()
                .clone()
        }
        pub fn clean(&self) {
            let problems = self.k().check_consistency().problems;
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(self.health("content")["state"], "healthy");
            assert_eq!(self.health("store")["state"], "healthy");
        }
        pub fn sql(&self, sql: &str) {
            self.k()
                .store()
                .write(|tx| -> Result<(), StorageError> { Ok(tx.execute_batch(sql)?) })
                .unwrap();
        }
        /// The unit's wrapped key as stored, without its nonce.
        pub fn wrapped_key(&self, stored: &Value) -> Vec<u8> {
            let unit = stored["deletion_unit_id"].as_str().unwrap();
            self.k()
                .store()
                .read(|tx| -> Result<Vec<u8>, StorageError> {
                    Ok(tx.query_row(
                        "SELECT substr(sealed, 25) FROM content_unit_key
                          JOIN content_unit ON slot = key_slot WHERE deletion_unit_id = ?1",
                        [unit],
                        |r| r.get(0),
                    )?)
                })
                .unwrap()
        }
        /// Every file of the home that holds `needle`.
        pub fn holding(&self, needle: &[u8]) -> Vec<PathBuf> {
            let (mut found, mut dirs) = (vec![], vec![self.home()]);
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if fs::read(&path)
                        .unwrap()
                        .windows(needle.len())
                        .any(|w| w == needle)
                    {
                        found.push(path);
                    }
                }
            }
            found
        }
    }
}
use support::*;

#[test]
fn a_text_reads_back_until_it_is_forgotten_and_is_then_gone() {
    let mut w = world();
    let words = format!("  {TEXT}\n\u{1f512} \"quoted\"\n");
    let stored = w.put(&words);
    let kept = w.put("another");
    assert_eq!(stored["privacy_class"], "local_only", "unclassified");
    w.restart(|_| {});
    let shown = ok(w.show(&stored));
    assert_eq!(shown["text"], words);
    for field in ["content_id", "deletion_unit_id", "privacy_class"] {
        assert_eq!(shown[field], stored[field], "{field}");
    }
    assert!(shown["created_by"].is_string() && shown["created_at"].is_i64());
    let class = json!({"text": "x", "privacy_class": "secret"});
    let secret = ok(w.write(command::CONTENT_PUT, class));
    assert_eq!(ok(w.show(&secret))["privacy_class"], "secret");
    w.clean();

    let key = w.wrapped_key(&stored);
    assert!(!w.holding(&key).is_empty(), "the search finds a live key");
    let done = ok(w.forget(&stored));
    assert_eq!(done["items"], 1);
    assert_eq!(done["erased"], true);
    assert_eq!(w.holding(&key), Vec::<PathBuf>::new());
    assert!(!w.blob(&stored).exists() && w.blob(&kept).exists());
    let gone = w.show(&stored);
    assert_eq!(code(&gone), "invalid_state");
    assert!(format!("{gone:?}").contains("was forgotten"), "{gone:?}");
    assert_eq!(code(&w.forget(&stored)), "invalid_state");
    w.restart(|_| {});
    assert_eq!(code(&w.show(&stored)), "invalid_state");
    assert_eq!(ok(w.show(&kept))["text"], "another");
    w.clean();
}

#[test]
fn no_text_or_hash_of_it_is_stored_anywhere() {
    let w = world();
    let stored = w.put(TEXT);
    ok(w.show(&stored));
    let hash = blake3::hash(TEXT.as_bytes()).to_hex().to_string();
    let request = json!({ "text": TEXT });
    let request_hash = rikuri_ledger::request_hash(command::CONTENT_PUT, &request);
    for needle in [TEXT, &hash, &request_hash] {
        let found = w.holding(needle.as_bytes());
        assert!(found.is_empty(), "{needle} is in {found:?}");
    }
    // the search finds what is there: an ID, in the database
    let id = stored["content_id"].as_str().unwrap();
    assert!(!w.holding(id.as_bytes()).is_empty());
}

#[test]
fn a_retry_gives_the_first_answer_and_another_text_under_its_key_is_a_conflict() {
    let w = world();
    let send = |text: &str, class: &str| {
        w.k().handle(
            &Request::new(
                command::CONTENT_PUT,
                json!({"text": text, "privacy_class": class}),
            )
            .with_idempotency_key("retry-key-01"),
        )
    };
    let first = ok(send(TEXT, "private"));
    let again = send(TEXT, "private");
    assert!(again.replayed && again.result.as_ref() == Some(&first));
    for (text, class) in [("other", "private"), (TEXT, "normal")] {
        assert_eq!(code(&send(text, class)), "idempotency_conflict");
    }
    let files = || fs::read_dir(kernel::blob_dir(&w.home())).unwrap().count();
    assert_eq!(files(), 1);

    // a damaged file cannot confirm a retry
    let blob = w.blob(&first);
    let bytes = fs::read(&blob).unwrap();
    fs::write(&blob, b"damaged").unwrap();
    assert_eq!(code(&send(TEXT, "private")), "storage_failure");
    fs::write(&blob, bytes).unwrap();

    // once forgotten there is nothing to compare, and nothing comes back
    let forget = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": first["deletion_unit_id"]}),
    )
    .with_idempotency_key("retry-key-02");
    let done = ok(w.k().handle(&forget));
    let late = send(TEXT, "private");
    assert!(late.replayed && late.result.as_ref() == Some(&first));
    assert_eq!(code(&w.show(&first)), "invalid_state");
    assert_eq!(files(), 0);
    let again = w.k().handle(&forget);
    assert!(again.replayed && again.result == Some(done));
    w.clean();
}

#[test]
fn requests_that_cannot_be_carried_out_change_nothing() {
    let w = world();
    let stored = w.put(TEXT);
    let task = ok(w.write(command::TASK_CREATE, json!({"title": "t"})));
    let concept = ok(w.write(command::CONCEPT_CREATE, json!({"label": "l"})));
    let unit_of = |table: &str| {
        w.k()
            .store()
            .read(|tx| -> Result<String, StorageError> {
                Ok(tx.query_row(
                    &format!("SELECT max(deletion_unit_id) FROM {table}"),
                    [],
                    |r| r.get(0),
                )?)
            })
            .unwrap()
    };
    assert!(task["task_id"].is_string() && concept["concept_id"].is_string());
    let events = || {
        ok(w.k()
            .handle(&Request::new(command::LEDGER_TAIL, json!({"limit": 1000}))))["events"]
            .as_array()
            .unwrap()
            .len()
    };
    let before = events();
    let unknown = DeletionUnitId::generate(&SystemIdSource::new()).unwrap();
    for (cmd, params, expected) in [
        (command::CONTENT_PUT, json!({"text": ""}), "invalid_request"),
        (command::CONTENT_PUT, json!({}), "invalid_request"),
        (
            command::CONTENT_PUT,
            json!({"text": "t", "deletion_unit_id": unknown}),
            "invalid_request",
        ),
        (
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": unknown}),
            "not_found",
        ),
        // a task's and a concept's units hold no content: forgetting them
        // here would leave the title and the label
        (
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": unit_of("objects")}),
            "not_found",
        ),
        (
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": unit_of("concept")}),
            "not_found",
        ),
        (
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": stored["content_id"]}),
            "invalid_request",
        ),
    ] {
        let r = w.write(cmd, params.clone());
        assert_eq!(code(&r), expected, "{cmd} {params}: {r:?}");
    }
    let no_key = Request::new(command::CONTENT_PUT, json!({"text": "t"}));
    assert_eq!(code(&w.k().handle(&no_key)), "invalid_request");
    let missing = json!({"content_id": "content_01ARZ3NDEKTSV4RRFFQ69G5FAV"});
    assert_eq!(code(&w.show(&missing)), "not_found");
    assert_eq!(events(), before);
    assert_eq!(ok(w.show(&stored))["text"], TEXT);
    w.clean();

    // before there is an owner, and before there is a space
    let dir = tempfile::tempdir().unwrap();
    let k = open_with(&dir.path().join("home"), Box::new(NoCrash));
    let put = Request::new(command::CONTENT_PUT, json!({"text": "t"}))
        .with_idempotency_key("early-key-1");
    assert_eq!(code(&k.handle(&put)), "not_initialized");
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    assert_eq!(code(&k.handle(&put)), "invalid_state");
}

/// Another person's content on the same node looks like none at all.
#[test]
fn another_owners_content_is_not_found() {
    let w = world();
    let stored = w.put(TEXT);
    // the same rows, owned by another space from here on
    w.sql(
        "DROP TRIGGER space_immutable;
         UPDATE space SET space_id = 'space_01ARZ3NDEKTSV4RRFFQ69G5FAV'",
    );
    assert_eq!(code(&w.show(&stored)), "not_found");
    assert_eq!(code(&w.forget(&stored)), "not_found");
}

#[test]
fn content_that_is_not_text_is_refused_not_mangled() {
    let w = world();
    let stored = w.put(TEXT);
    let store = w.k().store();
    let key = rikuri_content::master_key(&w.key_file(), store).unwrap();
    let content = rikuri_content::ContentStore::open(&kernel::blob_dir(&w.home()), key).unwrap();
    let id = store
        .write(|tx| -> Result<_, rikuri_content::ContentError> {
            let first: rikuri_domain::ContentId =
                serde_json::from_value(stored["content_id"].clone()).unwrap();
            let row = rikuri_content::item(tx, first)?.unwrap();
            let new = rikuri_content::NewContent {
                space_id: row.space_id,
                deletion_unit_id: row.deletion_unit_id,
                created_by: row.created_by,
                privacy_class: row.privacy_class,
            };
            content.put(tx, &SystemIdSource::new(), store.now(), &new, b"\xff\xfe")
        })
        .unwrap()
        .content_id;
    let r = w.show(&json!({ "content_id": id }));
    assert_eq!(code(&r), "invalid_state");
    assert!(format!("{r:?}").contains("is not text"), "{r:?}");
}

#[test]
fn a_key_problem_stops_content_only_and_says_why() {
    let mut w = world();
    let stored = w.put(TEXT);
    let good = fs::read(w.key_file()).unwrap();
    let write_key = |w: &World, bytes: &[u8], mode: u32| {
        fs::write(w.key_file(), bytes).unwrap();
        fs::set_permissions(w.key_file(), fs::Permissions::from_mode(mode)).unwrap();
    };
    type Break = Box<dyn Fn(&World)>;
    let other = good.clone();
    let shared = good.clone();
    let cases: Vec<(Break, &str)> = vec![
        (
            Box::new(|w| fs::remove_file(w.key_file()).unwrap()),
            "is missing",
        ),
        (
            Box::new(move |w| {
                let mut b = other.clone();
                b[30] = if b[30] == b'0' { b'1' } else { b'0' };
                write_key(w, &b, 0o600);
            }),
            "not the master key",
        ),
        (
            Box::new(move |w| write_key(w, b"nonsense", 0o600)),
            "does not hold a Rikuri master key",
        ),
        (Box::new(move |w| write_key(w, &shared, 0o644)), "chmod 600"),
        (
            Box::new(|w| {
                let dir = kernel::blob_dir(&w.home());
                fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
            }),
            "chmod 700",
        ),
    ];
    for (damage, reason) in cases {
        w.restart(|w| damage(w));
        let problem = w.k().content_problem().unwrap();
        assert!(problem.contains(reason), "{reason}: {problem}");
        let health = w.health("content");
        assert_eq!(health["state"], "critical", "{health}");
        assert!(
            health["detail"].as_str().unwrap().contains(reason),
            "{health}"
        );
        for r in [
            w.show(&stored),
            w.forget(&stored),
            w.write(command::CONTENT_PUT, json!({"text": "t"})),
        ] {
            assert_eq!(code(&r), "storage_failure", "{reason}: {r:?}");
            assert!(format!("{r:?}").contains(reason), "{r:?}");
        }
        // the rest of Rikuri works, and is not blamed
        ok(w.write(command::TASK_CREATE, json!({"title": "t"})));
        assert_eq!(w.health("store")["state"], "healthy", "{reason}");
        assert!(w.k().quarantined().is_none());
        let key = good.clone();
        w.restart(|w| {
            let dir = kernel::blob_dir(&w.home());
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
            write_key(w, &key, 0o600);
        });
        assert_eq!(w.k().content_problem(), None);
        assert_eq!(ok(w.show(&stored))["text"], TEXT);
        w.clean();
    }
}

type Damage<'a> = Box<dyn Fn() + 'a>;

/// The same problems, arising while the daemon runs: it still holds the good
/// key, so nothing is lost yet, but whatever it stored now would be lost at
/// the next start. New content stops and health says why at once; what is
/// stored can still be read out, and forgotten.
#[test]
fn a_key_problem_that_arises_while_running_is_noticed_before_anything_is_lost() {
    let w = world();
    let stored = w.put(TEXT);
    let good = fs::read(w.key_file()).unwrap();
    let keys = w.key_file().parent().unwrap().to_path_buf();
    let blobs = kernel::blob_dir(&w.home());
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let mut other = good.clone();
    other[30] = if other[30] == b'0' { b'1' } else { b'0' };
    let cases: Vec<(Damage<'_>, &str)> = vec![
        (
            Box::new(|| fs::remove_file(w.key_file()).unwrap()),
            "is missing",
        ),
        (
            Box::new(|| fs::remove_dir_all(&keys).unwrap()),
            "is missing",
        ),
        (
            Box::new(|| fs::write(w.key_file(), b"nonsense").unwrap()),
            "does not hold a Rikuri master key",
        ),
        (
            Box::new(|| fs::write(w.key_file(), &other).unwrap()),
            "not the key in use",
        ),
        (Box::new(|| mode(&w.key_file(), 0o644)), "chmod 600"),
        (Box::new(|| mode(&keys, 0o755)), "chmod 700"),
        (Box::new(|| mode(&blobs, 0o755)), "chmod 700"),
    ];
    for (damage, reason) in cases {
        damage();
        let health = w.health("content");
        assert_eq!(health["state"], "critical", "{reason}: {health}");
        assert!(
            health["detail"].as_str().unwrap().contains(reason),
            "{reason}: {health}"
        );
        let r = w.write(command::CONTENT_PUT, json!({"text": "t"}));
        assert_eq!(code(&r), "storage_failure", "{reason}: {r:?}");
        assert!(format!("{r:?}").contains(reason), "{r:?}");
        assert_eq!(ok(w.show(&stored))["text"], TEXT, "{reason}");
        ok(w.write(command::TASK_CREATE, json!({"title": "t"})));
        assert_eq!(w.health("store")["state"], "healthy", "{reason}");

        // put right, it works again without a restart
        fs::create_dir_all(&keys).unwrap();
        mode(&keys, 0o700);
        mode(&blobs, 0o700);
        fs::write(w.key_file(), &good).unwrap();
        mode(&w.key_file(), 0o600);
        w.put("after");
        w.clean();
    }
    fs::remove_file(w.key_file()).unwrap();
    assert_eq!(ok(w.forget(&stored))["erased"], true);
    assert!(!w.key_file().exists(), "a key file was made");
}

#[test]
fn a_lost_file_is_critical_and_an_unreferenced_one_is_only_reported() {
    let w = world();
    let stored = w.put(TEXT);
    fs::write(kernel::blob_dir(&w.home()).join("stray"), b"x").unwrap();
    let health = w.health("content");
    assert_eq!(health["state"], "healthy");
    assert_eq!(
        health["detail"],
        "1 stored item(s); 1 unreferenced file(s); no spare key was ever saved (rikurid key save FILE)"
    );
    assert_eq!(health["work_completed"], 1);
    fs::remove_file(w.blob(&stored)).unwrap();
    w.health("content");
    let health = w.health("content");
    assert_eq!(health["state"], "critical", "{health}");
    assert_eq!(health["consecutive_failures"], 2);
    assert!(health["last_success"].is_i64(), "{health}");
    let detail = health["detail"].as_str().unwrap();
    assert!(detail.contains(stored["content_id"].as_str().unwrap()));
    assert!(w.k().quarantined().is_none(), "history still agrees");
}

/// What a forget could not erase is reported, stays unreadable, and is
/// erased by the next forget, retry or start.
#[test]
fn an_unfinished_erase_is_reported_and_finished_later() {
    let mut w = world();
    let (a, b, c) = (w.put("a"), w.put("b"), w.put("c"));
    // a directory where the file was cannot be removed as a file
    let block = |w: &World, v: &Value| {
        fs::remove_file(w.blob(v)).unwrap();
        fs::create_dir(w.blob(v)).unwrap();
    };
    let unblock = |w: &World, v: &Value| fs::remove_dir(w.blob(v)).unwrap();
    block(&w, &a);
    let forget_a = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": a["deletion_unit_id"]}),
    )
    .with_idempotency_key("forget-a-key");
    let done = ok(w.k().handle(&forget_a));
    assert_eq!(done["erased"], false, "{done}");
    assert_eq!(code(&w.show(&a)), "invalid_state");
    let health = w.health("content");
    assert_eq!(health["state"], "degraded", "{health}");
    let detail = health["detail"].as_str().unwrap();
    assert!(
        detail.contains("1 forgotten unit(s)") && detail.contains("content storage failed"),
        "{detail}"
    );
    // a retry of the same forget tries again
    unblock(&w, &a);
    let again = w.k().handle(&forget_a);
    assert!(again.replayed);
    assert_eq!(ok(again)["erased"], true);
    w.clean();
    // the next forget does
    block(&w, &b);
    assert_eq!(ok(w.forget(&b))["erased"], false);
    unblock(&w, &b);
    assert_eq!(ok(w.forget(&c))["erased"], true);
    w.clean();
    // and so does a start
    let d = w.put("d");
    block(&w, &d);
    assert_eq!(ok(w.forget(&d))["erased"], false);
    w.restart(|w| unblock(w, &d));
    w.clean();
}

/// One crash at each point of each write, then a restart and the retry.
#[test]
fn every_crash_point_of_every_write_recovers_with_one_effect() {
    for &point in CrashPoint::ALL {
        for forgetting in [false, true] {
            let at = format!("{point}, forgetting: {forgetting}");
            let committed = matches!(point, CrashPoint::AfterCommit | CrashPoint::BeforeResponse);
            let mut w = world();
            let crash = CrashInjector::new();
            w.k = None;
            w.k = Some(open_with(&w.home(), Box::new(crash.clone())));
            let stored = w.put(TEXT);
            let req = if forgetting {
                Request::new(
                    command::CONTENT_FORGET,
                    json!({"deletion_unit_id": stored["deletion_unit_id"]}),
                )
            } else {
                Request::new(command::CONTENT_PUT, json!({"text": "second"}))
            }
            .with_idempotency_key("crash-key-01");
            let key = w.wrapped_key(&stored);
            crash.arm(Some(point));
            assert_eq!(code(&w.k().handle(&req)), "daemon_unavailable", "{at}");
            w.restart(|_| {});
            w.clean();
            let gone = forgetting && committed;
            assert_eq!(code(&w.show(&stored)) == "ok", !gone, "{at}");
            assert_eq!(w.blob(&stored).exists(), !gone, "{at}");
            assert_eq!(w.holding(&key).is_empty(), gone, "{at}");
            let retried = w.k().handle(&req);
            assert_eq!(retried.replayed, committed, "{at}");
            let result = ok(retried);
            if forgetting {
                assert_eq!(result["erased"], true, "{at}");
                assert_eq!(w.holding(&key), Vec::<PathBuf>::new(), "{at}");
            } else {
                assert_eq!(ok(w.show(&result))["text"], "second", "{at}");
                let n = w.health("content")["work_completed"].clone();
                assert_eq!(n, 2, "{at}: one effect");
            }
            w.clean();
        }
    }
}

/// While writes are refused, nothing is erased either; a committed answer
/// is still given, and another text under its key is still a conflict.
#[test]
fn quarantine_stops_content_writes_and_erasing() {
    let mut w = world();
    let send = |w: &World, text: &str| {
        w.k().handle(
            &Request::new(command::CONTENT_PUT, json!({"text": text}))
                .with_idempotency_key("quarantine-1"),
        )
    };
    let stored = ok(send(&w, TEXT));
    let b = w.put("b");
    w.sql("UPDATE content_unit SET forgotten_at_ms = 5 WHERE rowid = 2");
    w.restart(|_| {});
    assert!(w.k().quarantined().is_some());
    assert!(w.blob(&b).exists(), "erased while quarantined");
    assert_eq!(code(&w.forget(&stored)), "quarantined");
    let again = send(&w, TEXT);
    assert!(again.replayed && again.result == Some(stored.clone()));
    assert_eq!(code(&send(&w, "other")), "idempotency_conflict");
    assert_eq!(ok(w.show(&stored))["text"], TEXT);
}

#[test]
fn the_replay_finds_every_kind_of_drift() {
    const TRIGGERS: &str = "DROP TRIGGER content_item_erase_only;
        DROP TRIGGER content_unit_forward_only; DROP TRIGGER content_unit_key_erase_only;
        DROP TRIGGER content_item_no_delete; DROP TRIGGER content_unit_no_delete;";
    let actor = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let space = "space_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let other = |prefix: &str| format!("{prefix}_01ARZ3NDEKTSV4RRFFQ69G5FAV");
    // rowid 1 is live, rowid 2 forgotten
    for (sql, reason) in [
        ("UPDATE content_item SET created_at_ms = 7 WHERE rowid = 1".to_owned(), "in: created_at"),
        (format!("UPDATE content_item SET created_by = '{actor}' WHERE rowid = 1"), "in: created_by"),
        ("UPDATE content_item SET privacy_class = 'normal' WHERE rowid = 1".into(), "in: privacy_class"),
        (format!("UPDATE content_item SET space_id = '{space}' WHERE rowid = 1"), "in: space_id"),
        (
            "UPDATE content_item SET deletion_unit_id =
                (SELECT deletion_unit_id FROM content_unit WHERE rowid = 2) WHERE rowid = 1"
                .into(),
            "in: deletion_unit_id",
        ),
        (
            "UPDATE content_item SET format = NULL, nonce = NULL, ciphertext_hash = NULL WHERE rowid = 1"
                .into(),
            "in: erased",
        ),
        ("UPDATE content_unit SET created_at_ms = 7 WHERE rowid = 1".into(), "in: created_at"),
        (format!("UPDATE content_unit SET space_id = '{space}' WHERE rowid = 1"), "in: space_id"),
        ("UPDATE content_unit_key SET sealed = zeroblob(72) WHERE slot = 1".into(), "in: has_key"),
        ("UPDATE content_unit_key SET sealed = randomblob(72) WHERE slot = 2".into(), "in: has_key"),
        ("UPDATE content_unit SET forgotten_at_ms = 7 WHERE rowid = 1".into(), "in: forgotten_at"),
        (
            "UPDATE content_unit SET forgotten_at_ms = NULL, purged_at_ms = NULL WHERE rowid = 2"
                .into(),
            "in: forgotten_at",
        ),
        ("DELETE FROM content_item WHERE rowid = 1".into(), "which does not exist"),
        (
            "PRAGMA defer_foreign_keys = ON; DELETE FROM content_item WHERE rowid = 2;
             DELETE FROM content_unit WHERE rowid = 2"
                .into(),
            "which does not exist",
        ),
        (
            format!(
                "INSERT INTO content_unit (deletion_unit_id, space_id, created_at_ms, forgotten_at_ms)
                 VALUES ('{}', '{space}', 1, 1)",
                other("dunit")
            ),
            "exists but the ledger never created it",
        ),
        ("UPDATE content_unit SET space_id = 'x' WHERE rowid = 1".into(), "could not run"),
    ] {
        let mut w = world();
        w.put("live");
        let gone = w.put("gone");
        ok(w.forget(&gone));
        w.clean();
        w.sql(&format!("{TRIGGERS} {sql}"));
        let problems = w.k().check_consistency().problems;
        assert!(
            problems.iter().any(|p| p.contains(reason)),
            "{sql}: expected {reason:?} in {problems:?}"
        );
        w.restart(|_| {});
        assert!(w.k().quarantined().is_some(), "{sql}");
    }
}

#[test]
fn the_replay_finds_events_that_cannot_have_happened() {
    const GHOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let pair = |content: &str, unit: &str| {
        format!("(SELECT json_array({content}, {unit}) FROM content_item WHERE rowid = 1)")
    };
    let unit = |row: u8| {
        format!("(SELECT json_array(deletion_unit_id) FROM content_unit WHERE rowid = {row})")
    };
    let (new_content, new_unit) = (format!("'content_{GHOST}'"), format!("'dunit_{GHOST}'"));
    let about = format!(r#"{{"space_id":"space_{GHOST}","privacy_class":"normal"}}"#);
    let no_class = format!(r#"{{"space_id":"space_{GHOST}"}}"#);
    for (kind, subjects, metadata) in [
        // stored twice, in a unit that has content, or without what it needs
        ("content.stored", pair("content_id", &new_unit), &about),
        (
            "content.stored",
            pair(&new_content, "deletion_unit_id"),
            &about,
        ),
        ("content.stored", pair(&new_content, &new_unit), &no_class),
        ("content.stored", unit(1), &about),
        // forgotten twice, unknown, or with another count
        ("content.forgotten", unit(2), &r#"{"items":1}"#.to_owned()),
        ("content.forgotten", unit(1), &r#"{"items":2}"#.to_owned()),
        (
            "content.forgotten",
            format!("json_array({new_unit})"),
            &r#"{"items":0}"#.to_owned(),
        ),
        ("content.changed", unit(1), &"{}".to_owned()),
    ] {
        let w = world();
        w.put("live");
        let gone = w.put("gone");
        ok(w.forget(&gone));
        w.sql(&format!(
            "INSERT INTO events (event_id, schema_version, recorded_at_ms, event_type, status,
                 actor_id, subject_ids, input_refs, result_refs, metadata)
             SELECT 'evt_{GHOST}', 1, 1, '{kind}', 'succeeded', actor_id,
                 {subjects}, '[]', '[]', '{metadata}' FROM events WHERE seq = 1"
        ));
        let problems = w.k().check_consistency().problems;
        assert!(
            problems.iter().any(|p| p.contains("does not follow")),
            "{kind} {subjects} {metadata}: {problems:?}"
        );
    }
}

/// A home from before this change opens, gets its key and tables, keeps
/// what it had and can store content.
#[test]
fn an_older_home_gains_content_and_stays_healthy() {
    let mut w = world();
    ok(w.write(command::TASK_CREATE, json!({"title": "t"})));
    w.sql(
        "DROP TABLE content_item; DROP TABLE content_unit; DROP TABLE content_unit_key;
         DROP TABLE content_space_key;
         DELETE FROM schema_migrations WHERE component = 'content';",
    );
    w.restart(|w| {
        fs::remove_dir_all(w.home().join("content")).unwrap();
        fs::remove_dir_all(w.home().join("keys")).unwrap();
    });
    let state = ok(w.k().handle(&Request::new(command::STATE_SHOW, json!({}))));
    assert_eq!(state["schema"]["content"], 1, "{state}");
    assert_eq!(state["tasks"][0]["title"], "t");
    let stored = w.put(TEXT);
    assert_eq!(ok(w.show(&stored))["text"], TEXT);
    w.clean();
}
