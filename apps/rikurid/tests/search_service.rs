//! Full-text search through the kernel (Stage Plan S01.07): what an answer
//! holds and what is refused, that searching writes nothing, that a forget
//! takes effect at once, and what health says.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, Response, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikuri_storage::StorageError;
use rikurid::crash::NoCrash;
use rikurid::{Idempotency, Kernel, KernelConfig, kernel};
use serde_json::{Value, json};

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

    pub fn ok(r: Response) -> Value {
        assert!(r.error.is_none(), "refused: {r:?}");
        r.result.unwrap_or(Value::Null)
    }

    pub fn code(r: &Response) -> &'static str {
        r.error.as_ref().map_or("ok", |e| e.code.as_str())
    }

    pub struct World {
        pub dir: tempfile::TempDir,
        pub k: Option<Kernel>,
        n: std::cell::Cell<u32>,
    }

    /// An initialized home with the owner's space.
    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let w = World {
            k: Some(open(&dir.path().join("home"))),
            dir,
            n: 0.into(),
        };
        ok(w.read(command::SYSTEM_INIT, json!({})));
        ok(w.write(command::SPACE_CREATE, json!({"name": "Personal"})));
        w
    }

    impl World {
        pub fn home(&self) -> PathBuf {
            self.dir.path().join("home")
        }
        pub fn k(&self) -> &Kernel {
            self.k.as_ref().unwrap()
        }
        pub fn restart(&mut self, change: impl FnOnce(&World)) {
            self.k = None;
            change(self);
            self.k = Some(open(&self.home()));
        }
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("search-{:06}", self.n.get());
            self.k()
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn read(&self, cmd: &str, params: Value) -> Response {
            self.k().handle(&Request::new(cmd, params))
        }
        pub fn search(&self, q: &str) -> Value {
            ok(self.read(command::SEARCH_RUN, json!({"query": q})))
        }
        pub fn hits(&self, q: &str) -> Vec<Value> {
            self.search(q)["hits"].as_array().unwrap().clone()
        }
        pub fn note(&self, title: &str, text: &str) -> Value {
            ok(self.write(
                command::SOURCE_CAPTURE,
                json!({"kind": "markdown_note", "title": title, "text": text}),
            ))
        }
        /// A chat with one question.
        pub fn chat(&self, title: &str, text: &str) -> (Value, Value) {
            let c = ok(self.write(
                command::SOURCE_CAPTURE,
                json!({"kind": "chatgpt_conversation", "title": title, "text": "{}"}),
            ));
            let m = ok(self.write(
                command::MESSAGE_ADD,
                json!({"conversation_id": c["conversation_id"], "role": "user",
                       "source_version_id": c["source_version_id"], "text": text}),
            ));
            (c, m)
        }
        pub fn component(&self, name: &str) -> Value {
            let h = ok(self.read(command::SYSTEM_HEALTH, json!({})));
            let all = h["components"].as_array().unwrap().clone();
            all.into_iter().find(|c| c["component"] == name).unwrap()
        }
        /// Every byte under the home, by file.
        pub fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
            let (mut found, mut dirs) = (vec![], vec![self.home()]);
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    match path.is_dir() {
                        true => dirs.push(path),
                        false => found.push((path.clone(), fs::read(&path).unwrap())),
                    }
                }
            }
            found.sort();
            found
        }
    }
}
use support::*;

