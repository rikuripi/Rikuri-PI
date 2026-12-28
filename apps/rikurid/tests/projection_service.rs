//! The Markdown projection through the kernel (Stage Plan S01.08, T01.16):
//! what the pages say, that the owner's edits are kept before a page is
//! replaced, that no answer, log or event holds their words, that forgetting
//! an edit takes it off the disk, and what health says.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, Response, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikurid::crash::{CrashHook, CrashPoint, Crashed, NoCrash, Progress};
use rikurid::{Idempotency, Kernel, KernelConfig, kernel};
use serde_json::{Value, json};

#[cfg(test)]
mod support {
    use super::*;

    pub fn open_with(home: &Path, crash: Box<dyn CrashHook>) -> Kernel {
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
        pub n: std::cell::Cell<u32>,
    }

    /// An initialized home with the owner's space.
    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let w = World {
            k: Some(open_with(&dir.path().join("home"), Box::new(NoCrash))),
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
        pub fn restart(&mut self, crash: Box<dyn CrashHook>, change: impl FnOnce(&World)) {
            self.k = None;
            change(self);
            self.k = Some(open_with(&self.home(), crash));
        }
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("projection-{:06}", self.n.get());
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
        pub fn build(&self) -> Value {
            ok(self.read(command::PROJECTION_BUILD, json!({})))
        }
        pub fn status(&self) -> Value {
            ok(self.read(command::PROJECTION_STATUS, json!({})))
        }
        pub fn edits(&self) -> Vec<Value> {
            let all = ok(self.read(command::PROJECTION_EDITS, json!({})));
            all["edits"].as_array().unwrap().clone()
        }
        pub fn edit(&self, id: &Value) -> Value {
            ok(self.read(command::PROJECTION_EDIT, json!({"projection_edit_id": id})))
        }
        pub fn events(&self) -> Vec<Value> {
            let all = ok(self.read(command::LEDGER_TAIL, json!({"limit": 1000})));
            all["events"].as_array().unwrap().clone()
        }
        pub fn pages(&self) -> PathBuf {
            self.home().join("knowledge/projection")
        }
        /// A chat with one message, both with `words`.
        pub fn chat(&self, words: &str) -> Value {
            let chat = ok(self.write(
                command::SOURCE_CAPTURE,
                json!({"kind": "chatgpt_conversation", "text": "{}",
                       "title": format!("On {words}")}),
            ));
            ok(self.write(
                command::MESSAGE_ADD,
                json!({"conversation_id": chat["conversation_id"], "role": "user",
                       "source_version_id": chat["source_version_id"],
                       "text": format!("What of {words}?")}),
            ));
            chat
        }
        pub fn note(&self, title: &str, words: &str) -> Value {
            let params = json!({"kind": "markdown_note", "text": words, "title": title});
            ok(self.write(command::SOURCE_CAPTURE, params))
        }
        /// The one page in `folder`.
        pub fn only(&self, folder: &str) -> PathBuf {
            let all: Vec<_> = fs::read_dir(self.pages().join(folder)).unwrap().collect();
            assert_eq!(all.len(), 1);
            all[0].as_ref().unwrap().path()
        }
        /// The page whose name starts with `name`.
        pub fn page(&self, name: &str) -> PathBuf {
            let concepts = fs::read_dir(self.pages().join("concepts")).unwrap();
            let mut all = concepts.map(|e| e.unwrap().path());
            all.find(|p| p.file_name().unwrap().to_str().unwrap().starts_with(name))
                .unwrap()
        }
        pub fn component(&self) -> Value {
            let h = ok(self.read(command::SYSTEM_HEALTH, json!({})));
            let all = h["components"].as_array().unwrap().clone();
            all.into_iter()
                .find(|c| c["component"] == "projection")
                .unwrap()
        }
        pub fn assert_consistent(&self) {
            let problems = self.k().check_consistency().problems;
            assert!(problems.is_empty(), "{problems:?}");
        }
        /// The files under the home that hold `words`, in their name too.
        pub fn holding(&self, words: &str) -> Vec<PathBuf> {
            let (mut found, mut dirs) = (vec![], vec![self.home()]);
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    let name = path.file_name().unwrap().to_str().unwrap();
                    if path.is_dir() {
                        dirs.push(path);
                    } else if name.contains(words)
                        || fs::read(&path)
                            .unwrap()
                            .windows(words.len())
                            .any(|w| w == words.as_bytes())
                    {
                        found.push(path);
                    }
                }
            }
            found
        }
    }

    /// Stops once, at `point`, while armed.
    pub struct Once(pub CrashPoint, pub Arc<AtomicBool>);

    impl CrashHook for Once {
        fn at(&self, point: CrashPoint, command: &str, _: Progress) -> Result<(), Crashed> {
            match point == self.0
                && command == command::PROJECTION_BUILD
                && self.1.swap(false, Ordering::SeqCst)
            {
                true => Err(Crashed { point }),
                false => Ok(()),
            }
        }
        fn is_armed(&self) -> bool {
            true
        }
    }

    /// A concept with a claim and a page, and a neighbour whose page links to
    /// it. The two concepts.
    pub fn neighbours(w: &World) -> (Value, Value) {
        let (gone, stays) = (w.concept(WORDS, "normal"), w.concept("Harbour", "normal"));
        let params = json!({"relation_type": "part_of", "from": gone, "to": stays});
        ok(w.write(command::RELATION_CREATE, params));
        let params = json!({"text": format!("{WORDS} floats."), "claim_type": "fact",
                            "subjects": [gone]});
        ok(w.write(command::CLAIM_CREATE, params));
        w.build();
        (gone, stays)
    }

    /// Stops each forget after its commit.
    pub struct AtForget;
    impl CrashHook for AtForget {
        fn at(&self, point: CrashPoint, command: &str, _: Progress) -> Result<(), Crashed> {
            let forget = [command::CONTENT_FORGET, command::CONCEPT_FORGET].contains(&command);
            match point == CrashPoint::AfterCommit && forget {
                true => Err(Crashed { point }),
                false => Ok(()),
            }
        }
        fn is_armed(&self) -> bool {
            true
        }
    }
}
use support::*;

const MINE: &str = "# Tea\n\nMine: oolong at the harbour, 烏龍茶.\n";
const WORDS: &str = "oolong at the harbour";

