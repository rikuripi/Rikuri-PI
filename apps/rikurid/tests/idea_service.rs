//! Ideas through the kernel (Stage Plan S01.02, PRD IDEA-001 to 003): that an
//! idea keeps the owner's exact words and nothing else has to be given, how
//! far it has come, that forgetting it leaves no word of it, that crashes and
//! retries give one effect, and that the replay finds ideas and events that
//! disagree.
#![cfg(unix)]

use std::fs;
use std::path::PathBuf;

use rikuri_api::{Request, Response, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikuri_storage::StorageError;
use rikuri_testkit::CrashInjector;
use rikurid::crash::{CrashHook, CrashPoint, NoCrash};
use rikurid::{Idempotency, Kernel, KernelConfig, kernel};
use serde_json::{Value, json};

const TEXT: &str = "a kite that charges the garden lamps";
const GHOST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const STATES: [&str; 7] = [
    "captured",
    "exploring",
    "promising",
    "adopted",
    "implemented",
    "rejected",
    "superseded",
];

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
            let key = format!("ideas-{:06}", self.n.get());
            self.k()
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn read(&self, cmd: &str, params: Value) -> Response {
            self.k().handle(&Request::new(cmd, params))
        }
        pub fn capture(&self, text: &str) -> Value {
            ok(self.write(command::IDEA_CAPTURE, json!({"text": text})))
        }
        pub fn mark(&self, idea: &Value, state: &str) -> Response {
            let params = json!({"idea_id": idea["idea_id"], "state": state});
            self.write(command::IDEA_MARK, params)
        }
        pub fn show(&self, idea: &Value) -> Value {
            ok(self.read(command::IDEA_SHOW, json!({"idea_id": idea["idea_id"]})))
        }
        pub fn list(&self, params: Value) -> Vec<Value> {
            let all = ok(self.read(command::IDEA_LIST, params));
            all["ideas"].as_array().unwrap().clone()
        }
        pub fn forget(&self, idea: &Value) -> Value {
            let unit = json!({"deletion_unit_id": idea["deletion_unit_id"]});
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
        pub fn holding(&self, needle: &str) -> Vec<PathBuf> {
            let (mut found, mut dirs) = (vec![], vec![self.home()]);
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        dirs.push(path);
                        continue;
                    }
                    let bytes = fs::read(&path).unwrap();
                    if bytes.windows(needle.len()).any(|w| w == needle.as_bytes()) {
                        found.push(path);
                    }
                }
            }
            found
        }
    }

    pub fn ids(ideas: &[Value]) -> Vec<Value> {
        ideas.iter().map(|i| i["id"].clone()).collect()
    }
}
use support::*;

/// IDEA-001, 002: the words are all it takes, and they come back as given.
#[test]
fn an_idea_keeps_the_owners_words() {
    let mut w = world();
    let words = format!("\n  {TEXT}\t\u{1f512}\n\nor a \"wind sock\"\n");
    let made = w.capture(&words);
    assert_eq!(made["state"], "captured");
    assert_eq!(made["privacy_class"], "local_only", "unclassified");
    w.restart(Box::new(NoCrash));
    let shown = w.show(&made);
    assert_eq!(shown["text"], words);
    assert_eq!(shown["id"], made["idea_id"]);
    for field in ["content_id", "deletion_unit_id", "privacy_class", "state"] {
        assert_eq!(shown[field], made[field], "{field}");
    }
    assert_eq!(shown["forgotten_at"], Value::Null);
    // the owner's words, and still no instruction to anybody
    let from = &shown["provenance"];
    assert_eq!(from["origin"], "user_authored");
    assert_eq!(from["instruction_authority"], "none");
    assert_eq!(from["privacy_class"], "local_only");
    let secret = json!({"text": "x", "privacy_class": "secret"});
    let secret = ok(w.write(command::IDEA_CAPTURE, secret));
    assert_eq!(w.show(&secret)["provenance"]["privacy_class"], "secret");
    w.clean();
}

