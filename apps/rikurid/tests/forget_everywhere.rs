//! T01.09 (Stage Plan S01.01, ADR 0020): forget one thing, and it cannot be
//! read by any command, is in no page, index or search, and its tombstone
//! stays. One home holds one of every kind of thing that can be forgotten,
//! each beside the others, in a real `rikurid` over its socket.
//!
//! Nothing here knows where a thing's words should turn up. Every read there
//! is gets every ID there is, and the test notes which of them show the words.
//! Before the forget that must be the commands listed for the thing, so that
//! finding nothing after it means something. After it, none may be left, and
//! what the others show must not have changed.
//!
//! Each part of this has closer tests of its own: `content_service.rs`,
//! `search_service.rs`, `projection_service.rs`, `knowledge_service.rs`; kills
//! are in `crash_matrix.rs`, backups in `backup_service.rs`.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, base64, client, command};
use rikuri_storage::rusqlite::{Connection, OpenFlags};
use rikuri_testkit::chatgpt;
use rikurid::{kernel, server};
use serde_json::{Value, json};

/// The reads that take no ID and no words.
const WHOLE: [(&str, u32); 13] = [
    (command::STATE_SHOW, 0),
    (command::SYSTEM_HEALTH, 0),
    (command::LEDGER_TAIL, 1000),
    (command::SPACE_SHOW, 0),
    (command::CONCEPT_LIST, 200),
    (command::CLAIM_LIST, 200),
    (command::GRANT_LIST, 200),
    (command::IDEA_LIST, 200),
    (command::ARTIFACT_LIST, 200),
    (command::SOURCE_LIST, 200),
    (command::PROJECT_LIST, 200),
    (command::PROJECTION_STATUS, 0),
    (command::PROJECTION_EDITS, 200),
];

/// The reads that take words, and where their answer has what they found.
const BY_WORDS: [(&str, &str, &str); 2] = [
    (command::SEARCH_RUN, "query", "hits"),
    (command::CONCEPT_FIND, "text", "concepts"),
];

/// The reads that take an ID: its prefix, and the name of the parameter.
const BY_ID: [(&str, &str, &str); 19] = [
    ("concept", command::CONCEPT_SHOW, "concept_id"),
    ("concept", command::CLAIM_LIST, "concept_id"),
    ("concept", command::RELATION_LIST, "of"),
    ("claim", command::CLAIM_SHOW, "claim_id"),
    ("claim", command::RELATION_LIST, "of"),
    ("rel", command::RELATION_SHOW, "relation_id"),
    ("content", command::CONTENT_SHOW, "content_id"),
    ("idea", command::IDEA_SHOW, "idea_id"),
    ("artifact", command::ARTIFACT_READ, "artifact_id"),
    ("source", command::SOURCE_SHOW, "source_id"),
    ("source", command::RELATION_LIST, "of"),
    ("srcver", command::SOURCE_READ, "source_version_id"),
    ("conv", command::MESSAGE_LIST, "conversation_id"),
    ("msg", command::MESSAGE_SHOW, "message_id"),
    ("span", command::SPAN_SHOW, "source_span_id"),
    ("span", command::RELATION_LIST, "of"),
    ("project", command::PROJECT_SHOW, "project_id"),
    ("project", command::PROJECT_RESOLVE, "project_id"),
    ("pedit", command::PROJECTION_EDIT, "projection_edit_id"),
];

/// A generated page is not a command, but shows words too.
const PAGE: &str = "a page";

#[cfg(test)]
mod support {
    use super::*;

    /// A real `rikurid` on a home of its own, killed when dropped.
    pub struct World {
        dir: tempfile::TempDir,
        daemon: Option<Child>,
        n: std::cell::Cell<u32>,
        /// Which reads by ID ever had an answer.
        pub answered: std::cell::RefCell<BTreeSet<(String, &'static str)>>,
        /// Hashes that would confirm a guess: of each text, and of each
        /// request with its words.
        pub hashes: std::cell::RefCell<Vec<(String, [u8; 32])>>,
    }