#[test]
fn what_is_known_becomes_pages_and_nothing_else_changes() {
    let w = world();
    assert_eq!(w.status()["built"], false);
    let tea = w.concept("Tea 茶", "normal");
    w.concept("The treasure", "secret");
    ok(w.write(
        command::CLAIM_CREATE,
        json!({"text": "It keeps me awake.", "claim_type": "fact", "subjects": [tea]}),
    ));
    let events = w.events();
    let r = w.build();
    let expected = json!({
        "folder": w.pages(), "written": 3, "unchanged": 0, "removed": 0, "edits_kept": 0,
        "blocked": {"count": 0, "first": []}, "unknown": {"count": 0, "first": []},
        "history_lost": false, "withheld_as_secret": 1,
    });
    assert_eq!(r, expected);
    let page = fs::read_to_string(w.page("Tea 茶")).unwrap();
    assert!(
        page.contains("# Tea 茶") && page.contains("It keeps me awake"),
        "{page}"
    );
    assert!(
        w.holding("treasure")
            .iter()
            .all(|p| !p.starts_with(w.pages()))
    );

    let again = w.build();
    assert_eq!(
        (&again["written"], &again["unchanged"]),
        (&json!(0), &json!(3))
    );
    let status = w.status();
    assert_eq!(status["current"], 3, "{status}");
    assert_eq!(
        (&status["outdated"], &status["kept_edits"]),
        (&json!(0), &json!(0))
    );
    assert_eq!(status["built"], true);
    assert_eq!(w.events(), events, "building pages changed the ledger");
    w.assert_consistent();
}

/// T01.16: an edited page is kept, read back and listed, and only then
/// replaced; the records it came from do not change.
#[test]
fn an_edit_is_kept_before_its_page_is_replaced() {
    let w = world();
    let tea = w.concept("Tea", "normal");
    w.build();
    let page = w.page("Tea");
    let before = fs::read_to_string(&page).unwrap();
    fs::write(&page, MINE).unwrap();
    let status = w.status();
    let path = format!("concepts/{}", page.file_name().unwrap().to_str().unwrap());
    assert_eq!(status["edited"], json!({"count": 1, "first": [path]}));
    let known = ok(w.read(command::CONCEPT_SHOW, json!({"concept_id": tea})));
    let events = w.events().len();

    let r = w.build();
    assert_eq!(
        (&r["edits_kept"], &r["written"]),
        (&json!(1), &json!(1)),
        "{r}"
    );
    assert_eq!(fs::read_to_string(&page).unwrap(), before);
    assert_eq!(
        ok(w.read(command::CONCEPT_SHOW, json!({"concept_id": tea}))),
        known
    );
    let [edit] = &w.edits()[..] else {
        panic!("one edit")
    };
    assert_eq!((&edit["path"], &edit["page"]), (&json!(path), &tea));
    // nobody has said what the owner's words are
    assert_eq!(edit["privacy_class"], "local_only");
    assert_eq!(edit["forgotten"], false);
    let shown = w.edit(&edit["projection_edit_id"]);
    assert_eq!(shown["text"], MINE);
    assert_eq!(shown["base"]["text"], json!(before));
    assert_eq!(shown["base"]["sources"], json!([tea]));
    assert_eq!(shown["base"]["generator"], "rikuri-projection/3");
    let kept = w.events();
    assert_eq!(kept.len(), events + 1);
    let event = kept.last().unwrap();
    assert_eq!(event["event_type"], "projection.edit_kept");
    assert_eq!(event["input_refs"], json!([tea]));
    w.assert_consistent();
    // nothing is kept twice, and it is no text of its own to a search
    assert_eq!(w.build()["edits_kept"], 0);
    assert_eq!(w.status()["kept_edits"], 1);
    let found = ok(w.read(command::SEARCH_RUN, json!({"query": "harbour"})));
    assert_eq!(found["hits"], json!([]), "{found}");
    // the words are encrypted where they are kept: the page moved aside goes
    // at the next build, and nothing else holds them
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());

    // the same words on the same page again are kept already
    fs::write(&page, MINE).unwrap();
    assert_eq!(w.build()["edits_kept"], 1);
    assert_eq!(w.edits().len(), 1);
    // other words are another, and the newest comes first
    fs::write(&page, "else\n").unwrap();
    w.build();
    let all = w.edits();
    assert_eq!(all.len(), 2);
    assert_eq!(w.edit(&all[0]["projection_edit_id"])["text"], "else\n");
    let first = ok(w.read(command::PROJECTION_EDITS, json!({"limit": 1})));
    assert_eq!(first["edits"], json!([all[0]]));
    assert_eq!(first["truncated"], true);
    w.assert_consistent();
}

#[test]
fn a_kept_edit_is_at_least_as_private_as_its_page() {
    let w = world();
    w.build();
    // the index is about no one record
    fs::write(w.pages().join("Index.md"), MINE).unwrap();
    assert_eq!(w.build()["edits_kept"], 1);
    let edit = &w.edits()[0];
    assert_eq!(
        (&edit["path"], &edit["page"]),
        (&json!("Index.md"), &Value::Null)
    );
    assert_eq!(edit["privacy_class"], "local_only");
    w.assert_consistent();
}

/// Forgetting an edit takes its words off the disk at once, the page that
/// was moved aside included.
#[test]
fn a_forgotten_edit_is_gone_everywhere() {
    let mut w = world();
    w.concept("Tea", "normal");
    w.build();
    fs::write(w.page("Tea"), MINE).unwrap();
    w.build();
    assert_eq!(w.holding(WORDS).len(), 1, "the page moved aside");
    let edit = w.edits()[0].clone();
    let forget = json!({"deletion_unit_id": edit["deletion_unit_id"]});
    let forgotten = ok(w.write(command::CONTENT_FORGET, forget));
    assert_eq!(forgotten["erased"], true);
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    let row = &w.edits()[0];
    assert_eq!(
        (&row["forgotten"], &row["path"]),
        (&json!(true), &Value::Null)
    );
    let shown = w.edit(&edit["projection_edit_id"]);
    assert!(
        shown.get("text").is_none() && shown.get("base").is_none(),
        "{shown}"
    );
    w.assert_consistent();
    w.restart(Box::new(NoCrash), |_| ());
    assert_eq!(w.build()["edits_kept"], 0);
    assert_eq!(w.component()["state"], "healthy");
    w.assert_consistent();
}

/// When the page moved aside cannot be removed, the answer says it is not
/// erased and health says why; forgetting again finishes it.
#[test]
fn a_forget_that_cannot_clear_the_folder_says_so() {
    let w = world();
    w.concept("Tea", "normal");
    w.build();
    fs::write(w.page("Tea"), MINE).unwrap();
    w.build();
    let unit = w.edits()[0]["deletion_unit_id"].clone();
    let work = w.home().join("knowledge/projection-work");
    let away = w.home().join("knowledge/away");
    fs::rename(&work, &away).unwrap();
    fs::write(&work, "in the way").unwrap();
    let forget = Request::new(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}))
        .with_idempotency_key("forget-an-edit");
    assert_eq!(ok(w.k().handle(&forget))["erased"], false);
    let c = w.component();
    assert_eq!(c["state"], "degraded", "{c}");
    let why = c["detail"].as_str().unwrap();
    assert!(why.contains("Not a directory"), "{why}");
    assert!(!why.contains(WORDS) && !why.contains("knowledge"), "{why}");
    fs::remove_file(&work).unwrap();
    fs::rename(&away, &work).unwrap();
    assert_eq!(w.holding(WORDS).len(), 1);
    assert_eq!(ok(w.k().handle(&forget))["erased"], true);
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
}