/// IDEA-003: an idea has a state of its own. Any may follow any other,
/// none makes a claim or a decision of it, and its words stay.
#[test]
fn an_idea_is_marked_and_stays_an_idea() {
    let w = world();
    let idea = w.capture(TEXT);
    let mut was = "captured";
    for to in STATES
        .into_iter()
        .skip(1)
        .chain(STATES.into_iter().rev().skip(1))
    {
        let marked = ok(w.mark(&idea, to));
        assert_eq!(
            (&marked["from"], &marked["state"]),
            (&json!(was), &json!(to))
        );
        let shown = w.show(&idea);
        assert_eq!(
            (&shown["state"], &shown["text"]),
            (&json!(to), &json!(TEXT))
        );
        was = to;
    }
    let same = w.mark(&idea, was);
    assert_eq!(code(&same), "invalid_state", "{same:?}");
    let claims = ok(w.read(command::CLAIM_LIST, json!({})));
    assert_eq!(claims["claims"], json!([]));
    w.clean();
}

#[test]
fn ideas_are_listed_by_how_they_begin() {
    let w = world();
    let long = format!(
        "\n \t\n  {}\u{e9}{}\nsecond line",
        "a".repeat(119),
        "b".repeat(9)
    );
    let made: Vec<Value> = ["one", &long, "three", "four"].map(|t| w.capture(t)).into();
    ok(w.mark(&made[2], "exploring"));
    let all = w.list(json!({}));
    let expected: Vec<_> = made.iter().map(|m| m["idea_id"].clone()).collect();
    assert_eq!(ids(&all), expected);
    assert_eq!(all[0]["begins"], "one");
    assert_eq!(all[1]["begins"], format!("{}\u{e9}", "a".repeat(119)));
    assert!(all[1].get("text").is_none());
    assert_eq!(
        ids(&w.list(json!({"state": "exploring"}))),
        [expected[2].clone()]
    );
    assert_eq!(w.list(json!({"state": "captured"})).len(), 3);
    assert!(w.list(json!({"state": "adopted"})).is_empty());
    // in pages, the last of which says there is no more
    let page = |p: Value| ok(w.read(command::IDEA_LIST, p));
    let first = page(json!({"limit": 3}));
    assert_eq!(first["truncated"], true);
    assert_eq!(first["ideas"].as_array().unwrap().len(), 3);
    let rest = page(json!({"limit": 3, "after": expected[2]}));
    assert_eq!(rest["truncated"], false);
    assert_eq!(ids(rest["ideas"].as_array().unwrap()), expected[3..]);
    let of = page(json!({"limit": 1, "state": "captured", "after": expected[1]}));
    assert_eq!(ids(of["ideas"].as_array().unwrap()), expected[3..]);
    assert_eq!(of["truncated"], false);
}

/// One idea whose file is damaged says so, and hides no other.
#[test]
fn an_idea_that_cannot_be_read_does_not_hide_the_others() {
    let w = world();
    let (bad, good) = (w.capture("bad"), w.capture("good"));
    let name = format!("{}.blob", bad["content_id"].as_str().unwrap());
    fs::write(kernel::blob_dir(&w.home()).join(name), "damaged").unwrap();
    let all = w.list(json!({}));
    assert_eq!(all[0]["begins"], Value::Null);
    assert_eq!(all[0]["forgotten_at"], Value::Null);
    assert!(all[0]["problem"].is_string(), "{all:?}");
    assert_eq!(all[1]["begins"], "good");
    assert!(all[1].get("problem").is_none());
    let show = json!({"idea_id": bad["idea_id"]});
    assert_eq!(code(&w.read(command::IDEA_SHOW, show)), "storage_failure");
    assert_eq!(w.show(&good)["text"], "good");
}

#[test]
fn a_forgotten_idea_leaves_no_word() {
    let mut w = world();
    let (gone, kept) = (w.capture(TEXT), w.capture("another"));
    assert_eq!(w.hits("kite").len(), 1);
    let done = w.forget(&gone);
    assert_eq!((&done["items"], &done["erased"]), (&json!(1), &json!(true)));
    for restarted in [false, true] {
        if restarted {
            w.restart(Box::new(NoCrash));
        }
        let shown = w.show(&gone);
        assert_eq!(shown["text"], Value::Null);
        assert_eq!(shown["provenance"], Value::Null);
        assert_eq!(shown["state"], "captured");
        assert!(shown["forgotten_at"].is_i64(), "{shown}");
        let all = w.list(json!({}));
        assert_eq!(all[0]["begins"], Value::Null);
        assert!(all[0]["forgotten_at"].is_i64());
        assert!(all[0].get("problem").is_none(), "{all:?}");
        assert_eq!(all[1]["begins"], "another");
        assert!(w.hits("kite").is_empty());
        assert_eq!(code(&w.mark(&gone, "adopted")), "invalid_state");
        ok(w.mark(&kept, if restarted { "rejected" } else { "adopted" }));
        w.clean();
    }
}