    /// One thing the owner can forget.
    pub struct Thing {
        pub name: &'static str,
        /// Each of its words, which are nowhere else, and what shows them.
        pub words: Vec<(String, BTreeSet<&'static str>)>,
        pub forget: (&'static str, Value),
        /// Everything that goes with it.
        pub units: BTreeSet<String>,
        /// The list that still names it once it is forgotten, and its ID.
        /// Not for a concept or a claim, whose rows go.
        pub listed: Option<(&'static str, Value)>,
    }

    impl Drop for World {
        fn drop(&mut self) {
            self.stop();
        }
    }

    pub fn world() -> World {
        // a socket's path must be short, and a Mac's own TMPDIR is not
        let tmp = std::env::temp_dir();
        let parent = match tmp.as_os_str().len() < 60 {
            true => tmp,
            false => PathBuf::from("/tmp"),
        };
        let mut w = World {
            dir: tempfile::tempdir_in(parent).unwrap(),
            daemon: None,
            n: 0.into(),
            answered: BTreeSet::new().into(),
            hashes: vec![].into(),
        };
        w.start();
        w.ask(command::SYSTEM_INIT, json!({}));
        w.write(command::SPACE_CREATE, json!({"name": "Personal"}));
        w
    }

    impl World {
        pub fn home(&self) -> PathBuf {
            self.dir.path().join("home")
        }
        fn log(&self) -> PathBuf {
            self.dir.path().join("log")
        }
        pub fn logged(&self) -> String {
            fs::read_to_string(self.log()).unwrap()
        }
        pub fn start(&mut self) {
            let ready = || self.logged().matches("rikurid: ready on").count();
            let log = File::options().create(true).append(true).open(self.log());
            let log = log.unwrap();
            let before = ready();
            let child = Command::new(env!("CARGO_BIN_EXE_rikurid"))
                .arg("--home")
                .arg(self.home())
                .stdin(Stdio::null())
                .stdout(log.try_clone().unwrap())
                .stderr(log)
                .spawn();
            let deadline = Instant::now() + Duration::from_secs(20);
            while ready() == before {
                assert!(Instant::now() < deadline, "no start: {}", self.logged());
                std::thread::sleep(Duration::from_millis(10));
            }
            self.daemon = Some(child.unwrap());
        }
        pub fn stop(&mut self) {
            if let Some(mut daemon) = self.daemon.take() {
                daemon.kill().unwrap();
                daemon.wait().unwrap();
            }
        }
        fn send(&self, req: &Request, payload: &[u8]) -> Result<Value, String> {
            let socket = server::socket_path(&self.home());
            let r = client::send_with(&socket, req, payload);
            let Some(e) = r.error else {
                return Ok(r.result.unwrap());
            };
            let refusals = ["not_found", "invalid_state"];
            assert!(refusals.contains(&e.code.as_str()), "{req:?}: {e:?}");
            Err(format!("{e:?}"))
        }
        pub fn ask(&self, cmd: &str, params: Value) -> Value {
            let answer = self.send(&Request::new(cmd, params), &[]);
            answer.unwrap_or_else(|e| panic!("{cmd} was refused: {e}"))
        }
        fn key(&self) -> String {
            self.n.set(self.n.get() + 1);
            format!("everywhere-{:06}", self.n.get())
        }
        pub fn write(&self, cmd: &str, params: Value) -> Value {
            let words = params.as_object().unwrap().iter();
            let words = words.filter(|(_, v)| v.as_str().is_some_and(|t| t.contains("canary")));
            // a hash of the request guesses the words it was taken with
            let mut asked = vec![params.clone()];
            let mut hashes = vec![];
            for (name, text) in words {
                hashes.push(blake3::hash(text.as_str().unwrap().as_bytes()));
                for mut less in asked.clone() {
                    less.as_object_mut().unwrap().remove(name);
                    asked.push(less);
                }
            }
            asked.pop(); // without any of them
            for params in &asked {
                let hash = rikuri_ledger::request_hash(cmd, params);
                hashes.push(blake3::Hash::from_hex(hash).unwrap());
            }
            self.guesses(hashes);
            let req = Request::new(cmd, params).with_idempotency_key(&self.key());
            self.send(&req, &[]).expect(cmd)
        }
        /// A command with a file.
        pub fn hand_in(&self, cmd: &str, params: Value, path: &str, bytes: &[u8]) -> Value {
            let file = PayloadFile {
                path: path.into(),
                bytes,
            };
            let sent = payload::join(&[file]).unwrap();
            self.guesses(vec![
                blake3::hash(path.as_bytes()),
                blake3::hash(bytes),
                blake3::hash(&sent),
            ]);
            let mut req = Request::new(cmd, params).with_idempotency_key(&self.key());
            req.payload_bytes = Some(sent.len().try_into().unwrap());
            self.send(&req, &sent).expect(cmd)
        }
        fn guesses(&self, hashes: Vec<blake3::Hash>) {
            let hashes = hashes
                .iter()
                .map(|h| (h.to_hex().to_string(), *h.as_bytes()));
            self.hashes.borrow_mut().extend(hashes);
        }
        /// Every file of the home, but not its socket.
        pub fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
            let (mut found, mut dirs) = (vec![], vec![self.home()]);
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let entry = entry.unwrap();
                    let kind = entry.file_type().unwrap();
                    if kind.is_dir() {
                        dirs.push(entry.path());
                    } else if kind.is_file() {
                        found.push((entry.path(), fs::read(entry.path()).unwrap()));
                    }
                }
            }
            found
        }
        pub fn pages(&self) -> PathBuf {
            self.home().join("knowledge/projection")
        }
        /// The one page that has `word`.
        pub fn page(&self, word: &str) -> PathBuf {
            let concepts = self.pages().join("concepts");
            let mut files = self.files();
            files.retain(|(p, b)| p.starts_with(&concepts) && holds(b, word.as_bytes()));
            assert_eq!(files.len(), 1, "pages with {word}");
            files.remove(0).0
        }
        pub fn rows(&self, sql: &str) -> Vec<String> {
            let path = kernel::database_path(&self.home());
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY);
            let db = db.unwrap();
            let mut found = db.prepare(sql).unwrap();
            let found = found.query_map([], |r| r.get(0)).unwrap();
            found.map(Result::unwrap).collect()
        }
        /// The answer of every read to every ID there is. The history names
        /// everything there ever was, what is forgotten too.
        fn answers(&self) -> Vec<(&'static str, String)> {
            let mut all: Vec<(&'static str, String)> = vec![];
            for (cmd, limit) in WHOLE {
                let params = match limit {
                    0 => json!({}),
                    n => json!({"limit": n}),
                };
                all.push((cmd, self.ask(cmd, params).to_string()));
            }
            let ids: BTreeSet<String> = all.iter().flat_map(|(_, a)| ids(a)).collect();
            for id in &ids {
                let prefix = id.rsplit_once('_').unwrap().0;
                for (_, cmd, param) in BY_ID.iter().filter(|r| r.0 == prefix) {
                    let req = Request::new(cmd, json!({*param: id}));
                    let mut answer = match self.send(&req, &[]) {
                        Ok(answer) => answer,
                        // a refusal can quote what it refuses
                        Err(why) => {
                            all.push((cmd, why));
                            continue;
                        }
                    };
                    self.answered.borrow_mut().insert((prefix.to_owned(), *cmd));
                    if let Some(bytes) = answer["base64"].as_str() {
                        let bytes = base64::decode(bytes).unwrap();
                        answer["base64"] = json!(String::from_utf8(bytes).unwrap());
                    }
                    all.push((cmd, answer.to_string()));
                }
            }
            all
        }
        /// For each word, what shows it.
        pub fn shows(&self, words: &[&str]) -> Vec<BTreeSet<&'static str>> {
            let answers = self.answers();
            let mut files = self.files();
            files.retain(|(p, _)| p.starts_with(self.pages()));
            let shows = |word: &&str| {
                let with = answers.iter().filter(|(_, a)| a.contains(word));
                let mut by: BTreeSet<_> = with.map(|(cmd, _)| *cmd).collect();
                for (cmd, param, found) in BY_WORDS {
                    let answer = self.ask(cmd, json!({param: word}));
                    if !answer[found].as_array().unwrap().is_empty() {
                        by.insert(cmd);
                    }
                }
                if files.iter().any(|(_, bytes)| holds(bytes, word.as_bytes())) {
                    by.insert(PAGE);
                }
                by
            };
            words.iter().map(shows).collect()
        }
        /// Every word of `things` is shown by what should show it, and by
        /// nothing else.
        pub fn assert_there(&self, things: &[Thing]) {
            let all = things.iter().flat_map(|t| &t.words);
            let expected: Vec<_> = all.cloned().collect();
            let words: Vec<&str> = expected.iter().map(|(w, _)| w.as_str()).collect();
            let shown = words
                .iter()
                .map(|w| (*w).to_owned())
                .zip(self.shows(&words));
            assert_eq!(shown.collect::<Vec<_>>(), expected);
        }
        /// `thing` is gone, from wherever it could be.
        pub fn assert_gone(&self, thing: &Thing) {
            let name = thing.name;
            let words: Vec<&str> = thing.words.iter().map(|(w, _)| w.as_str()).collect();
            for (word, by) in words.iter().zip(self.shows(&words)) {
                assert!(by.is_empty(), "{name}: {word} is still shown by {by:?}");
            }
            for (path, bytes) in self.files() {
                for word in &words {
                    let named = path.to_str().unwrap().contains(word);
                    let held = named || holds(&bytes, word.as_bytes());
                    assert!(!held, "{name}: {word} is in {}", path.display());
                }
            }
            // the tombstone: when it was forgotten and erased, and no key
            for unit in &thing.units {
                let row = self.rows(&format!(
                    "SELECT json_array(u.forgotten_at_ms > 0, u.purged_at_ms >= u.forgotten_at_ms,
                         coalesce(k.sealed = zeroblob(72), 1))
                     FROM content_unit u LEFT JOIN content_unit_key k ON k.slot = u.key_slot
                     WHERE u.deletion_unit_id = '{unit}'"
                ));
                assert_eq!(row, ["[1,1,1]"], "{name}: the tombstone of {unit}");
                let blobs = kernel::blob_dir(&self.home());
                for id in self.rows(&format!(
                    "SELECT content_id FROM content_item WHERE deletion_unit_id = '{unit}'"
                )) {
                    let files = self.files().into_iter().map(|(p, _)| p);
                    let mut files = files.filter(|p| p.starts_with(&blobs));
                    let left = files.find(|p| p.to_str().unwrap().contains(&id));
                    assert_eq!(left, None, "{name}: encrypted words are left");
                }
            }
            let history = self.ask(command::LEDGER_TAIL, json!({"limit": 1000}));
            let forgets = history["events"].as_array().unwrap().iter();
            let mut forgets = forgets.filter(|e| {
                let kind = e["event_type"].as_str().unwrap();
                kind.ends_with(".forgotten")
            });
            let told = |e: &Value| thing.units.iter().all(|u| e.to_string().contains(u));
            assert!(forgets.any(told), "{name}: the history does not say so");
            if let Some((list, id)) = &thing.listed {
                let all = self.ask(list, json!({"limit": 200}));
                let mut rows = all
                    .as_object()
                    .unwrap()
                    .values()
                    .filter_map(Value::as_array);
                let id = id.as_str().unwrap();
                let row = rows.find_map(|rows| rows.iter().find(|r| r.to_string().contains(id)));
                let row = row.unwrap_or_else(|| panic!("{name}: {list} has no trace of it"));
                // a chat or note is listed without a title, and no more is said
                let says = *list == command::SOURCE_LIST
                    || row["forgotten"] == true
                    || row["forgotten_at"].is_number();
                assert!(says, "{name}: {row}");
            }
        }
        fn components(&self) -> Vec<Value> {
            let health = self.ask(command::SYSTEM_HEALTH, json!({}));
            health["components"].as_array().unwrap().clone()
        }
        /// How many things the index had at the last search. That it has none
        /// of something forgotten before the next one, only a test inside
        /// `rikurid` can see (`src/kernel/search.rs`).
        pub fn indexed(&self) -> u64 {
            let all = self.components();
            let search = all.iter().find(|c| c["component"] == "search");
            search.unwrap()["work_completed"].as_u64().unwrap()
        }
        pub fn assert_healthy(&self) {
            for c in self.components() {
                // nobody made a backup here
                let fine = c["state"] == "healthy" || c["component"] == "backup";
                assert!(fine, "{c}");
            }
        }
    }

    pub fn holds(bytes: &[u8], what: &[u8]) -> bool {
        bytes.windows(what.len()).any(|w| w == what)
    }

    /// Every ID in a text.
    fn ids(text: &str) -> BTreeSet<String> {
        let words = text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let ids = words.filter(|w| w.parse::<rikuri_domain::AnyId>().is_ok());
        ids.map(str::to_owned).collect()
    }

    type Shown<'a> = &'a [(&'a str, &'a [&'static str])];

    /// Something whose words are encrypted, so that `content.show` has them
    /// too.
    fn thing(name: &'static str, made: &Value, words: Shown<'_>) -> Thing {
        let unit = &made["deletion_unit_id"];
        let words = words.iter().map(|(word, by)| {
            let by = by.iter().chain([&command::CONTENT_SHOW]);
            ((*word).to_owned(), by.copied().collect())
        });
        Thing {
            name,
            words: words.collect(),
            forget: (command::CONTENT_FORGET, json!({"deletion_unit_id": unit})),
            units: BTreeSet::from([unit.as_str().unwrap().to_owned()]),
            listed: None,
        }
    }

    /// A concept or claim in the first of `rows`, with what goes with it.
    fn knowledge(
        w: &World,
        name: &'static str,
        forget: &'static str,
        rows: &[(&str, &Value)],
        words: Shown<'_>,
    ) -> Thing {
        let mut units = BTreeSet::new();
        for (table, id) in rows {
            let id = id.as_str().unwrap();
            units.extend(w.rows(&format!(
                "SELECT deletion_unit_id FROM {table} WHERE {table}_id = '{id}'
                 UNION SELECT deletion_unit_id FROM rel WHERE '{id}'
                     IN (from_concept_id, from_claim_id, to_concept_id, to_claim_id)"
            )));
        }
        // each row, and a relation
        assert_eq!(units.len(), rows.len() + 1);
        let (table, id) = rows[0];
        let words = words.iter();
        Thing {
            name,
            words: words
                .map(|(word, by)| ((*word).to_owned(), by.iter().copied().collect()))
                .collect(),
            forget: (forget, json!({format!("{table}_id"): id})),
            units,
            listed: None,
        }
    }

    /// Sends the same export each time.
    pub fn import(w: &World) -> Value {
        let export = chatgpt::MINIMUM
            .replace("\"Hello\"", "\"canaryimported\"")
            .replace("\"Hi\"", "\"canaryquestion\"")
            .replace("chat-min", "canary-chat-id");
        let texts = ["canaryimported", "canaryquestion", "canary-chat-id"];
        w.guesses(texts.map(|t| blake3::hash(t.as_bytes())).to_vec());
        let params = json!({"importer": "chatgpt"});
        w.hand_in(
            command::IMPORT_RUN,
            params,
            "conversations.json",
            export.as_bytes(),
        )
    }

    const SEARCH: &str = command::SEARCH_RUN;

    /// One of every kind, some about each other, and a harbour that stays.
    pub fn things(w: &World) -> Vec<Thing> {
        let concept = |label: &str| w.write(command::CONCEPT_CREATE, json!({"label": label}));
        let claim = |text: &str, of: &Value| {
            let of = json!({"text": text, "claim_type": "fact", "subjects": [of]});
            w.write(command::CLAIM_CREATE, of)
        };
        let relate = |kind: &str, from: &Value, to: &Value| {
            let ends = json!({"relation_type": kind, "from": from, "to": to});
            w.write(command::RELATION_CREATE, ends)
        };
        let harbour = concept("Harbour")["concept_id"].clone();
        let old = claim("The harbour is old.", &harbour)["claim_id"].clone();
        let fleet = w.write(command::PROJECT_CREATE, json!({"name": "Fleet"}));
        let place = json!({"project_id": fleet["project_id"], "kind": "git_remote",
                           "address": "h:fleet", "authoritative": true});
        w.write(command::LOCATION_ADD, place);

        // what the owner wrote on a page is kept as an edit of it
        w.ask(command::PROJECTION_BUILD, json!({}));
        fs::write(w.page("\n# Harbour\n"), "a canaryedit\n").unwrap();
        w.guesses(vec![blake3::hash(b"a canaryedit\n")]);
        w.ask(command::PROJECTION_BUILD, json!({}));
        let edits = w.ask(command::PROJECTION_EDITS, json!({}));
        let made = &edits["edits"][0];
        let mut edit = thing(
            "a kept edit",
            made,
            &[("canaryedit", &[command::PROJECTION_EDIT])],
        );
        edit.listed = Some((
            command::PROJECTION_EDITS,
            made["projection_edit_id"].clone(),
        ));

        let text = w.write(command::CONTENT_PUT, json!({"text": "a canarytext"}));
        let text = thing("a text", &text, &[("canarytext", &[SEARCH])]);

        let made = w.write(command::IDEA_CAPTURE, json!({"text": "a canaryidea"}));
        let by = [command::IDEA_SHOW, command::IDEA_LIST, SEARCH];
        let mut idea = thing("an idea", &made, &[("canaryidea", &by)]);
        idea.listed = Some((command::IDEA_LIST, made["idea_id"].clone()));

        // a chat that grew, with a passage that a statement rests on
        let made = w.write(
            command::SOURCE_CAPTURE,
            json!({"kind": "chatgpt_conversation", "title": "On canarytitle",
                   "text": "{\"canaryoriginal\": 1}"}),
        );
        let later = json!({"source_id": made["source_id"], "title": "On canarylater",
                           "text": "{\"canarysecond\": 2}"});
        w.write(command::SOURCE_UPDATE, later);
        let message = w.write(
            command::MESSAGE_ADD,
            json!({"conversation_id": made["conversation_id"], "role": "user",
                   "source_version_id": made["source_version_id"], "text": "What of canarymessage?"}),
        );
        let span = json!({"of": message["message_id"], "start": 8, "end": 21});
        let span = w.write(command::SPAN_CREATE, span)["source_span_id"].clone();
        relate("supports", &span, &old);
        let mut chat = thing(
            "a chat",
            &made,
            &[
                ("canarytitle", &[command::SOURCE_SHOW, command::SOURCE_READ]),
                ("canaryoriginal", &[command::SOURCE_READ]),
                (
                    "canarylater",
                    &[
                        command::SOURCE_LIST,
                        command::SOURCE_SHOW,
                        command::SOURCE_READ,
                        SEARCH,
                        PAGE,
                    ],
                ),
                ("canarysecond", &[command::SOURCE_READ]),
                (
                    "canarymessage",
                    &[command::MESSAGE_SHOW, command::SPAN_SHOW, SEARCH, PAGE],
                ),
            ],
        );
        chat.listed = Some((command::SOURCE_LIST, made["source_id"].clone()));
        let mut granted = vec![made["source_id"].clone(), span];

        let made = w.write(
            command::SOURCE_CAPTURE,
            json!({"kind": "markdown_note", "title": "On canaryheading", "text": "a canarynote"}),
        );
        let mut note = thing(
            "a note",
            &made,
            &[
                (
                    "canaryheading",
                    &[
                        command::SOURCE_LIST,
                        command::SOURCE_SHOW,
                        command::SOURCE_READ,
                        SEARCH,
                        PAGE,
                    ],
                ),
                ("canarynote", &[command::SOURCE_READ, SEARCH, PAGE]),
            ],
        );
        note.listed = Some((command::SOURCE_LIST, made["source_id"].clone()));

        import(w);
        let sources = w.ask(command::SOURCE_LIST, json!({"limit": 200}));
        let mut made = sources["sources"].as_array().unwrap().iter();
        let made = made.find(|s| s["title"] == "canaryimported").unwrap();
        let mut imported = thing(
            "an imported chat",
            made,
            &[
                (
                    "canaryimported",
                    &[
                        command::SOURCE_LIST,
                        command::SOURCE_SHOW,
                        command::SOURCE_READ,
                        SEARCH,
                        PAGE,
                    ],
                ),
                (
                    "canaryquestion",
                    &[command::SOURCE_READ, command::MESSAGE_SHOW, SEARCH, PAGE],
                ),
                ("canary-chat-id", &[command::SOURCE_READ]),
            ],
        );
        imported.listed = Some((command::SOURCE_LIST, made["id"].clone()));

        let made = w.hand_in(
            command::ARTIFACT_SAVE,
            json!({}),
            "canaryname.txt",
            b"canarybytes",
        );
        let mut artifact = thing(
            "a finished file",
            &made,
            &[
                (
                    "canaryname",
                    &[command::ARTIFACT_LIST, command::ARTIFACT_READ, SEARCH],
                ),
                ("canarybytes", &[command::ARTIFACT_READ]),
            ],
        );
        artifact.listed = Some((command::ARTIFACT_LIST, made["artifact_id"].clone()));

        let made = claim("The canaryclaim is new.", &harbour);
        relate("contradicts", &made["claim_id"], &old);
        granted.push(made["claim_id"].clone());
        let statement = knowledge(
            w,
            "a statement",
            command::CLAIM_FORGET,
            &[("claim", &made["claim_id"])],
            &[(
                "canaryclaim",
                &[command::CLAIM_SHOW, command::CLAIM_LIST, SEARCH, PAGE],
            )],
        );

        let made = concept("A canarylabel")["concept_id"].clone();
        w.write(
            command::CONCEPT_ALIAS,
            json!({"concept_id": made, "alias": "canaryalias"}),
        );
        let about = claim("A canarystatement.", &made)["claim_id"].clone();
        relate("part_of", &made, &harbour);
        granted.extend([made.clone(), about.clone()]);
        let boat = knowledge(
            w,
            "a concept",
            command::CONCEPT_FORGET,
            &[("concept", &made), ("claim", &about)],
            &[
                (
                    "canarylabel",
                    &[command::CONCEPT_SHOW, command::CONCEPT_LIST, SEARCH, PAGE],
                ),
                (
                    "canaryalias",
                    &[command::CONCEPT_SHOW, command::CONCEPT_FIND, SEARCH, PAGE],
                ),
                (
                    "canarystatement",
                    &[command::CLAIM_SHOW, command::CLAIM_LIST, SEARCH, PAGE],
                ),
            ],
        );

        // permission to share does not keep anything
        let grant = json!({"recipient_kind": "person", "uses": ["read"], "until_revoked": true,
            "recipient": "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV", "objects": granted});
        w.write(command::GRANT_CREATE, grant);
        w.ask(command::PROJECTION_BUILD, json!({}));
        vec![
            text, idea, chat, note, imported, artifact, statement, boat, edit,
        ]
    }
}
use support::*;

/// The reads above are all there are: one added later must join them.
#[test]
fn every_read_is_asked() {
    let asked = WHOLE.iter().map(|r| r.0);
    let asked = asked.chain(BY_WORDS.iter().map(|r| r.0));
    let asked: BTreeSet<&str> = asked.chain(BY_ID.iter().map(|r| r.1)).collect();
    let all = command::ALL.iter().copied();
    let reads: BTreeSet<&str> = all.filter(|c| !command::is_consequential(c)).collect();
    assert_eq!(asked, reads);
}

/// T01.09.
#[test]
fn what_is_forgotten_is_gone_from_everywhere_and_the_rest_stays() {
    let mut w = world();
    let mut left = things(&w);
    w.assert_there(&left);
    let by_id = BY_ID.map(|(prefix, cmd, _)| (prefix.to_owned(), cmd));
    assert_eq!(*w.answered.borrow(), by_id.into());
    let mut gone = vec![];
    while let Some(thing) = left.pop() {
        let name = thing.name;
        let (cmd, params) = &thing.forget;
        let indexed = w.indexed();
        let said = w.write(cmd, params.clone());
        assert_eq!(said["erased"], true, "{name}: {said}");
        w.assert_gone(&thing);
        let searched = |by: &BTreeSet<_>| by.contains(command::SEARCH_RUN);
        if thing.words.iter().any(|(_, by)| searched(by)) {
            assert!(w.indexed() < indexed, "{name} is still in the index");
        }
        w.assert_there(&left);
        gone.push(thing);
    }
    w.assert_healthy();

    // the same export again does not bring the chat back
    let again = import(&w);
    assert_eq!(
        (&again["created"], &again["skipped"]),
        (&json!(0), &json!(1))
    );

    // and nothing comes back when all that is made from the rest is made anew
    w.stop();
    fs::remove_dir_all(w.pages()).unwrap();
    w.start();
    w.ask(command::PROJECTION_BUILD, json!({}));
    for thing in &gone {
        w.assert_gone(thing);
    }
    assert!(w.shows(&["harbour is old"])[0].contains(PAGE));
    w.assert_healthy();

    // no hash is left that would confirm a guess, nor a word in the log
    let files = w.files();
    assert!(w.hashes.borrow().len() > 30);
    for (hex, raw) in w.hashes.borrow().iter() {
        for (path, bytes) in &files {
            let held = holds(bytes, hex.as_bytes()) || holds(bytes, raw);
            assert!(!held, "a hash of forgotten words is in {}", path.display());
        }
    }
    assert!(!w.logged().contains("canary"), "{}", w.logged());
}

/// A page the owner changed is kept with all that was on it, so also with what
/// Rikuri had written there about something else. If that is forgotten the
/// kept edit stays, as it is the owner's; the answer names it, nothing else
/// shows the words, and forgetting the edit ends it.
#[test]
fn an_edit_that_still_has_the_words_is_named_and_is_the_only_place() {
    let w = world();
    let id = |made: Value, field: &str| made[field].clone();
    let concept = |label: &str| {
        let made = w.write(command::CONCEPT_CREATE, json!({"label": label}));
        id(made, "concept_id")
    };
    let (harbour, boat) = (concept("Harbour"), concept("canaryboat"));
    let link = json!({"relation_type": "part_of", "from": boat, "to": harbour});
    w.write(command::RELATION_CREATE, link);
    let claim = json!({"text": "A canaryclaim.", "claim_type": "fact", "subjects": [harbour]});
    let claim = id(w.write(command::CLAIM_CREATE, claim), "claim_id");
    w.ask(command::PROJECTION_BUILD, json!({}));
    fs::write(w.page("\n# Harbour\n"), "mine\n").unwrap();
    w.ask(command::PROJECTION_BUILD, json!({}));
    let edits = w.ask(command::PROJECTION_EDITS, json!({}));
    let edit = &edits["edits"][0];

    let only: BTreeSet<_> = [command::CONTENT_SHOW, command::PROJECTION_EDIT].into();
    for (cmd, params, word) in [
        (
            command::CLAIM_FORGET,
            json!({"claim_id": claim}),
            "canaryclaim",
        ),
        (
            command::CONCEPT_FORGET,
            json!({"concept_id": boat}),
            "canaryboat",
        ),
    ] {
        assert!(w.shows(&[word])[0].len() > only.len());
        let said = w.write(cmd, params);
        assert_eq!(said["erased"], true, "{said}");
        assert_eq!(said["edits_left"]["count"], 1, "{said}");
        let named = said["edits_left"]["first"][0].to_string();
        assert!(named.contains(edit["projection_edit_id"].as_str().unwrap()));
        assert_eq!(w.shows(&[word])[0], only, "{word}");
        let held = w
            .files()
            .into_iter()
            .find(|(_, b)| holds(b, word.as_bytes()));
        assert_eq!(held.map(|(path, _)| path), None, "{word}");
    }
    let unit = json!({"deletion_unit_id": edit["deletion_unit_id"]});
    w.write(command::CONTENT_FORGET, unit);
    let shown = w.shows(&["canaryclaim", "canaryboat"]);
    assert!(shown.iter().all(BTreeSet::is_empty), "{shown:?}");
    w.assert_healthy();
}