/// A kept edit does not lie about in the clear: the page moved aside goes at
/// the next build or start.
#[test]
fn a_start_clears_the_pages_moved_aside() {
    let mut w = world();
    w.concept("Tea", "normal");
    w.build();
    fs::write(w.page("Tea"), MINE).unwrap();
    w.build();
    assert_eq!(w.holding(WORDS).len(), 1);
    w.restart(Box::new(NoCrash), |_| ());
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.edit(&w.edits()[0]["projection_edit_id"])["text"], MINE);
    let r = w.build();
    assert_eq!((&r["written"], &r["unchanged"]), (&json!(0), &json!(2)));
}

/// A forget cut short after it committed is finished at the next start.
#[test]
fn a_forget_cut_short_is_finished_at_the_next_start() {
    let mut w = world();
    w.restart(Box::new(AtForget), |_| ());
    w.concept("Tea", "normal");
    w.build();
    fs::write(w.page("Tea"), MINE).unwrap();
    w.build();
    let unit = w.edits()[0]["deletion_unit_id"].clone();
    let lost = w.write(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}));
    assert!(lost.error.is_some());
    assert_eq!(w.holding(WORDS).len(), 1);
    w.restart(Box::new(NoCrash), |_| ());
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.edits()[0]["forgotten"], true);
    w.assert_consistent();
}

/// T01.16, preservation failure: while an edit cannot be kept, its page
/// stays; the others are still written.
#[test]
fn an_edit_that_cannot_be_kept_stays_where_it_is() {
    let w = world();
    w.concept("Tea", "normal");
    w.build();
    let page = w.page("Tea");
    fs::write(&page, MINE).unwrap();
    w.concept("Water", "normal");
    // content cannot be written while its key file is away
    let (key, away) = (
        kernel::master_key_path(&w.home()),
        w.dir.path().join("away"),
    );
    fs::rename(&key, &away).unwrap();
    for _ in 0..2 {
        let r = w.build();
        assert_eq!(
            (&r["edits_kept"], &r["blocked"]["count"]),
            (&json!(0), &json!(1))
        );
        assert_eq!(fs::read_to_string(&page).unwrap(), MINE);
    }
    assert!(w.page("Water").exists());
    assert!(w.edits().is_empty());
    let c = w.component();
    assert_eq!(c["state"], "degraded", "{c}");
    assert!(!c.to_string().contains("Tea"), "{c}");
    fs::rename(&away, &key).unwrap();
    let r = w.build();
    assert_eq!(
        (&r["edits_kept"], &r["blocked"]["count"]),
        (&json!(1), &json!(0))
    );
    let c = w.component();
    assert_eq!(
        (&c["state"], &c["detail"]),
        (&json!("healthy"), &json!("3 page(s)"))
    );
    w.assert_consistent();
}

/// An edit whose file is lost right after it was stored does not read back,
/// so the page is not replaced.
#[test]
fn an_edit_that_does_not_read_back_is_not_kept() {
    struct LoseTheFile(PathBuf);
    impl CrashHook for LoseTheFile {
        fn at(&self, point: CrashPoint, command: &str, _: Progress) -> Result<(), Crashed> {
            if point == CrashPoint::AfterCommit && command == command::PROJECTION_BUILD {
                for blob in fs::read_dir(&self.0).unwrap() {
                    fs::remove_file(blob.unwrap().path()).unwrap();
                }
            }
            Ok(())
        }
        fn is_armed(&self) -> bool {
            true
        }
    }
    let mut w = world();
    w.concept("Tea", "normal");
    w.build();
    let page = w.page("Tea");
    fs::write(&page, MINE).unwrap();
    let blobs = kernel::blob_dir(&w.home());
    w.restart(Box::new(LoseTheFile(blobs)), |_| ());
    let r = w.build();
    assert_eq!(
        (&r["edits_kept"], &r["blocked"]["count"]),
        (&json!(0), &json!(1)),
        "{r}"
    );
    assert_eq!(fs::read_to_string(&page).unwrap(), MINE);
}

/// Nor does one whose row was turned to another text, sound in itself.
#[test]
fn an_edit_that_reads_back_as_something_else_is_not_kept() {
    struct TurnTheRow(PathBuf);
    impl CrashHook for TurnTheRow {
        fn at(&self, point: CrashPoint, command: &str, _: Progress) -> Result<(), Crashed> {
            if point == CrashPoint::AfterCommit && command == command::PROJECTION_BUILD {
                rikuri_storage::rusqlite::Connection::open(&self.0)
                    .unwrap()
                    .execute_batch(
                        "UPDATE objects SET body = json_set(body, '$.edited',
                         json_extract(body, '$.base')) WHERE kind = 'pedit'",
                    )
                    .unwrap();
            }
            Ok(())
        }
        fn is_armed(&self) -> bool {
            true
        }
    }
    let mut w = world();
    w.build();
    let page = w.pages().join("Index.md");
    fs::write(&page, MINE).unwrap();
    let db = kernel::database_path(&w.home());
    w.restart(Box::new(TurnTheRow(db)), |_| ());
    let r = w.build();
    assert_eq!(r["edits_kept"], 0, "{r}");
    let why = r["blocked"]["first"][0]["reason"].as_str().unwrap();
    assert!(why.contains("does not read back"), "{why}");
    assert_eq!(fs::read_to_string(&page).unwrap(), MINE);
}

/// A build the disk refuses is a failure of the projection, not a refusal
/// of the request, which says nothing about the pages.
#[test]
fn health_tells_a_failed_build_from_a_refused_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = world();
    let k = open_with(&dir.path().join("home"), Box::new(NoCrash));
    let build = Request::new(command::PROJECTION_BUILD, json!({}));
    assert_eq!(code(&k.handle(&build)), "not_initialized");
    let fresh = w.k.replace(k);
    assert_eq!(w.component()["state"], "healthy");
    w.k = fresh;
    fs::create_dir_all(w.home().join("knowledge")).unwrap();
    fs::write(w.pages(), "a file").unwrap();
    assert_eq!(code(&w.k().handle(&build)), "storage_failure");
    let c = w.component();
    assert!(!c.to_string().contains("projection/"), "names a path: {c}");
    assert_eq!(
        (&c["state"], &c["last_success"]),
        (&json!("degraded"), &Value::Null)
    );
    fs::remove_file(w.pages()).unwrap();
    w.build();
    assert_eq!(w.component()["state"], "healthy");
}