/// Neither the words nor a hash of them is anywhere in the clear: not in an
/// event, an answer of a write, the idempotency record or a file.
#[test]
fn no_word_of_an_idea_is_stored_in_the_clear() {
    let w = world();
    let made = w.capture(TEXT);
    w.show(&made);
    w.hits("kite");
    let marked = ok(w.mark(&made, "exploring"));
    let hash = blake3::hash(TEXT.as_bytes()).to_hex().to_string();
    let request = json!({ "text": TEXT });
    let asked = rikuri_ledger::request_hash(command::IDEA_CAPTURE, &request);
    for needle in [TEXT, "kite", &hash, &asked] {
        let found = w.holding(needle);
        assert!(found.is_empty(), "{needle} is in {found:?}");
        let said = json!([w.events(), made, marked]).to_string();
        assert!(!said.contains(needle), "{said}");
    }
    // the search finds what is there: an ID, in the database
    assert!(!w.holding(made["idea_id"].as_str().unwrap()).is_empty());
}

#[test]
fn a_retry_gives_the_first_answer_and_other_words_are_a_conflict() {
    let w = world();
    let send = |cmd: &str, params: Value, key: &str| {
        w.k()
            .handle(&Request::new(cmd, params).with_idempotency_key(key))
    };
    let capture = |text: &str, class: &str| {
        let params = json!({"text": text, "privacy_class": class});
        send(command::IDEA_CAPTURE, params, "retry-key-01")
    };
    let first = ok(capture(TEXT, "private"));
    let again = capture(TEXT, "private");
    assert!(again.replayed && again.result.as_ref() == Some(&first));
    for (text, class) in [("other", "private"), (TEXT, "normal")] {
        assert_eq!(code(&capture(text, class)), "idempotency_conflict");
    }
    // content.put with the same words is another command
    let put = json!({"text": TEXT, "privacy_class": "private"});
    let put = send(command::CONTENT_PUT, put, "retry-key-01");
    assert_eq!(code(&put), "idempotency_conflict");
    let mark = |state: &str| {
        let params = json!({"idea_id": first["idea_id"], "state": state});
        send(command::IDEA_MARK, params, "retry-key-02")
    };
    let marked = ok(mark("adopted"));
    let again = mark("adopted");
    assert!(again.replayed && again.result == Some(marked));
    assert_eq!(code(&mark("rejected")), "idempotency_conflict");
    assert_eq!(w.list(json!({})).len(), 1);
    // once forgotten nothing comes back
    w.forget(&first);
    let late = capture(TEXT, "private");
    assert!(late.replayed && late.result.as_ref() == Some(&first));
    assert_eq!(w.show(&first)["text"], Value::Null);
    w.clean();
}