#[test]
fn an_answer_says_what_was_found_where_and_from_whom() {
    let w = world();
    let (chat, message) = w.chat("Moving house", "Where is the zeppelin poster?");
    let note = w.note("Attic", "Boxes.\nThe zeppelin poster is in the attic.");
    let put = ok(w.write(command::CONTENT_PUT, json!({"text": "zeppelin: 1234"})));
    let concept = ok(w.write(
        command::CONCEPT_CREATE,
        json!({"label": "Zeppelin", "language": "en"}),
    ));
    let claim = ok(w.write(
        command::CLAIM_CREATE,
        json!({"text": "A zeppelin is not a balloon", "claim_type": "fact",
               "subjects": [concept["concept_id"]]}),
    ));
    let hits = w.hits("zeppelin");
    let of = |kind: &str| {
        let mut of = hits.iter().filter(|h| h["kind"] == kind);
        let hit = of.next().unwrap_or_else(|| panic!("no {kind} in {hits:?}"));
        assert!(of.next().is_none());
        hit
    };
    assert_eq!(hits.len(), 5);
    let m = of("message");
    assert_eq!(m["id"], message["message_id"]);
    assert_eq!(m["conversation_id"], chat["conversation_id"]);
    assert_eq!(m["title"], "Moving house");
    assert_eq!(
        m["passage"],
        json!({"text": "Where is the zeppelin poster?", "start": 0, "end": 29})
    );
    assert_eq!(m["provenance"]["origin"], "user_authored");
    assert_eq!(m["provenance"]["source_id"], chat["source_id"]);
    let n = of("note");
    assert_eq!(n["id"], note["source_version_id"]);
    assert_eq!(n["title"], "Attic");
    assert_eq!(n["provenance"]["origin"], "imported");
    let c = of("content");
    assert_eq!(c["id"], put["content_id"]);
    assert_eq!(c["deletion_unit_id"], put["deletion_unit_id"]);
    assert_eq!(of("concept")["id"], concept["concept_id"]);
    assert_eq!(of("claim")["id"], claim["claim_id"]);
    for h in &hits {
        assert_eq!(h["provenance"]["instruction_authority"], "none", "{h}");
    }
    // the way back to the original, through a span of the passage
    let span = ok(w.write(
        command::SPAN_CREATE,
        json!({"of": n["id"], "start": n["passage"]["start"], "end": n["passage"]["end"]}),
    ));
    let opened = ok(w.read(
        command::SPAN_SHOW,
        json!({"source_span_id": span["source_span_id"]}),
    ));
    assert_eq!(opened["text"], n["passage"]["text"]);
    assert_eq!(w.hits("attic")[0]["kind"], "title");
}

/// Whichever label of a result a caller reads, it is the strictest one of
/// all the names shown, also after a merge.
#[test]
fn a_result_has_one_privacy_label() {
    let w = world();
    let label = |q: &str| {
        let hits = w.hits(q);
        assert_eq!(hits.len(), 1, "{hits:?}");
        let of = &hits[0];
        assert_eq!(of["privacy_class"], of["provenance"]["privacy_class"]);
        of["privacy_class"].as_str().unwrap().to_owned()
    };
    for class in ["private", "local_only", "secret"] {
        let concept = |name: String, class: &str| {
            let new = json!({"label": name, "language": "en", "privacy_class": class});
            ok(w.write(command::CONCEPT_CREATE, new))["concept_id"].clone()
        };
        let (kept, open) = (format!("nightjar {class}"), format!("office {class}"));
        let (a, b) = (
            concept(kept.clone(), class),
            concept(open.clone(), "normal"),
        );
        for (from, into) in [(&a, &b), (&b, &a)] {
            let merge = json!({"from": from, "into": into});
            ok(w.write(command::CONCEPT_MERGE, merge));
            assert_eq!((label(&kept), label(&open)), (class.into(), class.into()));
            let apart = json!({"concept_id": from});
            ok(w.write(command::CONCEPT_UNMERGE, apart));
            assert_eq!(
                (label(&kept), label(&open)),
                (class.into(), "normal".into())
            );
        }
    }
    // every other kind carries the label as well
    w.note("harbour", "harbour");
    w.chat("harbour", "harbour");
    ok(w.write(command::CONTENT_PUT, json!({"text": "harbour"})));
    ok(w.write(command::IDEA_CAPTURE, json!({"text": "harbour"})));
    let file = PayloadFile {
        path: "harbour.png".into(),
        bytes: b"b",
    };
    let sent = payload::join(&[file]).unwrap();
    let mut req = Request::new(command::ARTIFACT_SAVE, json!({}));
    req.payload_bytes = Some(sent.len().try_into().unwrap());
    let req = req.with_idempotency_key("search-artifact");
    ok(w.k().handle_with(&req, &sent));
    let hits = w.hits("harbour");
    assert_eq!(hits.len(), 7);
    for h in hits {
        assert!(h["privacy_class"].is_string(), "{h}");
        assert_eq!(h["privacy_class"], h["provenance"]["privacy_class"]);
    }
}