/// T01.16, crash and retry: stopped at any point of keeping an edit, the
/// page is still the owner's, and the next build keeps the edit once.
#[test]
fn a_build_stopped_while_keeping_an_edit_keeps_it_once() {
    for &point in CrashPoint::ALL {
        let mut w = world();
        w.concept("Tea", "normal");
        w.build();
        let page = w.page("Tea");
        fs::write(&page, MINE).unwrap();
        let armed = Arc::new(AtomicBool::new(true));
        w.restart(Box::new(Once(point, armed.clone())), |_| ());
        let lost = w.read(command::PROJECTION_BUILD, json!({}));
        assert!(
            lost.error.is_some() && !armed.load(Ordering::SeqCst),
            "{point}"
        );
        assert_eq!(fs::read_to_string(&page).unwrap(), MINE, "{point}");
        w.restart(Box::new(NoCrash), |_| ());
        let r = w.build();
        assert_eq!(
            (&r["edits_kept"], &r["written"]),
            (&json!(1), &json!(1)),
            "{point}"
        );
        assert_eq!(w.edits().len(), 1, "{point}");
        assert_eq!(w.edit(&w.edits()[0]["projection_edit_id"])["text"], MINE);
        w.assert_consistent();
    }
}

#[test]
fn what_is_not_a_page_request_is_refused() {
    let w = world();
    for cmd in [command::PROJECTION_BUILD, command::PROJECTION_STATUS] {
        assert_eq!(code(&w.write(cmd, json!({}))), "invalid_request", "{cmd}");
        assert_eq!(code(&w.read(cmd, json!({"to": "/tmp"}))), "invalid_request");
    }
    let limit = |n: u32| w.read(command::PROJECTION_EDITS, json!({"limit": n}));
    assert_eq!(
        (code(&limit(0)), code(&limit(201))),
        ("invalid_request", "invalid_request")
    );
    let none = json!({"projection_edit_id": "pedit_01M3250V000000000000000004"});
    assert_eq!(code(&w.read(command::PROJECTION_EDIT, none)), "not_found");
    // before there is a space
    let dir = tempfile::tempdir().unwrap();
    let k = open_with(&dir.path().join("home"), Box::new(NoCrash));
    for cmd in [
        command::PROJECTION_BUILD,
        command::PROJECTION_STATUS,
        command::PROJECTION_EDITS,
    ] {
        assert_eq!(
            code(&k.handle(&Request::new(cmd, json!({})))),
            "not_initialized",
            "{cmd}"
        );
    }
}

/// Pages of a state that is in doubt would look like the truth.
#[test]
fn nothing_is_built_while_the_ledger_disagrees() {
    let mut w = world();
    let c = w.component();
    assert_eq!(c["detail"], "not used since the start");
    assert_eq!(c["state"], "healthy");
    w.concept("Tea", "normal");
    w.build();
    w.restart(Box::new(NoCrash), |w| {
        let db = rikuri_storage::rusqlite::Connection::open(kernel::database_path(&w.home()));
        db.unwrap()
            .execute_batch("UPDATE objects SET version = 9 WHERE kind = 'project'")
            .unwrap();
    });
    assert_eq!(
        code(&w.read(command::PROJECTION_BUILD, json!({}))),
        "quarantined"
    );
}

/// A stored edit that no event explains, or that differs from its event, is
/// found by the replay.
#[test]
fn a_kept_edit_that_history_does_not_explain_is_found() {
    for (sql, problem) in [
        (
            "UPDATE objects SET body = json_set(body, '$.privacy_class', 'normal'),
                                privacy_class = 'normal' WHERE kind = 'pedit'",
            "privacy_class",
        ),
        (
            "UPDATE objects SET updated_at_ms = 7 WHERE kind = 'pedit'",
            "updated_at",
        ),
        ("DELETE FROM objects WHERE kind = 'pedit'", "does not exist"),
    ] {
        let mut w = world();
        w.build();
        fs::write(w.pages().join("Index.md"), MINE).unwrap();
        w.build();
        w.restart(Box::new(NoCrash), |w| {
            let db = rikuri_storage::rusqlite::Connection::open(kernel::database_path(&w.home()));
            db.unwrap().execute_batch(sql).unwrap();
        });
        let problems = w.k().check_consistency().problems;
        assert!(
            problems
                .iter()
                .any(|p| p.contains(problem) && p.contains("pedit_")),
            "{problem}: {problems:?}"
        );
    }
}

/// The pages are the owner's alone.
#[test]
fn other_accounts_cannot_read_the_pages() {
    let w = world();
    w.concept("Tea", "normal");
    w.build();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&w.pages()), 0o700);
    assert_eq!(mode(&w.page("Tea")), 0o600);
}

/// Forgetting an edit that a stopped build kept but did not replace yet: the
/// page goes with it, and no later build keeps the words again.
#[test]
fn a_forgotten_edit_is_not_kept_again_from_its_page() {
    let mut w = world();
    w.concept("Tea", "normal");
    w.build();
    let page = w.page("Tea");
    let generated = fs::read_to_string(&page).unwrap();
    fs::write(&page, MINE).unwrap();
    let armed = Arc::new(AtomicBool::new(true));
    w.restart(Box::new(Once(CrashPoint::AfterCommit, armed)), |_| ());
    assert!(w.read(command::PROJECTION_BUILD, json!({})).error.is_some());
    w.restart(Box::new(NoCrash), |_| ());
    let unit = w.edits()[0]["deletion_unit_id"].clone();
    let forget = json!({"deletion_unit_id": unit});
    assert_eq!(ok(w.write(command::CONTENT_FORGET, forget))["erased"], true);
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    let r = w.build();
    assert_eq!((&r["edits_kept"], &r["written"]), (&json!(0), &json!(1)));
    assert_eq!(fs::read_to_string(&page).unwrap(), generated);
    w.assert_consistent();
}

/// The same when that forget is itself cut short: afterwards nobody could
/// tell the page.
#[test]
fn a_forget_cut_short_leaves_no_page_with_the_words() {
    let mut w = world();
    w.build();
    let page = w.pages().join("Index.md");
    fs::write(&page, MINE).unwrap();
    let armed = Arc::new(AtomicBool::new(true));
    w.restart(Box::new(Once(CrashPoint::AfterCommit, armed)), |_| ());
    let stopped = w.read(command::PROJECTION_BUILD, json!({}));
    assert!(stopped.error.is_some());
    w.restart(Box::new(AtForget), |_| ());
    let unit = w.edits()[0]["deletion_unit_id"].clone();
    let lost = w.write(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}));
    assert!(lost.error.is_some());
    w.restart(Box::new(NoCrash), |_| ());
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.build()["edits_kept"], 0);
}