#[test]
fn what_makes_no_sense_is_refused_and_changes_nothing() {
    let w = bare();
    let early = w.write(command::IDEA_CAPTURE, json!({"text": "t"}));
    assert_eq!(code(&early), "invalid_state", "no space yet");
    let w = world();
    let idea = w.capture(TEXT);
    let unknown = format!("idea_{GHOST}");
    let before = (w.events(), w.list(json!({})));
    let (id, invalid) = (&idea["idea_id"], "invalid_request");
    for (cmd, params, expected) in [
        (command::IDEA_CAPTURE, json!({}), invalid),
        (command::IDEA_CAPTURE, json!({"text": ""}), invalid),
        (command::IDEA_CAPTURE, json!({"text": " \n\t"}), invalid),
        (
            command::IDEA_CAPTURE,
            json!({"text": "t", "privacy_class": "open"}),
            invalid,
        ),
        // where an idea belongs is said later, never asked for here
        (
            command::IDEA_CAPTURE,
            json!({"text": "t", "project_id": format!("proj_{GHOST}")}),
            invalid,
        ),
        (command::IDEA_MARK, json!({"idea_id": id}), invalid),
        (
            command::IDEA_MARK,
            json!({"idea_id": id, "state": "done"}),
            invalid,
        ),
        // comes with idea.attach (S05.03)
        (
            command::IDEA_MARK,
            json!({"idea_id": id, "state": "attached"}),
            invalid,
        ),
        (
            command::IDEA_MARK,
            json!({"idea_id": id, "state": "captured"}),
            "invalid_state",
        ),
        (
            command::IDEA_MARK,
            json!({"idea_id": unknown, "state": "adopted"}),
            "not_found",
        ),
        (
            command::IDEA_MARK,
            json!({"idea_id": idea["content_id"], "state": "adopted"}),
            invalid,
        ),
    ] {
        let r = w.write(cmd, params.clone());
        assert_eq!(code(&r), expected, "{cmd} {params}: {r:?}");
    }
    for (cmd, params, expected) in [
        (command::IDEA_SHOW, json!({"idea_id": unknown}), "not_found"),
        (command::IDEA_SHOW, json!({}), invalid),
        (command::IDEA_LIST, json!({"state": "done"}), invalid),
        (command::IDEA_LIST, json!({"limit": 0}), invalid),
        (command::IDEA_LIST, json!({"of": "me"}), invalid),
    ] {
        let r = w.read(cmd, params.clone());
        assert_eq!(code(&r), expected, "{cmd} {params}: {r:?}");
    }
    let no_key = w.read(command::IDEA_CAPTURE, json!({"text": "t"}));
    assert_eq!(code(&no_key), invalid);
    assert_eq!((w.events(), w.list(json!({}))), before);
    w.clean();
}

/// Another person's idea on the same node looks like none at all.
#[test]
fn another_owners_idea_is_not_found() {
    let w = world();
    let idea = w.capture(TEXT);
    w.sql(&format!(
        "DROP TRIGGER space_immutable; UPDATE space SET space_id = 'space_{GHOST}'"
    ));
    let show = json!({"idea_id": idea["idea_id"]});
    assert_eq!(code(&w.read(command::IDEA_SHOW, show)), "not_found");
    assert_eq!(code(&w.mark(&idea, "adopted")), "not_found");
    assert!(w.list(json!({})).is_empty());
    assert!(w.hits("kite").is_empty());
}

/// An idea is found as an idea, once, with its state and where it came from.
#[test]
fn an_idea_is_found_by_its_words() {
    let w = world();
    let idea = w.capture(&format!("Perhaps\n{TEXT}"));
    ok(w.write(command::CONTENT_PUT, json!({"text": "kite string"})));
    ok(w.mark(&idea, "promising"));
    let hits = w.hits("kite");
    assert_eq!(hits.len(), 2, "{hits:?}");
    let mut found = hits.iter().filter(|h| h["kind"] == "idea");
    let hit = found.next().expect("the idea");
    assert_eq!(hit["id"], idea["idea_id"]);
    assert_eq!(hit["state"], "promising");
    assert_eq!(hit["deletion_unit_id"], idea["deletion_unit_id"]);
    assert!(hit["passage"]["text"].as_str().unwrap().contains(TEXT));
    assert_eq!(hit["provenance"]["origin"], "user_authored");
    assert_eq!(hit["provenance"]["instruction_authority"], "none");
    assert_eq!(hit["privacy_class"], hit["provenance"]["privacy_class"]);
}

