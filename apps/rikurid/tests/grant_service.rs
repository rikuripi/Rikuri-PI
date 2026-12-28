//! Grants through the kernel (Stage Plan S01.15, T01.19, ADR 0017 §6): what
//! the three commands do and refuse, that no other answer changes because of
//! a grant, that crashes and retries give one effect, and that the replay
//! finds grants and events that disagree.
//!
//! What it takes to compare every answer Rikuri gives also proves two things
//! about the whole service, at the end: another person's space changes none
//! (T01.17) but the two views of the whole machine, nor does building everything derived again (T01.18).
#![cfg(unix)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, Response, command};
use rikuri_domain::{AnyId, SystemIdSource, Timestamp};
use rikuri_storage::StorageError;
use rikuri_testkit::{CrashInjector, FixtureClock, T0_TIME};
use rikurid::crash::{CrashHook, CrashPoint, NoCrash};
use rikurid::{Idempotency, Kernel, KernelConfig};
use serde_json::{Value, json};

const FRIEND: &str = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV";
const THEIR_SPACE: &str = "space_01ARZ3NDEKTSV4RRFFQ69G5FAV";
const NOW: i64 = T0_TIME.0;

#[cfg(test)]
mod support {
    use super::*;

    pub fn open(home: &Path, now: i64, crash: Box<dyn CrashHook>) -> Kernel {
        Kernel::open(
            home,
            KernelConfig {
                ids: Box::new(SystemIdSource::new()),
                clock: Box::new(FixtureClock::fixed(Timestamp(now))),
                crash,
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

    /// An initialized home, without a space.
    pub fn bare() -> World {
        let dir = tempfile::tempdir().unwrap();
        let w = World {
            k: Some(open(&dir.path().join("home"), NOW, Box::new(NoCrash))),
            dir,
            n: 0.into(),
        };
        ok(w.read(command::SYSTEM_INIT, json!({})));
        w
    }

    pub fn world() -> World {
        let w = bare();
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
        pub fn restart(&mut self, now: i64, crash: Box<dyn CrashHook>) {
            self.k = None;
            self.k = Some(open(&self.home(), now, crash));
        }
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("grants-{:06}", self.n.get());
            self.k()
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn read(&self, cmd: &str, params: Value) -> Response {
            self.k().handle(&Request::new(cmd, params))
        }
        pub fn concept(&self, label: &str, class: &str) -> Value {
            let params = json!({"label": label, "privacy_class": class});
            ok(self.write(command::CONCEPT_CREATE, params))["concept_id"].clone()
        }
        /// The request for a grant of `objects` to the friend, with `more`.
        pub fn asks(&self, objects: Value, more: Value) -> Value {
            let mut params = json!({"recipient_kind": "person", "recipient": FRIEND,
                "objects": objects, "uses": ["read"], "until_revoked": true});
            for (k, v) in more.as_object().unwrap() {
                params[k] = v.clone();
            }
            params
        }
        pub fn grant(&self, objects: Value, more: Value) -> Response {
            self.write(command::GRANT_CREATE, self.asks(objects, more))
        }
        pub fn revoke(&self, grant: &Value) -> Response {
            self.write(
                command::GRANT_REVOKE,
                json!({"grant_id": grant["grant_id"]}),
            )
        }
        pub fn grants(&self) -> Vec<Value> {
            let all = ok(self.read(command::GRANT_LIST, json!({})));
            assert_eq!(all["inert"], true);
            all["grants"].as_array().unwrap().clone()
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
    }

    /// One of everything a read can show.
    pub struct Things {
        pub concepts: [Value; 2],
        pub claims: [Value; 2],
        pub relation: Value,
        pub chat: Value,
        pub message: Value,
        pub span: Value,
        pub content: Value,
        pub idea: Value,
        pub artifact: Value,
        pub edit: Value,
        pub project: Value,
    }

    impl Things {
        /// All a grant can name.
        pub fn all(&self) -> Value {
            json!([
                self.concepts[0],
                self.concepts[1],
                self.claims[0],
                self.claims[1],
                self.relation,
                self.chat["source_id"],
                self.span
            ])
        }
    }

    pub fn things(w: &World) -> Things {
        let mut t = knowledge(w);
        let params = json!({"name": "Kettle"});
        t.project = ok(w.write(command::PROJECT_CREATE, params))["project_id"].clone();
        let place = json!({"project_id": t.project, "kind": "git_remote",
                           "address": "h:kettle", "authoritative": true});
        ok(w.write(command::LOCATION_ADD, place));
        t
    }

    /// `things` without the project, which belongs to no space.
    pub fn knowledge(w: &World) -> Things {
        let id = |cmd: &str, params: Value, field: &str| ok(w.write(cmd, params))[field].clone();
        let concepts = [w.concept("Tea", "normal"), w.concept("Wine", "private")];
        let claims = ["Tea is a drink.", "Tea is no drink."].map(|text| {
            let params = json!({"text": text, "claim_type": "fact", "subjects": concepts});
            id(command::CLAIM_CREATE, params, "claim_id")
        });
        let chat = ok(w.write(
            command::SOURCE_CAPTURE,
            json!({"kind": "chatgpt_conversation", "text": "{}", "title": "On tea"}),
        ));
        let message = id(
            command::MESSAGE_ADD,
            json!({"conversation_id": chat["conversation_id"], "role": "user",
                   "source_version_id": chat["source_version_id"], "text": "What of tea?"}),
            "message_id",
        );
        let params = json!({"of": message, "start": 0, "end": 4});
        let span = id(command::SPAN_CREATE, params, "source_span_id");
        let relate = |kind: &str, from: &Value, to: &Value| {
            let params = json!({"relation_type": kind, "from": from, "to": to});
            id(command::RELATION_CREATE, params, "relation_id")
        };
        relate("contradicts", &claims[1], &claims[0]);
        let relation = relate("supports", &span, &claims[0]);
        let content = id(
            command::CONTENT_PUT,
            json!({"text": "tea words"}),
            "content_id",
        );
        let idea = json!({"text": "a tea clock"});
        let idea = id(command::IDEA_CAPTURE, idea, "idea_id");
        let file = PayloadFile {
            path: "tea.pdf".into(),
            bytes: b"tea",
        };
        let sent = payload::join(&[file]).unwrap();
        let mut req = Request::new(command::ARTIFACT_SAVE, json!({}));
        req.payload_bytes = Some(sent.len().try_into().unwrap());
        w.n.set(w.n.get() + 1);
        let req = req.with_idempotency_key(&format!("grants-{:06}", w.n.get()));
        let artifact = ok(w.k().handle_with(&req, &sent))["artifact_id"].clone();
        // an edited page is kept as an edit
        ok(w.read(command::PROJECTION_BUILD, json!({})));
        let (name, page) = pages(w)
            .into_iter()
            .find(|(n, _)| n.contains("Tea"))
            .unwrap();
        fs::write(folder(w).join(name), page + "\nmine\n").unwrap();
        ok(w.read(command::PROJECTION_BUILD, json!({})));
        let edits = ok(w.read(command::PROJECTION_EDITS, json!({})));
        let edit = edits["edits"][0]["projection_edit_id"].clone();
        assert!(edit.is_string(), "{edits}");
        Things {
            concepts,
            claims,
            relation,
            chat,
            message,
            span,
            content,
            idea,
            artifact,
            edit,
            project: Value::Null,
        }
    }

    fn folder(w: &World) -> PathBuf {
        w.home().join("knowledge/projection")
    }

    /// Every generated page: its name and its words.
    pub fn pages(w: &World) -> BTreeMap<String, String> {
        let (mut found, mut dirs) = (BTreeMap::new(), vec![folder(w)]);
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    let name = path.strip_prefix(folder(w)).unwrap().to_str().unwrap();
                    found.insert(name.to_owned(), fs::read_to_string(&path).unwrap());
                }
            }
        }
        found
    }

    /// The reads a grant is allowed to show in, each tested on its own.
    pub const ABOUT_GRANTS: [&str; 3] = [
        command::GRANT_LIST,
        command::LEDGER_TAIL,
        command::SYSTEM_HEALTH,
    ];

    /// Every other read there is, in several ways. A read added later must be
    /// added here: this counts them.
    pub fn every_read(t: &Things) -> Vec<(&'static str, Value)> {
        let c = |id: &Value| json!({"concept_id": id});
        let mut asked: Vec<(&'static str, Value)> = vec![
            (command::STATE_SHOW, json!({})),
            (command::SPACE_SHOW, json!({})),
            (command::CONCEPT_SHOW, c(&t.concepts[0])),
            (command::CONCEPT_SHOW, c(&t.concepts[1])),
            (command::CONCEPT_FIND, json!({"text": "tea"})),
            (command::CONCEPT_LIST, json!({})),
            (command::CLAIM_SHOW, json!({"claim_id": t.claims[0]})),
            (command::CLAIM_SHOW, json!({"claim_id": t.claims[1]})),
            (command::CLAIM_LIST, json!({})),
            (command::CLAIM_LIST, c(&t.concepts[0])),
            (command::RELATION_SHOW, json!({"relation_id": t.relation})),
            (command::CONTENT_SHOW, json!({"content_id": t.content})),
            (command::IDEA_SHOW, json!({"idea_id": t.idea})),
            (command::IDEA_LIST, json!({})),
            (command::ARTIFACT_READ, json!({"artifact_id": t.artifact})),
            (command::ARTIFACT_LIST, json!({})),
            (command::SOURCE_LIST, json!({})),
            (command::SOURCE_LIST, json!({"limit": 1})),
            (
                command::SOURCE_SHOW,
                json!({"source_id": t.chat["source_id"]}),
            ),
            (
                command::SOURCE_READ,
                json!({"source_version_id": t.chat["source_version_id"]}),
            ),
            (
                command::MESSAGE_LIST,
                json!({"conversation_id": t.chat["conversation_id"]}),
            ),
            (command::MESSAGE_SHOW, json!({"message_id": t.message})),
            (command::SPAN_SHOW, json!({"source_span_id": t.span})),
            (command::PROJECT_LIST, json!({})),
            (command::PROJECT_SHOW, json!({"project_id": t.project})),
            (command::PROJECT_RESOLVE, json!({"project_id": t.project})),
            (command::SEARCH_RUN, json!({"query": "tea"})),
            (command::SEARCH_RUN, json!({"query": FRIEND})),
            (command::SEARCH_RUN, json!({"query": "grant"})),
            (command::PROJECTION_STATUS, json!({})),
            (command::PROJECTION_EDITS, json!({})),
            (
                command::PROJECTION_EDIT,
                json!({"projection_edit_id": t.edit}),
            ),
        ];
        for of in t.all().as_array().unwrap() {
            asked.push((command::RELATION_LIST, json!({"of": of})));
        }
        let covered: BTreeSet<&str> = asked.iter().map(|(cmd, _)| *cmd).collect();
        let reads = command::ALL.iter().copied();
        let expected: BTreeSet<&str> = reads
            .filter(|cmd| !command::is_consequential(cmd) && !ABOUT_GRANTS.contains(cmd))
            .collect();
        assert_eq!(covered, expected, "a read is not covered here");
        asked
    }

    /// The answers to `every_read`, and the pages.
    pub fn answers(w: &World, t: &Things) -> Vec<(String, Value)> {
        let mut all: Vec<_> = every_read(t)
            .into_iter()
            .map(|(cmd, params)| {
                let r = w.read(cmd, params.clone());
                (format!("{cmd} {params}"), json!([r.result, r.error]))
            })
            .collect();
        all.push(("pages".into(), json!(pages(w))));
        all
    }

    /// `answers` with each ID replaced by a number, in the order they come,
    /// and so its last six characters, which end the name of a page.
    pub fn without_ids(answers: &[(String, Value)]) -> Vec<(String, String)> {
        let pieces = |text: &str| -> Vec<String> {
            let apart = |c: char| !c.is_ascii_alphanumeric() && c != '_';
            let (mut all, mut word) = (vec![], String::new());
            for c in text.replace("%20", " ").chars() {
                if apart(c) {
                    all.push(std::mem::take(&mut word));
                    all.push(c.to_string());
                } else {
                    word.push(c);
                }
            }
            all.push(word);
            all
        };
        let split: Vec<_> = answers
            .iter()
            .map(|(asked, answer)| (pieces(asked), pieces(&answer.to_string())))
            .collect();
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for word in split.iter().flat_map(|(a, b)| a.iter().chain(b)) {
            if word.parse::<AnyId>().is_ok() && !names.contains_key(word) {
                let n = names.len();
                names.insert(word[word.len() - 6..].to_owned(), format!("END{n}"));
                names.insert(word.clone(), format!("ID{n}"));
            }
        }
        let plain = |all: &[String]| -> String {
            all.iter()
                .map(|word| names.get(word).unwrap_or(word).as_str())
                .collect()
        };
        split.iter().map(|(a, b)| (plain(a), plain(b))).collect()
    }

    /// Makes the owner's space, with all that is in it, another person's: its
    /// owner in the table and in history. Its rows still name this owner as their
    /// author, which must not let them through either.
    fn give_away(w: &World) {
        let triggers = w
            .k()
            .store()
            .read(|tx| -> Result<String, StorageError> {
                Ok(tx.query_row(
                    "SELECT group_concat(sql, ';') FROM sqlite_master
                 WHERE name IN ('space_immutable', 'events_no_update')",
                    [],
                    |r| r.get(0),
                )?)
            })
            .unwrap();
        w.sql(&format!(
            "DROP TRIGGER space_immutable; DROP TRIGGER events_no_update;
         UPDATE space SET owner_actor_id = '{FRIEND}';
         UPDATE events SET actor_id = '{FRIEND}' WHERE event_type = 'space.created';
         {triggers};"
        ));
    }

    /// A home in which somebody else has one of everything, every page of theirs
    /// edited, and the owner has nothing yet.
    pub fn beside_a_neighbour() -> (World, Things) {
        let mut w = world();
        let theirs = knowledge(&w);
        for (name, page) in pages(&w) {
            let path = w.home().join("knowledge/projection").join(name);
            fs::write(path, page + "\ntheirs\n").unwrap();
        }
        ok(w.read(command::PROJECTION_BUILD, json!({})));
        ok(w.read(command::SEARCH_RUN, json!({"query": "tea"})));
        ok(w.grant(theirs.all(), json!({})));
        give_away(&w);
        // history and state still agree
        w.restart(NOW, Box::new(NoCrash));
        w.clean();
        (w, theirs)
    }

    /// Every row of every table but the record of requests.
    pub fn rows(w: &World) -> Vec<String> {
        w.k()
            .store()
            .read(|tx| -> Result<Vec<String>, StorageError> {
                let mut st = tx.prepare(
                    "SELECT name FROM sqlite_master WHERE type = 'table' AND name <> 'idempotency'",
                )?;
                let tables: Vec<String> =
                    st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
                let mut all = vec![];
                for table in tables {
                    let mut st = tx.prepare(&format!("SELECT * FROM \"{table}\""))?;
                    let width = st.column_count();
                    let mut found = st.query([])?;
                    while let Some(r) = found.next()? {
                        let cells: Result<Vec<_>, _> = (0..width)
                            .map(|i| r.get_ref(i).map(|v| format!("{v:?}")))
                            .collect();
                        all.push(format!("{table}: {}", cells?.join("|")));
                    }
                }
                all.sort();
                Ok(all)
            })
            .unwrap()
    }
}
use support::*;

#[test]
fn a_grant_is_written_down_listed_and_taken_back() {
    let mut w = world();
    let t = things(&w);
    // everything of it, twice named, in any order
    let mut objects = t.all().as_array().unwrap().clone();
    objects.reverse();
    objects.push(t.concepts[0].clone());
    let more = json!({"uses": ["reshare", "read", "read"]});
    let first = ok(w.grant(json!(objects), more));
    // as private as the chat, which is local only
    assert_eq!(first["privacy_class"], "local_only");
    assert_eq!(first["inert"], true);
    let more = json!({"recipient_kind": "project_space", "recipient": THEIR_SPACE,
                      "until_revoked": false, "expires_at": NOW + 10});
    let second = ok(w.grant(json!([t.concepts[0]]), more));
    assert_eq!(second["privacy_class"], "normal");
    let third = ok(w.grant(json!([t.concepts[1]]), json!({"recipient_kind": "agent"})));
    assert_eq!(third["privacy_class"], "private");

    let list = w.grants();
    let ids: Vec<_> = list.iter().map(|g| g["id"].clone()).collect();
    let made = [&first, &second, &third].map(|g| g["grant_id"].clone());
    assert_eq!(ids, made);
    let mut named = t.all().as_array().unwrap().clone();
    named.sort_by_key(|id| id.as_str().unwrap().parse::<AnyId>().unwrap());
    let g = &list[0];
    assert_eq!(g["objects"], json!(named));
    assert_eq!(g["uses"], json!(["read", "reshare"]));
    assert_eq!(g["recipient"], FRIEND);
    assert_eq!(
        (&g["expires_at"], &g["revoked_at"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(list[1]["expires_at"], NOW + 10);
    assert_eq!(list[1]["recipient_kind"], "project_space");

    // in pages
    let page = |params: Value| ok(w.read(command::GRANT_LIST, params));
    let p = page(json!({"limit": 2}));
    assert_eq!(
        (&p["grants"], &p["truncated"]),
        (&json!(list[..2]), &json!(true))
    );
    let p = page(json!({"limit": 1, "after": made[1]}));
    assert_eq!(
        (&p["grants"], &p["truncated"]),
        (&json!(list[2..]), &json!(false))
    );

    // one of them after its end, which takes nothing away from it; a clock
    // that went back does not keep the owner from revoking either
    let grant_events = |w: &World| {
        let mut all = w.events();
        all.retain(|e| e["event_type"].as_str().unwrap().starts_with("grant."));
        all
    };
    let before = grant_events(&w);
    w.restart(NOW + 99, Box::new(NoCrash));
    assert_eq!(w.grants(), list, "an end is only written down");
    let gone = ok(w.revoke(&second));
    assert_eq!(gone["revoked_at"], NOW + 99);
    w.restart(NOW - 99, Box::new(NoCrash));
    assert_eq!(ok(w.revoke(&first))["revoked_at"], NOW - 99);
    for g in [&first, &second] {
        assert_eq!(code(&w.revoke(g)), "invalid_state");
    }
    let after = w.grants();
    assert_eq!(after[2], list[2]);
    let owner = &list[0]["created_by"];
    for (i, at) in [(0, NOW - 99), (1, NOW + 99)] {
        let mut expected = list[i].clone();
        expected["revoked_at"] = json!(at);
        expected["revoked_by"] = owner.clone();
        assert_eq!(after[i], expected);
    }
    // one event for each, and all a grant says is in it
    let events = grant_events(&w);
    assert_eq!((before.len(), events.len()), (3, 5));
    let e = &events[0];
    assert_eq!(e["event_type"], "grant.created");
    assert_eq!(e["event_id"], first["event_id"]);
    assert_eq!(e["subject_ids"], json!([made[0]]));
    assert_eq!(e["input_refs"], list[0]["objects"]);
    assert_eq!(e["metadata"]["uses"], list[0]["uses"]);
    assert_eq!(e["metadata"]["recipient_id"], FRIEND);
    assert_eq!(events[4]["event_type"], "grant.revoked");
    assert_eq!(events[4]["subject_ids"], json!([made[0]]));
    w.clean();
}

/// The most a grant may name is allowed, and one more is not.
#[test]
fn a_grant_names_a_hundred_things_and_no_more() {
    let w = world();
    let mut things: Vec<_> = (0..100)
        .map(|n| w.concept(&format!("Tea {n}"), "normal"))
        .collect();
    ok(w.grant(json!(things), json!({})));
    let grants = w.grants();
    assert_eq!(grants[0]["objects"].as_array().unwrap().len(), 100);
    things.push(w.concept("Tea 100", "normal"));
    assert_eq!(code(&w.grant(json!(things), json!({}))), "invalid_request");
    assert_eq!(w.grants(), grants);
    w.clean();
}

#[test]
fn what_makes_no_sense_is_refused_and_changes_nothing() {
    // before there is a space there is nothing of one's own to share
    let w = bare();
    let ghost = "concept_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    assert_eq!(code(&w.grant(json!([ghost]), json!({}))), "invalid_state");

    let w = world();
    let t = things(&w);
    let note = ok(w.write(
        command::SOURCE_CAPTURE,
        json!({"kind": "markdown_note", "text": "gone"}),
    ));
    let span = json!({"of": note["source_version_id"], "start": 0, "end": 1});
    let span = ok(w.write(command::SPAN_CREATE, span))["source_span_id"].clone();
    let unit = json!({"deletion_unit_id": note["deletion_unit_id"]});
    ok(w.write(command::CONTENT_FORGET, unit));
    let me = ok(w.read(command::SPACE_SHOW, json!({})))["space"].clone();
    let one = json!([t.concepts[0]]);
    let many: Vec<_> = (0..101)
        .map(|n| format!("concept_01ARZ3NDEKTSV4RRFFQ69G5{n:03}"))
        .collect();
    let (events, answers_before) = (w.events(), answers(&w, &t));
    for (objects, more, expected) in [
        (&one, json!({"recipient_kind": "group"}), "invalid_request"),
        (&one, json!({"recipient_kind": "Person"}), "invalid_request"),
        (&one, json!({"recipient": THEIR_SPACE}), "invalid_request"),
        (&one, json!({"recipient": "a friend"}), "invalid_request"),
        (
            &one,
            json!({"recipient": me["owner_id"]}),
            "invalid_request",
        ),
        (
            &one,
            json!({"recipient_kind": "space", "recipient": me["id"]}),
            "invalid_request",
        ),
        (&one, json!({"uses": []}), "invalid_request"),
        (&one, json!({"uses": ["own"]}), "invalid_request"),
        (&one, json!({"until_revoked": false}), "invalid_request"),
        (&one, json!({"expires_at": NOW + 1}), "invalid_request"),
        (
            &one,
            json!({"until_revoked": false, "expires_at": NOW}),
            "invalid_request",
        ),
        // nothing of a grant is quietly left out
        (&one, json!({"note": "for you"}), "invalid_request"),
        (&json!([]), json!({}), "invalid_request"),
        (&json!(many), json!({}), "invalid_request"),
        (&json!([t.message]), json!({}), "invalid_request"),
        (&json!([t.project]), json!({}), "invalid_request"),
        (&json!([me["id"]]), json!({}), "invalid_request"),
        (&json!([t.concepts[0], ghost]), json!({}), "not_found"),
        (&json!([note["source_id"]]), json!({}), "invalid_state"),
        (&json!([t.concepts[0], span]), json!({}), "invalid_state"),
    ] {
        let r = w.grant(objects.clone(), more.clone());
        assert_eq!(code(&r), expected, "{objects} {more}: {r:?}");
    }
    let no_grant = json!({"grant_id": "grant_01ARZ3NDEKTSV4RRFFQ69G5FAV"});
    assert_eq!(code(&w.revoke(&no_grant)), "not_found");
    for limit in [0, 201] {
        let r = w.read(command::GRANT_LIST, json!({"limit": limit}));
        assert_eq!(code(&r), "invalid_request");
    }
    let keyless = w.read(command::GRANT_CREATE, w.asks(one, json!({})));
    assert_eq!(code(&keyless), "invalid_request");
    assert_eq!(w.grants(), [] as [Value; 0]);
    assert_eq!(w.events(), events);
    assert_eq!(answers(&w, &t), answers_before);
    w.clean();
}

/// T01.19: whatever is granted, to whom, for what, and taken back or over:
/// every other answer, count, citation, search and page stays as it was.
#[test]
fn a_grant_changes_no_other_answer() {
    let mut w = world();
    let t = things(&w);
    let (before, events) = (answers(&w, &t), w.events());
    let health = |w: &World| {
        let mut h = ok(w.read(command::SYSTEM_HEALTH, json!({})));
        for c in h["components"].as_array_mut().unwrap() {
            assert_eq!(c["state"], "healthy", "{c}");
            c.as_object_mut()
                .unwrap()
                .retain(|name, _| name == "component");
        }
        h["components"].clone()
    };
    let healthy = health(&w);
    let all = json!(["read", "suggest", "history", "export", "reshare"]);
    let mut made = vec![];
    for kind in ["person", "agent", "space", "project_space"] {
        let to = if kind.ends_with("space") {
            THEIR_SPACE
        } else {
            FRIEND
        };
        for end in [json!(null), json!(NOW + 5)] {
            let more = json!({"recipient_kind": kind, "recipient": to, "uses": all,
                              "until_revoked": end.is_null(), "expires_at": end});
            made.push(ok(w.grant(t.all(), more)));
            assert_eq!(answers(&w, &t), before, "granted to {kind}");
        }
    }
    w.restart(NOW + 9, Box::new(NoCrash));
    // built again from nothing, the pages are the same too
    let built = ok(w.read(command::PROJECTION_BUILD, json!({})));
    let with = |w: &World| {
        let mut all = answers(w, &t);
        // when the last build was is not what this compares
        all.retain(|(asked, _)| !asked.starts_with(command::PROJECTION_STATUS));
        all
    };
    let mut expected = before.clone();
    expected.retain(|(asked, _)| !asked.starts_with(command::PROJECTION_STATUS));
    assert_eq!(with(&w), expected, "{built}");
    for g in &made {
        ok(w.revoke(g));
        assert_eq!(with(&w), expected, "revoked");
    }
    assert_eq!(health(&w), healthy);
    let mut now = w.events();
    let new = now.split_off(events.len());
    assert_eq!(now, events);
    assert_eq!(new.len(), 2 * made.len());
    for e in &new {
        assert!(
            e["event_type"].as_str().unwrap().starts_with("grant."),
            "{e}"
        );
    }
    w.clean();
}

/// T01.19 for what comes after: the same work in a home with grants and in
/// one without gives the same answers.
#[test]
fn work_goes_on_as_if_there_were_no_grants() {
    let run = |granted: bool| {
        let w = world();
        let t = things(&w);
        if granted {
            ok(w.grant(t.all(), json!({"uses": ["read", "suggest", "export"]})));
            let taken = ok(w.grant(t.all(), json!({"recipient_kind": "agent"})));
            ok(w.revoke(&taken));
        }
        let mut all = vec![];
        let steps = [
            (
                command::CONCEPT_ALIAS,
                json!({"concept_id": t.concepts[0], "alias": "Cha"}),
            ),
            (
                command::RELATION_REVIEW,
                json!({"relation_id": t.relation, "decision": "reject"}),
            ),
            (
                command::CLAIM_SUPERSEDE,
                json!({"old_claim_id": t.claims[1], "new_claim_id": t.claims[0]}),
            ),
            (
                command::SOURCE_UPDATE,
                json!({"source_id": t.chat["source_id"], "text": "{ }", "title": "On more tea"}),
            ),
            (
                command::CONCEPT_MERGE,
                json!({"from": t.concepts[1], "into": t.concepts[0]}),
            ),
            (command::CLAIM_FORGET, json!({"claim_id": t.claims[1]})),
            (
                command::CONTENT_FORGET,
                json!({"deletion_unit_id": t.chat["deletion_unit_id"]}),
            ),
            (
                command::CONCEPT_UNMERGE,
                json!({"concept_id": t.concepts[1]}),
            ),
            (
                command::CONCEPT_FORGET,
                json!({"concept_id": t.concepts[0]}),
            ),
        ];
        for (cmd, params) in steps {
            let r = w.write(cmd, params.clone());
            all.push((format!("{cmd} {params}"), json!([r.result, r.error])));
            assert_eq!(code(&r), "ok", "{cmd}: {r:?}");
            ok(w.read(command::PROJECTION_BUILD, json!({})));
            all.extend(answers(&w, &t));
        }
        // a grant still names what is gone, and can still be taken back
        for g in w.grants() {
            assert_eq!(g["objects"].as_array().unwrap().len(), 7);
            if g["revoked_at"].is_null() {
                ok(w.write(command::GRANT_REVOKE, json!({"grant_id": g["id"]})));
            }
        }
        w.clean();
        let home = w.home().to_str().unwrap().to_owned();
        let all = without_ids(&all).into_iter();
        all.map(|(asked, answer)| (asked, answer.replace(&home, "HOME")))
            .collect::<Vec<_>>()
    };
    let (without, with) = (run(false), run(true));
    assert_eq!(without.len(), with.len());
    for (a, b) in without.iter().zip(&with) {
        assert_eq!(a, b);
    }
}

#[test]
fn a_crash_at_every_point_gives_one_effect_after_the_retry() {
    for &point in CrashPoint::ALL {
        for cmd in [command::GRANT_CREATE, command::GRANT_REVOKE] {
            let at = format!("{point}@{cmd}");
            let committed = matches!(point, CrashPoint::AfterCommit | CrashPoint::BeforeResponse);
            let mut w = world();
            let tea = w.concept("Tea", "normal");
            let there = ok(w.grant(json!([tea]), json!({})));
            let params = match cmd {
                command::GRANT_CREATE => w.asks(json!([tea]), json!({"uses": ["export"]})),
                _ => json!({"grant_id": there["grant_id"]}),
            };
            let req = Request::new(cmd, params).with_idempotency_key("crash-key-01");
            let (before, grants) = (w.events().len(), w.grants());
            let crash = CrashInjector::new();
            w.restart(NOW, Box::new(crash.clone()));
            crash.arm(Some(point));
            assert_eq!(code(&w.k().handle(&req)), "daemon_unavailable", "{at}");
            w.restart(NOW, Box::new(NoCrash));
            w.clean();
            assert_eq!(w.events().len() - before, usize::from(committed), "{at}");
            assert_eq!(w.grants() != grants, committed, "{at}");
            let retried = w.k().handle(&req);
            assert_eq!(retried.replayed, committed, "{at}");
            ok(retried);
            let after = w.grants();
            assert!(w.k().handle(&req).replayed, "{at}");
            assert_eq!(w.events().len() - before, 1, "{at}: one effect");
            assert_eq!(w.grants(), after, "{at}");
            w.clean();
        }
    }
}

#[test]
fn the_replay_finds_what_does_not_add_up() {
    let first = |set: &str| {
        format!(
            "DROP TRIGGER grant_immutable;
             UPDATE grant SET {set} WHERE grant_id = (SELECT min(grant_id) FROM grant)"
        )
    };
    let last = |set: &str| first(set).replace("min(", "max(");
    let event = |kind: &str, set: &str| {
        format!(
            "DROP TRIGGER events_no_update; UPDATE events SET {set} WHERE event_type = '{kind}'"
        )
    };
    let said = |field: &str, value: &str| {
        let set = format!("metadata = json_set(metadata, '$.{field}', {value})");
        event("grant.created", &set)
    };
    let gone = "DROP TRIGGER grant_no_delete; DROP TRIGGER grant_object_no_delete;
        DELETE FROM grant_object WHERE grant_id = (SELECT max(grant_id) FROM grant);
        DELETE FROM grant WHERE grant_id = (SELECT max(grant_id) FROM grant)";
    let differs = "differs from its ledger history in: ";
    let follows = "does not follow from the events before it";
    let other_object = "DROP TRIGGER grant_object_immutable; DROP TRIGGER grant_object_known;
        UPDATE grant_object SET object_id = 'concept_01ARZ3NDEKTSV4RRFFQ69G5FAV'";
    let cases: Vec<(String, String)> = vec![
        (
            first(&format!("recipient_id = '{FRIEND}'")),
            "nothing".into(),
        ),
        (
            first("recipient_id = 'actor_01ARZ3NDEKTSV4RRFFQ69G5FAW'"),
            format!("{differs}recipient"),
        ),
        (
            first("recipient_kind = 'agent'"),
            format!("{differs}recipient_kind"),
        ),
        (first("may_export = 1"), format!("{differs}uses")),
        (
            first("expires_at_ms = 9000000000000"),
            format!("{differs}expires_at"),
        ),
        (
            first("privacy_class = 'secret'"),
            format!("{differs}privacy_class"),
        ),
        (first("created_at_ms = 7"), format!("{differs}created_at")),
        // taken back once, and then not; or never taken back
        (
            last("revoked_by = NULL, revoked_at_ms = NULL"),
            format!("{differs}revoked_at, revoked_by"),
        ),
        (
            first("revoked_by = created_by, revoked_at_ms = 7"),
            format!("{differs}revoked_at, revoked_by"),
        ),
        (last("revoked_at_ms = 7"), format!("{differs}revoked_at")),
        (other_object.into(), format!("{differs}objects")),
        (
            first("object_count = 2"),
            "over 2 objects but names 1".into(),
        ),
        (gone.into(), "which does not exist".into()),
        (
            event("grant.created", "event_type = 'grant.shared'"),
            follows.into(),
        ),
        (
            event("grant.revoked", "event_type = 'grant.honored'"),
            follows.into(),
        ),
        (event("grant.created", "subject_ids = '[]'"), follows.into()),
        (
            event(
                "grant.revoked",
                "subject_ids = '[\"grant_01ARZ3NDEKTSV4RRFFQ69G5FAV\"]'",
            ),
            follows.into(),
        ),
        (
            said("uses", "json('[\"export\"]')"),
            format!("{differs}uses"),
        ),
        (said("recipient_id", "'x'"), format!("{differs}recipient")),
        (
            event(
                "grant.created",
                "metadata = json_remove(metadata, '$.expires_at')",
            ),
            follows.into(),
        ),
        (
            "DROP TRIGGER events_no_update; UPDATE events SET event_type = 'grant.revoked'
              WHERE seq = (SELECT min(seq) FROM events WHERE event_type = 'grant.created')"
                .into(),
            "the ledger never created it".into(),
        ),
        // a second revocation of the same grant
        (
            "DROP TRIGGER events_no_update; UPDATE events SET event_type = 'grant.revoked',
               subject_ids = (SELECT subject_ids FROM events WHERE event_type = 'grant.revoked')
              WHERE event_type = 'concept.accepted'"
                .into(),
            follows.into(),
        ),
    ];
    for (statement, expected) in cases {
        let w = world();
        let tea = json!({"label": "Tea", "candidate": true});
        let tea = ok(w.write(command::CONCEPT_CREATE, tea))["concept_id"].clone();
        ok(w.grant(json!([tea]), json!({})));
        let second = ok(w.grant(json!([tea]), json!({"uses": ["suggest"]})));
        ok(w.revoke(&second));
        ok(w.write(command::CONCEPT_ACCEPT, json!({"concept_id": tea})));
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
        let r = w.grant(json!([tea]), json!({}));
        assert_eq!(code(&r), "quarantined");
    }
}

// ------------------------------------------------- every answer there is

/// T01.17: beside another person's space with the same names and words in it,
/// every answer, count, citation, search and page is what it is without that
/// space, also as things are forgotten. All but `WHOLE_MACHINE`, below.
#[test]
fn another_persons_space_changes_no_answer() {
    let run = |w: World| {
        ok(w.write(command::SPACE_CREATE, json!({"name": "Personal"})));
        let t = things(&w);
        let mut all = answers(&w, &t);
        for (cmd, params) in [
            (
                command::CONTENT_FORGET,
                json!({"deletion_unit_id": t.chat["deletion_unit_id"]}),
            ),
            (command::CLAIM_FORGET, json!({"claim_id": t.claims[0]})),
            (
                command::CONCEPT_FORGET,
                json!({"concept_id": t.concepts[0]}),
            ),
        ] {
            all.push((cmd.into(), ok(w.write(cmd, params))));
            all.extend(answers(&w, &t));
        }
        all.push(("grants".into(), json!(w.grants())));
        w.clean();
        let home = w.home().to_str().unwrap().to_owned();
        without_ids(&all)
            .into_iter()
            .map(|(asked, answer)| (asked, answer.replace(&home, "HOME")))
            .collect::<Vec<_>>()
    };
    let (alone, beside) = (run(bare()), run(beside_a_neighbour().0));
    assert_eq!(alone.len(), beside.len());
    for (a, b) in alone.iter().zip(&beside) {
        assert_eq!(a, b);
    }
}

/// The exception to T01.17: `ledger.tail` and `system.health` are about the
/// whole machine, not a space. They tell the owner of the machine that there
/// is more in it than theirs, by IDs and counts, and never in anybody's words.
/// Whoever gives them a scope changes this test.
#[test]
fn the_two_views_of_the_whole_machine_hold_no_words() {
    const WHOLE_MACHINE: [&str; 2] = [command::LEDGER_TAIL, command::SYSTEM_HEALTH];
    let (w, t) = beside_a_neighbour();
    let [ledger, health] = [json!({"limit": 1000}), json!({})];
    let ledger = ok(w.read(WHOLE_MACHINE[0], ledger)).to_string();
    let health = ok(w.read(WHOLE_MACHINE[1], health)).to_string();
    assert!(ledger.contains(t.relation.as_str().unwrap()), "{ledger}");
    assert!(health.contains("stored item(s)"), "{health}");
    assert!(!health.contains(" 0 stored item(s)"), "{health}");
    for words in [
        "\"Tea\"",
        "Wine",
        "Tea is",
        "On tea",
        "What of",
        "tea words",
        "a tea clock",
        "tea.pdf",
        "theirs",
        "mine",
    ] {
        assert!(!ledger.contains(words), "{words}: {ledger}");
        assert!(!health.contains(words), "{words}: {health}");
    }
    w.clean();
}

/// T01.17: naming what is in another person's space gets, from every command
/// that takes such an ID, the answer for something that does not exist, and
/// changes nothing.
#[test]
fn what_is_another_persons_looks_like_nothing() {
    let (w, t) = beside_a_neighbour();
    ok(w.write(command::SPACE_CREATE, json!({"name": "Personal"})));
    let mine = [w.concept("Tea", "normal"), w.concept("Wine", "normal")];
    let claim = json!({"text": "Tea", "claim_type": "fact", "subjects": mine});
    let claim = ok(w.write(command::CLAIM_CREATE, claim))["claim_id"].clone();
    ok(w.read(command::PROJECTION_BUILD, json!({})));
    let c = |id: &Value| json!({"concept_id": id});
    let link = |kind: &str, from: &Value, to: &Value| json!({"relation_type": kind, "from": from, "to": to});
    let (tea, said) = (&t.concepts[0], &t.claims[0]);
    let unit = json!({"deletion_unit_id": t.chat["deletion_unit_id"]});
    let writes = vec![
        (command::CONCEPT_ACCEPT, c(tea)),
        (command::CONCEPT_DEPRECATE, c(tea)),
        (command::CONCEPT_UNMERGE, c(tea)),
        (command::CONCEPT_FORGET, c(tea)),
        (command::CLAIM_FORGET, json!({"claim_id": said})),
        (
            command::CONCEPT_ALIAS,
            json!({"concept_id": tea, "alias": "x"}),
        ),
        (
            command::CONCEPT_MERGE,
            json!({"from": tea, "into": mine[0]}),
        ),
        (
            command::CONCEPT_MERGE,
            json!({"from": mine[0], "into": tea}),
        ),
        (
            command::CLAIM_CREATE,
            json!({"text": "x", "claim_type": "fact", "subjects": [tea]}),
        ),
        (
            command::CLAIM_SUPERSEDE,
            json!({"old_claim_id": said, "new_claim_id": claim}),
        ),
        (
            command::CLAIM_SUPERSEDE,
            json!({"old_claim_id": claim, "new_claim_id": said}),
        ),
        (command::RELATION_CREATE, link("uses", tea, &mine[0])),
        (command::RELATION_CREATE, link("uses", &mine[0], tea)),
        (command::RELATION_CREATE, link("contradicts", &claim, said)),
        (command::RELATION_CREATE, link("supports", &t.span, &claim)),
        (
            command::RELATION_CREATE,
            link("cites", &claim, &t.chat["source_id"]),
        ),
        (
            command::RELATION_REVIEW,
            json!({"relation_id": t.relation, "decision": "reject"}),
        ),
        (
            command::RELATION_CORRECT,
            json!({"relation_id": t.relation, "strength_permille": 1}),
        ),
        (command::GRANT_CREATE, w.asks(json!([tea]), json!({}))),
        (command::GRANT_CREATE, w.asks(json!([t.span]), json!({}))),
        (command::CONTENT_FORGET, unit),
        (
            command::IDEA_MARK,
            json!({"idea_id": t.idea, "state": "adopted"}),
        ),
        (
            command::SOURCE_UPDATE,
            json!({"source_id": t.chat["source_id"], "text": "x"}),
        ),
        (
            command::MESSAGE_ADD,
            json!({"conversation_id": t.chat["conversation_id"], "role": "user",
                   "source_version_id": t.chat["source_version_id"], "text": "x"}),
        ),
        (
            command::SPAN_CREATE,
            json!({"of": t.message, "start": 0, "end": 1}),
        ),
    ];
    // the project of a neighbour is not kept from the owner: it has no space
    let reads = every_read(&t)
        .into_iter()
        .filter(|(cmd, _)| !cmd.starts_with("project."));
    // each ID with another in its place that nothing has
    let unknown = |params: &Value| {
        let mut text = params.to_string();
        for id in params
            .to_string()
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        {
            let known = json!([mine[0], mine[1], claim]).to_string().contains(id);
            if id.parse::<AnyId>().is_ok() && id != FRIEND && !known {
                let kind = &id[..id.len() - 26];
                text = text.replace(id, &format!("{kind}01ARZ3NDEKTSV4RRFFQ69G5FAZ"));
            }
        }
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let (events, everything) = (w.events(), rows(&w));
    let mut asked = 0;
    for (cmd, params) in reads.chain(writes) {
        let ghost = unknown(&params);
        if ghost == params {
            continue;
        }
        asked += 1;
        let send = |params: &Value| {
            let r = match command::is_consequential(cmd) {
                true => w.write(cmd, params.clone()),
                false => w.read(cmd, params.clone()),
            };
            // a relation has no relations of its own, whoever's it is
            let expected = match cmd {
                command::RELATION_LIST if params["of"] == json!(t.relation) => "invalid_request",
                _ => "not_found",
            };
            if *params != ghost {
                assert_eq!(code(&r), expected, "{cmd} {params}: {r:?}");
            }
            unknown(&json!([r.result, r.error]))
        };
        assert_eq!(send(&params), send(&ghost), "{cmd} {params}");
    }
    assert!(asked > 40, "{asked}");
    assert_eq!(w.events(), events);
    assert_eq!(rows(&w), everything);
    w.clean();
}

/// T01.18: with everything derived thrown away and built again, no row has
/// changed, so no ID, space or author has, and every answer is the same. The
/// search index is in memory: a start is without one.
#[test]
fn building_everything_derived_again_changes_nothing() {
    let mut w = world();
    let t = things(&w);
    let merge = json!({"from": t.concepts[1], "into": t.concepts[0]});
    ok(w.write(command::CONCEPT_MERGE, merge));
    ok(w.read(command::PROJECTION_BUILD, json!({})));
    let (before, stored) = (answers(&w, &t), rows(&w));
    let folder = w.home().join("knowledge/projection");
    fs::remove_dir_all(&folder).unwrap();
    assert!(!folder.exists());
    w.restart(NOW, Box::new(NoCrash));
    let built = ok(w.read(command::PROJECTION_BUILD, json!({})));
    assert!(built["written"].as_u64() > Some(3), "{built}");
    assert_eq!(answers(&w, &t), before);
    assert_eq!(rows(&w), stored);
    w.clean();
}