/// What was typed on top of a forgotten edit was not forgotten: it stays, and
/// the answer and health say that the words may still be in a file.
#[test]
fn a_forget_says_when_a_changed_file_may_hold_the_words() {
    use std::io::Write;
    let more = "And one more line.\n";
    // in the page moved aside, by an editor that still had it open
    let w = world();
    w.concept("Tea", "normal");
    w.build();
    let page = w.page("Tea");
    fs::write(&page, MINE).unwrap();
    let mut open = fs::OpenOptions::new().append(true).open(&page).unwrap();
    w.build();
    open.write_all(more.as_bytes()).unwrap();
    let unit = w.edits()[0]["deletion_unit_id"].clone();
    let forget = Request::new(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}))
        .with_idempotency_key("forget-an-edit");
    let says_so = |w: &World| {
        assert_eq!(ok(w.k().handle(&forget))["erased"], false);
        assert_eq!(w.holding(WORDS).len(), 1);
        let c = w.component();
        assert_eq!(c["state"], "degraded", "{c}");
        assert!(!c.to_string().contains("Tea"), "{c}");
    };
    says_so(&w);
    // another build keeps it as what it is, a new edit, and says so
    assert_eq!(w.build()["edits_kept"], 1);
    let newest = w.edit(&w.edits()[0]["projection_edit_id"]);
    assert_eq!(newest["text"], json!(format!("{MINE}{more}")));
    assert_eq!(w.component()["state"], "healthy");
    assert_eq!(ok(w.k().handle(&forget))["erased"], true);

    // in the page itself, changed again before it was replaced
    let mut w = world();
    w.concept("Tea", "normal");
    w.build();
    let page = w.page("Tea");
    fs::write(&page, MINE).unwrap();
    let armed = Arc::new(AtomicBool::new(true));
    w.restart(Box::new(Once(CrashPoint::AfterCommit, armed)), |_| ());
    assert!(w.read(command::PROJECTION_BUILD, json!({})).error.is_some());
    fs::write(&page, format!("{MINE}{more}")).unwrap();
    let unit = w.edits()[0]["deletion_unit_id"].clone();
    let forget = Request::new(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}))
        .with_idempotency_key("forget-an-edit");
    assert_eq!(ok(w.k().handle(&forget))["erased"], false);
    assert_eq!(w.component()["state"], "degraded");
    assert_eq!(fs::read_to_string(&page).unwrap(), format!("{MINE}{more}"));
    fs::remove_file(&page).unwrap();
    assert_eq!(ok(w.k().handle(&forget))["erased"], true);
    assert_eq!(w.component()["state"], "healthy");
    // now that nobody knows the words any more, a strange file may hold them
    fs::write(w.pages().join("strange.md"), "?").unwrap();
    assert_eq!(ok(w.k().handle(&forget))["erased"], false);
}

/// The words of a forgotten edit, byte for byte at the edit's own place, go
/// whatever the manifest knows; elsewhere in the folder they are not touched,
/// and the answer says that they are there.
#[test]
fn a_forgotten_edit_is_looked_for_whatever_the_manifest_says() {
    type Change = fn(&World, &Path);
    let gone: Change = |w, page| {
        // the page is no longer one: the concept was merged
        let other = w.concept("Other", "normal");
        let tea = ok(w.read(command::CONCEPT_FIND, json!({"text": "Tea"})));
        let tea = tea["concepts"][0]["id"].clone();
        ok(w.write(command::CONCEPT_MERGE, json!({"from": tea, "into": other})));
        w.build();
        fs::write(page, MINE).unwrap();
    };
    let lost: Change = |w, page| {
        fs::write(page, MINE).unwrap();
        fs::remove_file(w.home().join("knowledge/projection.json")).unwrap();
    };
    let damaged: Change = |w, page| {
        fs::write(page, MINE).unwrap();
        fs::write(w.home().join("knowledge/projection.json"), "{").unwrap();
    };
    let copied: Change = |w, _| {
        let words = format!("My notes\n{MINE}and so on");
        fs::write(w.pages().join("claims/copy.md"), words).unwrap();
    };
    let on_top: Change = |w, page| {
        fs::write(page, format!("{MINE} and more")).unwrap();
        fs::write(w.home().join("knowledge/projection.json"), "{").unwrap();
    };
    for (name, change, erased) in [
        ("gone", gone, true),
        ("lost", lost, true),
        ("damaged", damaged, true),
        ("copied", copied, false),
        ("on top", on_top, false),
    ] {
        let w = world();
        w.concept("Tea", "normal");
        w.build();
        let page = w.page("Tea");
        fs::write(&page, MINE).unwrap();
        w.build();
        // somebody's own file there is no reason to doubt
        fs::write(w.pages().join("shopping.md"), "Milk").unwrap();
        change(&w, &page);
        let unit = w.edits()[0]["deletion_unit_id"].clone();
        let r = ok(w.write(command::CONTENT_FORGET, json!({"deletion_unit_id": unit})));
        assert_eq!(r["erased"], erased, "{name}");
        assert_eq!(w.holding(WORDS).len(), usize::from(!erased), "{name}");
        let state = if erased { "healthy" } else { "degraded" };
        assert_eq!(w.component()["state"], state, "{name}");
        assert!(w.pages().join("shopping.md").exists());
    }
}

#[test]
fn chats_and_notes_are_pages_too() {
    let w = world();
    let chat = w.chat("oolong 烏龍");
    let note = w.note("Harbour", "- ships\n- gulls");
    let secret = json!({"kind": "markdown_note", "text": "under the oak", "title": "Gold",
                        "privacy_class": "secret"});
    ok(w.write(command::SOURCE_CAPTURE, secret));
    assert_eq!(w.status()["outdated"], 3);
    let events = w.events();
    let r = w.build();
    assert_eq!(
        (&r["written"], &r["withheld_as_secret"]),
        (&json!(3), &json!(1)),
        "{r}"
    );
    let page = fs::read_to_string(w.only("chats")).unwrap();
    assert!(page.contains(&format!("\nid: {}\n", chat["source_id"].as_str().unwrap())));
    assert!(page.contains("\n# On oolong 烏龍\n") && page.contains("\n> What of oolong 烏龍?\n"));
    let page = fs::read_to_string(w.only("notes")).unwrap();
    assert!(page.contains(&format!("\nid: {}\n", note["source_id"].as_str().unwrap())));
    assert!(page.contains("\n> \\- ships\\\n> \\- gulls\n"), "{page}");
    assert_eq!(w.holding("oak"), Vec::<PathBuf>::new());
    assert_eq!(w.events(), events, "building pages changed the ledger");
    assert_eq!(w.build()["unchanged"], 3);
    w.assert_consistent();
}