#[test]
fn a_bad_request_is_refused_and_says_nothing_about_health() {
    let w = world();
    for p in [
        json!({}),
        json!({"query": ""}),
        json!({"query": "?!"}),
        json!({"query": "x".repeat(201)}),
        json!({"query": "x", "limit": 0}),
        json!({"query": "x", "limit": 201}),
        json!({"query": "x", "space_id": "all"}),
    ] {
        let r = w.read(command::SEARCH_RUN, p.clone());
        assert_eq!(code(&r), "invalid_request", "{p}");
    }
    let keyed = w.write(command::SEARCH_RUN, json!({"query": "x"}));
    assert_eq!(code(&keyed), "invalid_request");
    let h = w.component("search");
    assert_eq!(h["state"], "healthy");
    assert_eq!(h["last_attempt"], Value::Null);
    let dir = tempfile::tempdir().unwrap();
    let empty = open(dir.path());
    let r = empty.handle(&Request::new(command::SEARCH_RUN, json!({"query": "x"})));
    assert_eq!(code(&r), "not_initialized");
}

/// The index is made from encrypted text, so none of it reaches the disk,
/// and neither does what was searched for.
#[test]
fn searching_changes_no_file() {
    let w = world();
    w.note("Attic", "the zeppelin poster");
    let before = w.files();
    assert_eq!(w.hits("zeppelin poster").len(), 1);
    assert!(w.hits("quixotic").is_empty());
    let after = w.files();
    let names = |f: &[(PathBuf, Vec<u8>)]| f.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&before), names(&after));
    for (path, bytes) in &after {
        for word in ["zeppelin", "quixotic"] {
            let found = bytes.windows(word.len()).any(|b| b == word.as_bytes());
            assert!(!found, "{word} in {}", path.display());
        }
    }
    let db = |f: &[(PathBuf, Vec<u8>)]| {
        f.iter()
            .filter(|f| f.0.extension().is_none_or(|e| e != "db-shm"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(db(&before) == db(&after), "a search wrote to the store");
}

/// T01.09, the search part.
#[test]
fn a_forgotten_text_is_out_of_the_index_before_the_answer() {
    let mut w = world();
    let secret = w.note("Attic", "the zeppelin poster");
    let (chat, _) = w.chat("Zeppelin", "zeppelin");
    w.note("Cellar", "a zeppelin model");
    assert_eq!(w.hits("zeppelin").len(), 4);
    // two notes with titles, a chat's title and message
    assert_eq!(w.component("search")["work_completed"], 6);
    for source in [&secret, &chat] {
        let unit = json!({"deletion_unit_id": source["deletion_unit_id"]});
        assert_eq!(ok(w.write(command::CONTENT_FORGET, unit))["erased"], true);
    }
    let left = |w: &World| {
        let titles: Vec<Value> = w
            .hits("zeppelin")
            .iter()
            .map(|h| h["title"].clone())
            .collect();
        assert_eq!(titles, ["Cellar"]);
        assert!(w.hits("poster").is_empty() && w.hits("attic").is_empty());
    };
    left(&w);
    assert_eq!(w.component("search")["work_completed"], 2);
    w.restart(|_| {});
    left(&w);
}

/// A merged concept's names are in the entry of the one it was merged into.
#[test]
fn a_forgotten_concept_is_out_of_the_index_before_the_answer() {
    let mut w = world();
    let concept = |label: &str| {
        let made = w.write(command::CONCEPT_CREATE, json!({"label": label}));
        ok(made)["concept_id"].clone()
    };
    let (old, new) = (concept("Zeppelin"), concept("Airship"));
    let claim = json!({"text": "A zeppelin is slow.", "claim_type": "fact", "subjects": [old]});
    ok(w.write(command::CLAIM_CREATE, claim));
    ok(w.write(command::CONCEPT_MERGE, json!({"from": old, "into": new})));
    assert_eq!(w.hits("zeppelin").len(), 2);
    ok(w.write(command::CONCEPT_FORGET, json!({"concept_id": old})));
    assert_eq!(w.hits("zeppelin"), Vec::<Value>::new());
    assert_eq!(w.hits("airship").len(), 1);
    w.restart(|_| {});
    assert_eq!(w.hits("zeppelin"), Vec::<Value>::new());
}

#[test]
fn health_tells_what_search_could_not_read() {
    let mut w = world();
    let unused = w.component("search");
    assert!(unused["detail"].as_str().unwrap().contains("not used"));
    let note = w.note("Attic", "the zeppelin poster");
    w.note("Cellar", "a zeppelin model");
    assert_eq!(w.search("zeppelin")["unreadable"], 0);
    let good = w.component("search");
    assert_eq!(
        (&good["state"], &good["work_completed"]),
        (&json!("healthy"), &json!(4))
    );
    assert!(good["last_success"].is_number());

    let shown = ok(w.read(
        command::SOURCE_SHOW,
        json!({"source_id": note["source_id"]}),
    ));
    let id = shown["versions"][0]["content_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let file = fs::read_dir(kernel::blob_dir(&w.home()))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains(&id))
        .unwrap();
    let whole = fs::read(&file).unwrap();
    w.restart(|_| fs::write(&file, "nonsense").unwrap());
    let partly = w.search("zeppelin");
    assert_eq!(partly["unreadable"], 1);
    assert_eq!(partly["hits"].as_array().unwrap().len(), 1);
    let h = w.component("search");
    assert_eq!(h["state"], "degraded");
    assert!(
        h["detail"]
            .as_str()
            .unwrap()
            .contains("1 stored text(s) cannot be read")
    );
    assert_eq!(w.component("store")["state"], "healthy");
    fs::write(&file, whole).unwrap();
    assert_eq!(w.hits("zeppelin").len(), 2);
    assert_eq!(w.component("search")["state"], "healthy");
}

#[test]
fn without_the_key_search_says_so() {
    let mut w = world();
    w.note("Attic", "the zeppelin poster");
    let key = kernel::master_key_path(&w.home());
    w.restart(|_| fs::rename(&key, key.with_extension("away")).unwrap());
    let r = w.read(command::SEARCH_RUN, json!({"query": "zeppelin"}));
    assert_eq!(code(&r), "storage_failure");
    let h = w.component("search");
    assert_eq!(h["state"], "degraded");
    assert!(h["detail"].as_str().unwrap().contains("unavailable"), "{h}");
    assert_eq!(h["last_success"], Value::Null);
}

/// Refusing writes does not stop what only reads.
#[test]
fn a_quarantined_daemon_still_searches() {
    let mut w = world();
    w.note("Attic", "the zeppelin poster");
    w.k()
        .store()
        .write(|tx| -> Result<(), StorageError> {
            tx.execute_batch(
                "INSERT INTO concept (concept_id, space_id, label, language, status, created_by,
                     created_at_ms, privacy_class)
                 SELECT 'concept_01ARZ3NDEKTSV4RRFFQ69G5FAV', space_id, 'zeppelin', 'en', 'accepted',
                        owner_actor_id, 1, 'normal' FROM space",
            )?;
            Ok(())
        })
        .unwrap();
    w.restart(|_| {});
    let refused = w.write(command::CONTENT_PUT, json!({"text": "x"}));
    assert_eq!(code(&refused), "quarantined");
    assert_eq!(w.hits("zeppelin").len(), 2);
}