/// One crash at each point of each write, then a restart and the retry.
#[test]
fn a_crash_at_every_point_gives_one_effect_after_the_retry() {
    for &point in CrashPoint::ALL {
        for cmd in [
            command::IDEA_CAPTURE,
            command::IDEA_MARK,
            command::CONTENT_FORGET,
        ] {
            let at = format!("{point}@{cmd}");
            let committed = matches!(point, CrashPoint::AfterCommit | CrashPoint::BeforeResponse);
            let mut w = world();
            let there = w.capture(TEXT);
            let params = match cmd {
                command::IDEA_CAPTURE => json!({"text": "second"}),
                command::IDEA_MARK => json!({"idea_id": there["idea_id"], "state": "adopted"}),
                _ => json!({"deletion_unit_id": there["deletion_unit_id"]}),
            };
            let req = Request::new(cmd, params).with_idempotency_key("crash-key-01");
            let (events, ideas) = (w.events().len(), w.list(json!({})));
            let crash = CrashInjector::new();
            w.restart(Box::new(crash.clone()));
            crash.arm(Some(point));
            assert_eq!(code(&w.k().handle(&req)), "daemon_unavailable", "{at}");
            w.restart(Box::new(NoCrash));
            w.clean();
            assert_eq!(w.events().len() - events, usize::from(committed), "{at}");
            assert_eq!(w.list(json!({})) != ideas, committed, "{at}");
            let retried = w.k().handle(&req);
            assert_eq!(retried.replayed, committed, "{at}");
            ok(retried);
            let after = w.list(json!({}));
            assert_ne!(after, ideas, "{at}");
            assert!(w.k().handle(&req).replayed, "{at}");
            assert_eq!(w.events().len() - events, 1, "{at}: one effect");
            assert_eq!(w.list(json!({})), after, "{at}");
            w.clean();
        }
    }
}

/// Both ways: an idea that differs from its events, and events that cannot
/// have happened.
#[test]
fn the_replay_finds_what_does_not_add_up() {
    let first = |set: &str| {
        format!(
            "UPDATE objects SET {set} WHERE id = (SELECT min(id) FROM objects WHERE kind = 'idea')"
        )
    };
    let body =
        |field: &str, value: &str| first(&format!("body = json_set(body, '$.{field}', '{value}')"));
    let event = |kind: &str, set: &str| {
        format!(
            "DROP TRIGGER events_no_update; UPDATE events SET {set} WHERE event_type = '{kind}'"
        )
    };
    let said = |kind: &str, field: &str, value: &str| {
        event(
            kind,
            &format!("metadata = json_set(metadata, '$.{field}', '{value}')"),
        )
    };
    let differs = "differs from its ledger history in: ";
    let follows = "does not follow from the events before it";
    let (captured, marked) = ("idea.captured", "idea.marked");
    let cases: Vec<(String, String)> = vec![
        (body("state", "exploring"), "nothing".into()),
        (body("state", "adopted"), format!("{differs}state")),
        (
            body("content_id", &format!("content_{GHOST}")),
            format!("{differs}content_id"),
        ),
        (
            body("created_by", &format!("actor_{GHOST}")),
            format!("{differs}created_by"),
        ),
        (
            body("space_id", &format!("space_{GHOST}")),
            format!("{differs}space_id"),
        ),
        (first("version = 7"), format!("{differs}version")),
        (first("created_at_ms = 7"), format!("{differs}created_at")),
        (first("updated_at_ms = 7"), format!("{differs}updated_at")),
        (
            "DELETE FROM objects WHERE id = (SELECT max(id) FROM objects WHERE kind = 'idea')"
                .into(),
            "which does not exist".into(),
        ),
        (
            event(captured, "event_type = 'idea.shared'"),
            follows.into(),
        ),
        (event(captured, "subject_ids = '[]'"), follows.into()),
        (event(captured, "result_refs = '[]'"), follows.into()),
        (
            event(captured, "metadata = json_remove(metadata, '$.space_id')"),
            follows.into(),
        ),
        (
            said(captured, "privacy_class", "secret"),
            format!("{differs}privacy_class"),
        ),
        (said(marked, "to", "rejected"), format!("{differs}state")),
        (said(marked, "from", "rejected"), follows.into()),
        (said(marked, "from", "exploring"), follows.into()),
        (said(marked, "to", "attached"), follows.into()),
        (
            event(marked, &format!("subject_ids = '[\"idea_{GHOST}\"]'")),
            follows.into(),
        ),
        // marked after it was forgotten
        (
            event(
                marked,
                "subject_ids = (SELECT json_array(max(id)) FROM objects WHERE kind = 'idea')",
            ),
            follows.into(),
        ),
        (
            event("content.forgotten", "event_type = 'idea.marked'"),
            follows.into(),
        ),
    ];
    for (statement, expected) in cases {
        let mut w = world();
        let (idea, gone) = (w.capture(TEXT), w.capture("gone"));
        w.forget(&gone);
        ok(w.mark(&idea, "exploring"));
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
        let r = w.write(command::IDEA_CAPTURE, json!({"text": "t"}));
        assert_eq!(code(&r), "quarantined", "{statement}");
    }
}