/// ADR 0022 §4: what went out does not come in. Every kind of page is
/// refused, the index too, one that was changed, and one among real notes;
/// and nothing of such an import is stored.
#[test]
fn a_generated_page_does_not_come_back_as_a_note() {
    let w = world();
    let concept = w.concept("Harbour", "normal");
    let params = json!({"text": "The harbour floods.", "claim_type": "fact",
                        "subjects": [concept]});
    ok(w.write(command::CLAIM_CREATE, params));
    w.chat(WORDS);
    w.note("Gulls", "They nest late.");
    w.build();
    let (mut pages, mut dirs) = (vec![], vec![w.pages()]);
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => dirs.push(path),
                false => pages.push(fs::read_to_string(path).unwrap()),
            }
        }
    }
    assert_eq!(pages.len(), 5, "index, concept, claim, chat, note");
    let changed = format!("{}\nMine: oolong.\n", pages[0]);
    pages.push(changed);
    let import = |notes: &[(&str, &str)]| {
        let files: Vec<_> = notes
            .iter()
            .map(|(path, text)| PayloadFile {
                path: (*path).into(),
                bytes: text.as_bytes(),
            })
            .collect();
        let payload = payload::join(&files).unwrap();
        w.n.set(w.n.get() + 1);
        let key = format!("projection-{:06}", w.n.get());
        let params = json!({"importer": "markdown"});
        let mut req = Request::new(command::IMPORT_RUN, params).with_idempotency_key(&key);
        req.payload_bytes = Some(payload.len().try_into().unwrap());
        w.k().handle_with(&req, &payload)
    };
    let sources = || ok(w.read(command::SOURCE_LIST, json!({})));
    let before = (w.events(), sources());
    for page in &pages {
        let r = import(&[("Home/Own.md", "mine"), ("Home/Page.md", page)]);
        let e = r.error.expect(page);
        assert_eq!(e.details["import"], "not_recognized", "{page}");
        assert_eq!(e.details["item"], 1, "{page}");
    }
    assert_eq!(
        (w.events(), sources()),
        before,
        "a refused import left something"
    );
    ok(import(&[("Home/Own.md", "mine")]));
    w.assert_consistent();
}

/// T01.09 and T01.16: with a chat goes its page, the copy of it that was
/// moved aside, and what the owner changed on it; and nothing else.
#[test]
fn a_forgotten_chat_is_gone_everywhere() {
    let mut w = world();
    let chat = w.chat(WORDS);
    let note = w.note("Harbour", "ships");
    w.build();
    for (folder, words) in [("chats", MINE), ("chats", "just mine"), ("notes", "gulls")] {
        fs::write(w.only(folder), words).unwrap();
        assert_eq!(w.build()["edits_kept"], 1);
    }
    w.build();
    // kept before, by a build that was stopped before it replaced the page
    fs::write(w.only("chats"), "just mine").unwrap();
    let events = w.events().len();

    let unit = &chat["deletion_unit_id"];
    let r = ok(w.write(command::CONTENT_FORGET, json!({"deletion_unit_id": unit})));
    assert_eq!(
        (&r["erased"], &r["edits_forgotten"], &r["still_in"]),
        (&json!(true), &json!(2), &Value::Null),
        "{r}"
    );
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.holding("just mine"), Vec::<PathBuf>::new());
    assert_eq!(w.component()["state"], "healthy");
    let now = w.events();
    let [event] = &now[events..] else {
        panic!("one event")
    };
    // the chat's title, original and message; and of each edit two texts
    assert_eq!(
        (&r["items"], &event["metadata"]),
        (&json!(7), &json!({"items": 7}))
    );
    let units = event["subject_ids"].as_array().unwrap();
    assert_eq!((units.len(), &units[0]), (3, unit));
    let kept: Vec<_> = w
        .edits()
        .iter()
        .map(|e| (e["page"].clone(), e["forgotten"].clone()))
        .collect();
    let (chat, note) = (chat["source_id"].clone(), note["source_id"].clone());
    let expected = [
        (note, json!(false)),
        (chat.clone(), json!(true)),
        (chat, json!(true)),
    ];
    assert_eq!(kept, expected);
    // the rest is as it was, but for the index: there are no chats left
    let r = w.build();
    let counts = ["unchanged", "written", "removed", "edits_kept"].map(|c| r[c].clone());
    assert_eq!(json!(counts), json!([1, 1, 0, 0]), "{r}");
    w.assert_consistent();
    w.restart(Box::new(NoCrash), |_| ());
    w.assert_consistent();
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
}

/// Cut short after it committed: a start finishes it, or the next build.
#[test]
fn a_forgotten_chat_leaves_the_folder_at_the_next_start() {
    let mut w = world();
    w.restart(Box::new(AtForget), |_| ());
    let chat = w.chat(WORDS);
    w.build();
    let unit = json!({"deletion_unit_id": chat["deletion_unit_id"]});
    assert!(w.write(command::CONTENT_FORGET, unit).error.is_some());
    assert_eq!(w.holding(WORDS).len(), 2, "the page and the manifest");
    let folder = w.home().join("knowledge");
    let copy = w.dir.path().join("copy");
    assert!(
        std::process::Command::new("cp")
            .arg("-a")
            .args([&folder, &copy])
            .status()
            .unwrap()
            .success()
    );
    w.restart(Box::new(NoCrash), |_| ());
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.component()["state"], "healthy");

    // as when the start could not
    fs::remove_dir_all(&folder).unwrap();
    fs::rename(&copy, &folder).unwrap();
    assert_eq!(w.holding(WORDS).len(), 2);
    let r = w.build();
    assert_eq!((&r["edits_kept"], &r["unchanged"]), (&json!(0), &json!(0)));
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
}

#[test]
fn a_start_that_cannot_finish_a_forget_says_so() {
    let mut w = world();
    let chat = w.chat(WORDS);
    w.build();
    let manifest = w.home().join("knowledge/projection.json");
    w.restart(Box::new(AtForget), |_| ());
    let unit = json!({"deletion_unit_id": chat["deletion_unit_id"]});
    assert!(w.write(command::CONTENT_FORGET, unit).error.is_some());
    w.restart(Box::new(NoCrash), |_| {
        fs::remove_file(&manifest).unwrap();
        fs::create_dir(&manifest).unwrap();
    });
    let c = w.component();
    assert_eq!(c["state"], "degraded", "{c}");
    assert!(!c.to_string().contains("projection.json"), "{c}");
}

/// A page the owner changed is theirs. It stays, the answer names it and does
/// not say it is erased, and so does every build until it is gone.
#[test]
fn a_changed_page_of_a_forgotten_chat_stays_and_is_named() {
    let mut w = world();
    let chat = w.chat(WORDS);
    w.build();
    let page = w.only("chats");
    let mine = format!("{}\nand mine\n", fs::read_to_string(&page).unwrap());
    fs::write(&page, &mine).unwrap();
    let path = format!("chats/{}", page.file_name().unwrap().to_str().unwrap());
    let forget = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": chat["deletion_unit_id"]}),
    )
    .with_idempotency_key("forget-a-chat");
    let r = ok(w.k().handle(&forget));
    assert_eq!(r["erased"], false);
    assert_eq!(r["still_in"], json!({"count": 1, "first": [path]}));
    assert_eq!(fs::read_to_string(&page).unwrap(), mine);
    assert_eq!(w.holding(WORDS), std::slice::from_ref(&page));
    for restart in [false, true] {
        if restart {
            w.restart(Box::new(NoCrash), |_| ());
        }
        let c = w.component();
        assert_eq!(c["state"], "degraded", "{c}");
        assert!(!c.to_string().contains(WORDS), "{c}");
    }
    for answer in [w.status(), w.build(), w.build()] {
        assert_eq!(answer["blocked"]["count"], 1, "{answer}");
        assert_eq!(answer["blocked"]["first"][0]["path"], json!(path));
        assert_eq!(answer["unknown"]["count"], 0, "{answer}");
    }
    assert_eq!(w.component()["state"], "degraded");
    assert_eq!(w.edits().len(), 0, "kept nothing that was forgotten");
    assert_eq!(fs::read_to_string(&page).unwrap(), mine);
    fs::remove_file(&page).unwrap();
    let r = ok(w.k().handle(&forget));
    assert_eq!((&r["erased"], &r["still_in"]), (&json!(true), &Value::Null));
    assert_eq!(w.build()["blocked"]["count"], 0);
    assert_eq!(w.component()["state"], "healthy");
    w.assert_consistent();
}

/// A file moved aside that an editor wrote to since is named once.
#[test]
fn every_file_that_may_hold_a_forgotten_chat_is_named_once() {
    let w = world();
    let chat = w.chat(WORDS);
    w.build();
    let page = w.only("chats");
    fs::write(&page, "mine\n").unwrap();
    w.build();
    let work = w.home().join("knowledge/projection-work");
    let aside = fs::read_dir(&work).unwrap().next().unwrap().unwrap().path();
    let id = chat["source_id"].as_str().unwrap();
    fs::write(&aside, format!("more of {id}")).unwrap();
    fs::write(&page, format!("mine of {id}")).unwrap();
    let unit = json!({"deletion_unit_id": chat["deletion_unit_id"]});
    let r = ok(w.write(command::CONTENT_FORGET, unit));
    assert_eq!(r["still_in"]["count"], 2, "{r}");
    let r = w.build();
    let named = r["blocked"]["first"].as_array().unwrap().iter();
    let named: std::collections::BTreeSet<_> = named
        .map(|b| b["path"].as_str().unwrap().to_owned())
        .collect();
    let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_owned();
    let expected = [
        format!("../projection-work/{}", name(&aside)),
        format!("chats/{}", name(&page)),
    ];
    assert_eq!(
        (named, &r["blocked"]["count"]),
        (expected.into(), &json!(2))
    );
}

/// The answer speaks for the kept edits too: one whose file cannot be removed
/// is not erased yet.
#[test]
fn a_chat_is_not_erased_while_an_edit_of_its_page_is_not() {
    let w = world();
    let chat = w.chat(WORDS);
    w.build();
    fs::write(w.only("chats"), MINE).unwrap();
    w.build();
    let kept = w.events().pop().unwrap();
    let text = kept["result_refs"][1].as_str().unwrap();
    let blobs = w.home().join("content/encrypted-blobs");
    let files = fs::read_dir(blobs).unwrap().map(|e| e.unwrap().path());
    let file = files
        .into_iter()
        .find(|p| p.to_str().unwrap().contains(text))
        .unwrap();
    fs::remove_file(&file).unwrap();
    fs::create_dir_all(file.join("in the way")).unwrap();
    let forget = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": chat["deletion_unit_id"]}),
    )
    .with_idempotency_key("forget-a-chat");
    assert_eq!(ok(w.k().handle(&forget))["erased"], false);
}

/// Asking again changes nothing while the changed page is there, even one
/// that says nowhere what it was, and also when the first try was cut short.
#[test]
fn a_forget_asked_again_does_not_say_erased_too_soon() {
    for cut in [false, true] {
        let mut w = world();
        let chat = w.chat(WORDS);
        w.build();
        let page = w.only("chats");
        fs::write(&page, MINE).unwrap();
        let forget = Request::new(
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": chat["deletion_unit_id"]}),
        )
        .with_idempotency_key("forget-a-chat");
        if cut {
            w.restart(Box::new(AtForget), |_| ());
            assert!(w.k().handle(&forget).error.is_some());
            w.restart(Box::new(NoCrash), |_| ());
        }
        for _ in 0..3 {
            let r = ok(w.k().handle(&forget));
            assert_eq!(
                (&r["erased"], &r["still_in"]["count"]),
                (&json!(false), &json!(1))
            );
            assert_eq!(w.component()["state"], "degraded");
            assert_eq!(w.build()["blocked"]["count"], 1);
        }
        assert_eq!(fs::read_to_string(&page).unwrap(), MINE);
        fs::remove_file(&page).unwrap();
        assert_eq!(ok(w.k().handle(&forget))["erased"], true);
    }
}

/// S01.10: with a concept goes its page, what other pages said of it, and
/// what the owner changed on its page. What they changed on another page is
/// theirs, and is listed if it names the concept.
#[test]
fn a_forgotten_concept_is_gone_from_every_page() {
    let mut w = world();
    let (gone, stays) = neighbours(&w);
    let own = w.page(WORDS);
    fs::write(&own, "just mine").unwrap();
    let harbour = w.page("Harbour");
    let before = fs::read_to_string(&harbour).unwrap();
    assert!(before.contains(WORDS), "the neighbour links to it");
    assert_eq!(w.build()["edits_kept"], 1);
    // one more, and one that was forgotten already
    for text in ["just mine too", "gone before"] {
        fs::write(&own, text).unwrap();
        assert_eq!(w.build()["edits_kept"], 1);
    }
    let unit = json!({"deletion_unit_id": w.edits()[0]["deletion_unit_id"]});
    ok(w.write(command::CONTENT_FORGET, unit));

    let r = ok(w.write(command::CONCEPT_FORGET, json!({"concept_id": gone})));
    let said = ["erased", "edits_forgotten", "still_in", "edits_left"].map(|f| r[f].clone());
    assert_eq!(json!(said), json!([true, 2, null, null]), "{r}");
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.holding("just mine"), Vec::<PathBuf>::new());
    assert!(harbour.exists());
    assert_eq!(w.edits()[0]["forgotten"], true);
    let c = w.component();
    assert_eq!(c["state"], "healthy", "{c}");
    let r = w.build();
    let counts = ["written", "removed", "edits_kept"].map(|c| r[c].clone());
    assert_eq!(json!(counts), json!([0, 0, 0]), "{r}");
    w.assert_consistent();
    ok(w.read(command::CONCEPT_SHOW, json!({"concept_id": stays})));
    w.restart(Box::new(NoCrash), |_| ());
    w.assert_consistent();
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
}

/// Who never asked for pages does not get them by forgetting.
#[test]
fn a_forget_makes_no_pages_where_there_were_none() {
    let w = world();
    let gone = w.concept(WORDS, "normal");
    w.concept("Harbour", "normal");
    let r = ok(w.write(command::CONCEPT_FORGET, json!({"concept_id": gone})));
    assert_eq!(r["erased"], true);
    assert!(!w.pages().exists());
}

#[test]
fn an_edit_of_another_page_that_names_the_concept_is_listed() {
    let w = world();
    let (gone, _) = neighbours(&w);
    let harbour = w.page("Harbour");
    let text = format!("{}\nmy gulls\n", fs::read_to_string(&harbour).unwrap());
    fs::write(&harbour, text).unwrap();
    assert_eq!(w.build()["edits_kept"], 1);
    let edit = w.edits()[0].clone();
    let forget = Request::new(command::CONCEPT_FORGET, json!({"concept_id": gone}))
        .with_idempotency_key("forget-a-concept");
    let r = ok(w.k().handle(&forget));
    assert_eq!(
        (&r["erased"], &r["edits_forgotten"]),
        (&json!(true), &json!(0))
    );
    assert_eq!(r["edits_left"]["count"], 1, "{r}");
    let listed = r["edits_left"]["first"][0].to_string();
    assert!(
        listed.contains(edit["projection_edit_id"].as_str().unwrap()),
        "{r}"
    );
    // forgotten too, a retry no longer lists it
    let unit = json!({"deletion_unit_id": edit["deletion_unit_id"]});
    ok(w.write(command::CONTENT_FORGET, unit));
    let r = ok(w.k().handle(&forget));
    assert_eq!(r["edits_left"], Value::Null, "{r}");
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
}

/// Cut short after it committed: a start finishes it, also on the pages that
/// only mention the concept.
#[test]
fn a_forgotten_concept_leaves_the_pages_at_the_next_start() {
    let mut w = world();
    let (gone, _) = neighbours(&w);
    w.restart(Box::new(AtForget), |_| ());
    let r = w.write(command::CONCEPT_FORGET, json!({"concept_id": gone}));
    assert!(r.error.is_some());
    assert_ne!(w.holding(WORDS), Vec::<PathBuf>::new());
    w.restart(Box::new(NoCrash), |_| ());
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    assert_eq!(w.component()["state"], "healthy");
    w.assert_consistent();
}

/// A page the owner changed stays theirs: named, not called erased, and not
/// kept as an edit of what is gone.
#[test]
fn a_changed_page_of_a_forgotten_concept_stays_and_is_named() {
    let w = world();
    let (gone, _) = neighbours(&w);
    let own = w.page(WORDS);
    let mine = format!("{}\nand mine\n", fs::read_to_string(&own).unwrap());
    fs::write(&own, &mine).unwrap();
    let forget = Request::new(command::CONCEPT_FORGET, json!({"concept_id": gone}))
        .with_idempotency_key("forget-a-concept");
    let r = ok(w.k().handle(&forget));
    assert_eq!(
        (&r["erased"], &r["still_in"]["count"]),
        (&json!(false), &json!(1)),
        "{r}"
    );
    assert_eq!(w.component()["state"], "degraded");
    assert_eq!(w.build()["edits_kept"], 0);
    assert_eq!(fs::read_to_string(&own).unwrap(), mine);
    assert_eq!(w.holding(WORDS), std::slice::from_ref(&own));
    fs::remove_file(&own).unwrap();
    assert_eq!(ok(w.k().handle(&forget))["erased"], true);
    w.build();
    assert_eq!(w.component()["state"], "healthy");
}

/// The owner changed the page of the neighbour and has not built since: their
/// words are kept before Rikuri's own are taken off it.
#[test]
fn a_changed_page_that_mentions_the_concept_is_kept_first() {
    let w = world();
    let (gone, _) = neighbours(&w);
    let harbour = w.page("Harbour");
    let text = format!("{}\nmy gulls\n", fs::read_to_string(&harbour).unwrap());
    fs::write(&harbour, text).unwrap();
    let r = ok(w.write(command::CONCEPT_FORGET, json!({"concept_id": gone})));
    assert_eq!(r["erased"], true, "{r}");
    assert_eq!(r["edits_left"]["count"], 1, "{r}");
    assert_eq!(w.edits().len(), 1);
    let kept = w.edit(&w.edits()[0]["projection_edit_id"]);
    assert!(kept.to_string().contains("my gulls"), "{kept}");
    assert_eq!(w.holding(WORDS), Vec::<PathBuf>::new());
    w.assert_consistent();
}

/// A claim's page names the chat or note it rests on without its words, so
/// when that is forgotten the page is no suspect: neither as Rikuri wrote it,
/// nor moved aside, nor changed by the owner.
#[test]
fn a_page_that_names_forgotten_evidence_raises_no_alarm() {
    let w = world();
    let note = w.note("Plans", WORDS);
    let params = json!({"text": "It floats.", "claim_type": "fact"});
    let claim = ok(w.write(command::CLAIM_CREATE, params))["claim_id"].clone();
    let link = json!({"relation_type": "supports", "from": note["source_id"], "to": claim});
    ok(w.write(command::RELATION_CREATE, link));
    w.build();
    let page = w.only("claims");
    let written = fs::read_to_string(&page).unwrap();
    assert!(written.contains("a note (`rel_"), "{written}");
    fs::write(&page, format!("{written}\nMine.\n")).unwrap();
    let unit = json!({"deletion_unit_id": note["deletion_unit_id"]});
    let done = ok(w.write(command::CONTENT_FORGET, unit));
    assert_eq!(done["erased"], true, "{done}");
    for kept in [1, 0] {
        let built = w.build();
        assert_eq!(built["blocked"]["count"], 0, "{built}");
        assert_eq!(built["edits_kept"], kept, "{built}");
        assert_eq!(w.component()["state"], "healthy");
    }
    let now = fs::read_to_string(&page).unwrap();
    assert!(now.contains("a note that was forgotten (`rel_"), "{now}");
}
