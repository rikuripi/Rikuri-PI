//! Backups through the real `rikurid backup` and `rikurid restore` (Stage
//! Plan S01.10, S01.11; T01.09 to T01.13, T01.15; ADR 0014): everything comes
//! back, what was forgotten does not, and whatever is wrong with a backup or
//! its record is refused without touching anything.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, PoisonError};

use proptest::prelude::*;
use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, Response, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikuri_storage::rusqlite;
use rikurid::crash::NoCrash;
use rikurid::{Idempotency, Kernel, KernelConfig, kernel};
use serde_json::{Value, json};

#[cfg(test)]
mod support {
    use super::*;

    pub const RECORD: &str = "forgotten.rikuri";

    pub fn ok(r: Response) -> Value {
        assert!(r.error.is_none(), "refused: {r:?}");
        r.result.unwrap_or(Value::Null)
    }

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
        .unwrap()
    }

    pub fn read(k: &Kernel, cmd: &str, params: Value) -> Value {
        ok(k.handle(&Request::new(cmd, params)))
    }

    pub fn component(k: &Kernel) -> Value {
        let h = read(k, command::SYSTEM_HEALTH, json!({}));
        let mut all = h["components"].as_array().unwrap().iter();
        all.find(|c| c["component"] == "backup").unwrap().clone()
    }

    /// All state, every event, and what search finds.
    pub fn everything(k: &Kernel) -> Value {
        json!([
            read(k, command::STATE_SHOW, json!({})),
            read(k, command::LEDGER_TAIL, json!({"limit": 1000})),
            read(k, command::SOURCE_LIST, json!({})),
            read(k, command::CONCEPT_LIST, json!({})),
            read(k, command::CLAIM_LIST, json!({})),
            read(k, command::PROJECT_LIST, json!({})),
            read(k, command::PROJECTION_EDITS, json!({})),
            read(k, command::GRANT_LIST, json!({})),
            read(k, command::IDEA_LIST, json!({})),
            read(k, command::ARTIFACT_LIST, json!({})),
        ])
    }

    pub struct World {
        pub dir: tempfile::TempDir,
        n: std::cell::Cell<u32>,
        _alone: MutexGuard<'static, ()>,
    }

    /// Held by each test: a program started by one test briefly inherits the
    /// store locks another test's thread has open, which then look taken.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// A stopped home with a space, a saved spare key and a backup folder.
    pub fn world() -> World {
        let w = World {
            _alone: ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner),
            dir: tempfile::tempdir().unwrap(),
            n: 0.into(),
        };
        let k = open(&w.home());
        read(&k, command::SYSTEM_INIT, json!({}));
        w.write(&k, command::SPACE_CREATE, json!({"name": "P"}));
        drop(k);
        fs::create_dir(w.folder()).unwrap();
        fs::create_dir(w.dir.path().join("safe")).unwrap();
        w.good(&["key", "save", w.spare().to_str().unwrap()]);
        w
    }

    impl World {
        pub fn home(&self) -> PathBuf {
            self.dir.path().join("home")
        }
        pub fn folder(&self) -> PathBuf {
            self.dir.path().join("stick")
        }
        pub fn spare(&self) -> PathBuf {
            self.dir.path().join("safe/spare.txt")
        }
        pub fn write(&self, k: &Kernel, cmd: &str, params: Value) -> Value {
            self.n.set(self.n.get() + 1);
            let key = format!("backup-{:06}", self.n.get());
            ok(k.handle(&Request::new(cmd, params).with_idempotency_key(&key)))
        }
        pub fn put(&self, k: &Kernel, text: &str) -> Value {
            self.write(k, command::CONTENT_PUT, json!({"text": text}))
        }
        pub fn save(&self, k: &Kernel, name: &str, bytes: &[u8]) -> Value {
            let file = PayloadFile {
                path: name.into(),
                bytes,
            };
            let sent = payload::join(&[file]).unwrap();
            self.n.set(self.n.get() + 1);
            let key = format!("backup-{:06}", self.n.get());
            let mut req = Request::new(command::ARTIFACT_SAVE, json!({}));
            req.payload_bytes = Some(sent.len().try_into().unwrap());
            ok(k.handle_with(&req.with_idempotency_key(&key), &sent))
        }
        pub fn forget(&self, k: &Kernel, stored: &Value) -> Value {
            let unit = json!({"deletion_unit_id": stored["deletion_unit_id"]});
            self.write(k, command::CONTENT_FORGET, unit)
        }
        pub fn run(&self, args: &[&str]) -> Output {
            Command::new(env!("CARGO_BIN_EXE_rikurid"))
                .arg("--home")
                .arg(self.home())
                .args(args)
                .output()
                .unwrap()
        }
        pub fn good(&self, args: &[&str]) -> String {
            let out = self.run(args);
            assert!(out.status.success(), "{args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        }
        pub fn refused(&self, args: &[&str], reason: &str) -> String {
            let out = self.run(args);
            let err = String::from_utf8(out.stderr).unwrap();
            assert!(!out.status.success(), "{args:?} worked");
            assert!(err.contains(reason), "expected {reason:?} in {err}");
            err
        }
        /// Makes a backup and gives its directory.
        pub fn backup(&self) -> PathBuf {
            let before: BTreeSet<_> = self.backups().into_iter().collect();
            self.good(&["backup", self.folder().to_str().unwrap()]);
            let new: Vec<_> = self
                .backups()
                .into_iter()
                .filter(|b| !before.contains(b))
                .collect();
            assert_eq!(new.len(), 1);
            new[0].clone()
        }
        pub fn backups(&self) -> Vec<PathBuf> {
            fs::read_dir(self.folder())
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.is_dir())
                .collect()
        }
        pub fn restore_args<'a>(
            &self,
            flags: &[&'a str],
            backup: &'a Path,
            spare: &'a Path,
        ) -> Vec<&'a str> {
            let mut args = vec!["restore"];
            args.extend(flags);
            args.extend([backup.to_str().unwrap(), spare.to_str().unwrap()]);
            args
        }
        pub fn restore(&self, backup: &Path) -> String {
            let said = self.good(&self.restore_args(&[], backup, &self.spare()));
            self.no_leftovers();
            said
        }
        /// A restore of `backup` with `flags` fails for `reason` and leaves
        /// neither a home nor anything half made.
        pub fn no_restore(&self, flags: &[&str], backup: &Path, reason: &str) -> String {
            let said = self.refused(&self.restore_args(flags, backup, &self.spare()), reason);
            assert!(!self.home().exists(), "a home was made");
            self.no_leftovers();
            said
        }
        pub fn no_leftovers(&self) {
            for entry in fs::read_dir(self.dir.path()).unwrap() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                assert!(!name.starts_with("home."), "left {name}");
            }
            assert!(!self.home().join(".restore").exists());
        }
        /// The computer is lost.
        pub fn wipe(&self) {
            fs::remove_dir_all(self.home()).unwrap();
        }
        /// `stored` is `text` again, or gone.
        pub fn assert_text(&self, k: &Kernel, stored: &Value, text: Option<&str>) {
            let id = json!({"content_id": stored["content_id"]});
            let r = k.handle(&Request::new(command::CONTENT_SHOW, id));
            match text {
                Some(text) => assert_eq!(ok(r)["text"], text),
                None => assert_eq!(
                    r.error.map(|e| e.code.as_str().to_owned()).as_deref(),
                    Some("invalid_state")
                ),
            }
        }
    }

    pub fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let (mut found, mut dirs) = (vec![], vec![dir.to_path_buf()]);
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    found.push((path.clone(), fs::read(&path).unwrap()));
                }
            }
        }
        found.sort();
        found
    }

    pub fn holds(bytes: &[u8], what: &[u8]) -> bool {
        bytes.windows(what.len()).any(|w| w == what)
    }

    pub fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let to = to.join(path.file_name().unwrap());
            if path.is_dir() {
                copy(&path, &to);
            } else {
                fs::copy(&path, &to).unwrap();
            }
        }
    }
}
use support::*;

#[cfg(test)]
#[path = "backup_service/orders.rs"]
mod orders;

/// T01.09, T01.13: one of every kind of thing, and it is all the same after.
#[test]
fn everything_comes_back() {
    let w = world();
    let k = open(&w.home());
    let word = "zanzibar";
    let text = w.put(&k, &format!("a text on {word}"));
    let chat = w.write(
        &k,
        command::SOURCE_CAPTURE,
        json!({"kind": "chatgpt_conversation", "text": "{}", "title": format!("On {word}")}),
    );
    let message = w.write(
        &k,
        command::MESSAGE_ADD,
        json!({"conversation_id": chat["conversation_id"], "role": "user",
               "source_version_id": chat["source_version_id"],
               "text": format!("What of {word}?")}),
    );
    let mut concepts = vec![];
    for label in ["Boats", "Harbours"] {
        let params = json!({"label": label, "privacy_class": "normal"});
        concepts.push(w.write(&k, command::CONCEPT_CREATE, params)["concept_id"].clone());
    }
    let params = json!({"relation_type": "part_of", "from": concepts[0], "to": concepts[1]});
    let relation = w.write(&k, command::RELATION_CREATE, params);
    let relation = json!({"relation_id": relation["relation_id"]});
    let shown = read(&k, command::RELATION_SHOW, relation.clone());
    let params = json!({"text": "Boats float.", "claim_type": "fact", "subjects": concepts});
    w.write(&k, command::CLAIM_CREATE, params);
    w.write(&k, command::PROJECT_CREATE, json!({"name": "Fleet"}));
    let task = w.write(&k, command::TASK_CREATE, json!({"title": "Sail"}));
    // an idea that was marked
    let idea = json!({"text": format!("a boat for {word}")});
    let idea = w.write(&k, command::IDEA_CAPTURE, idea);
    let params = json!({"idea_id": idea["idea_id"], "state": "promising"});
    w.write(&k, command::IDEA_MARK, params);
    let file = w.save(&k, &format!("{word}.png"), b"\x89PNG\0");
    // one grant stands and one was taken back
    let params = json!({"recipient_kind": "person", "uses": ["read"], "until_revoked": true,
        "recipient": "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV", "objects": concepts});
    w.write(&k, command::GRANT_CREATE, params.clone());
    let taken = w.write(&k, command::GRANT_CREATE, params);
    let taken = json!({"grant_id": taken["grant_id"]});
    w.write(&k, command::GRANT_REVOKE, taken);
    // an edited page is kept as an edit
    read(&k, command::PROJECTION_BUILD, json!({}));
    let page = files(&w.home().join("knowledge/projection/concepts"))[0]
        .0
        .clone();
    let edited = format!(
        "{}\nmy own {word} words\n",
        fs::read_to_string(&page).unwrap()
    );
    fs::write(&page, edited).unwrap();
    read(&k, command::PROJECTION_BUILD, json!({}));
    let before = everything(&k);
    let found = read(&k, command::SEARCH_RUN, json!({"query": word}));
    assert!(!found["hits"].as_array().unwrap().is_empty(), "{found}");
    assert_eq!(before[6]["edits"].as_array().unwrap().len(), 1);
    assert_ne!(before.to_string().find("Fleet"), None);
    assert_eq!(before[7]["grants"].as_array().unwrap().len(), 2);
    assert_eq!(before[8]["ideas"][0]["begins"], "a boat for zanzibar");
    assert_eq!(before[9]["artifacts"][0]["name"], "zanzibar.png");
    let file = json!({"artifact_id": file["artifact_id"]});
    let kept = read(&k, command::ARTIFACT_READ, file.clone());
    assert_eq!(kept["bytes"], 5);
    let health = component(&k);
    assert_eq!(health["state"], "healthy", "{health}");
    assert!(
        health["detail"]
            .as_str()
            .unwrap()
            .contains("no backup was ever made")
    );
    drop(k);

    let dir = w.backup();
    // sealed: no word of it, whether content, title or label, can be read
    for (path, bytes) in files(&w.folder()) {
        for secret in [
            word,
            "Boats",
            "Harbours",
            "Sail",
            "Fleet",
            "float",
            "SQLite format",
        ] {
            assert!(!holds(&bytes, secret.as_bytes()), "{secret} is in {path:?}");
        }
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{path:?}");
    }
    let detail = component(&open(&w.home()))["detail"].clone();
    assert!(
        detail.as_str().unwrap().starts_with("last backup 20"),
        "{detail}"
    );

    w.wipe();
    let said = w.restore(&dir);
    assert!(said.contains("9 text(s)"), "{said}");
    assert!(!said.contains("other folder"), "{said}");
    assert!(
        said.contains("from the backup of 20") && said.contains(" UTC"),
        "{said}"
    );
    assert!(said.contains("rikuri projection build"), "{said}");
    assert!(said.contains("0 thing(s) forgotten"), "{said}");
    let mode = |p: PathBuf| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(w.home()), 0o700);
    assert_eq!(mode(kernel::database_path(&w.home())), 0o600);
    assert_eq!(mode(kernel::master_key_path(&w.home())), 0o600);
    let k = open(&w.home());
    assert_eq!(everything(&k), before);
    assert_eq!(read(&k, command::RELATION_SHOW, relation), shown);
    assert_eq!(
        read(&k, command::SEARCH_RUN, json!({"query": word}))["hits"],
        found["hits"]
    );
    w.assert_text(&k, &text, Some("a text on zanzibar"));
    let shown = read(
        &k,
        command::MESSAGE_SHOW,
        json!({"message_id": message["message_id"]}),
    );
    assert_eq!(shown["text"], "What of zanzibar?");
    assert!(!k.needs_spare_key());
    let health = component(&k);
    assert_eq!(health["state"], "healthy", "{health}");
    assert!(
        health["detail"]
            .as_str()
            .unwrap()
            .contains("restored from a backup")
    );
    // it goes on: new work, and a backup of it into the same folder
    let start = json!({"task_id": task["task_id"], "expected_version": task["version"]});
    w.write(&k, command::TASK_START, start);
    let more = w.put(&k, "more");
    drop(k);
    let second = w.backup();
    w.wipe();
    w.restore(&second);
    w.assert_text(&open(&w.home()), &more, Some("more"));
}

/// T01.10 (F6): a backup from before a forget must not bring it back.
#[test]
fn what_was_forgotten_stays_forgotten() {
    let w = world();
    let k = open(&w.home());
    let (x, kept) = (w.put(&k, "secret x"), w.put(&k, "kept"));
    drop(k);
    let a = w.backup();
    let k = open(&w.home());
    let said = w.forget(&k, &x);
    assert_eq!(said["erased"], true);
    assert_eq!(said.get("backups_behind"), None, "{said}");
    assert_eq!(component(&k)["state"], "healthy");
    drop(k);
    let b = w.backup();

    for (dir, again) in [(&b, 0), (&a, 1)] {
        w.wipe();
        let said = w.restore(dir);
        assert!(
            said.contains(&format!("{again} thing(s) forgotten")),
            "{said}"
        );
        let k = open(&w.home());
        w.assert_text(&k, &x, None);
        w.assert_text(&k, &kept, Some("kept"));
        // no file, and no key: one item's blob is all there is
        assert_eq!(files(&w.home().join("content")).len(), 1);
        assert!(k.check_consistency().problems.is_empty());
        let events = read(&k, command::LEDGER_TAIL, json!({"limit": 1000}));
        assert!(events.to_string().contains("content.forgotten"), "{events}");
        assert_eq!(component(&k)["state"], "healthy");
    }

    // the home that came from A tells the next one too
    let c = w.backup();
    w.wipe();
    w.restore(&c);
    w.assert_text(&open(&w.home()), &x, None);
}

/// T01.10 for an idea: its row comes back, and no word of it.
#[test]
fn a_forgotten_idea_stays_forgotten() {
    let w = world();
    let k = open(&w.home());
    let idea = w.write(&k, command::IDEA_CAPTURE, json!({"text": "secret idea"}));
    drop(k);
    let old = w.backup();
    let k = open(&w.home());
    w.forget(&k, &idea);
    drop(k);
    w.backup();
    w.wipe();
    let said = w.restore(&old);
    assert!(said.contains("1 thing(s) forgotten"), "{said}");
    let k = open(&w.home());
    let shown = read(&k, command::IDEA_SHOW, json!({"idea_id": idea["idea_id"]}));
    assert_eq!(shown["text"], Value::Null);
    assert!(shown["forgotten_at"].is_i64(), "{shown}");
    assert_eq!(files(&w.home().join("content")).len(), 0);
    let found = read(&k, command::SEARCH_RUN, json!({"query": "idea"}));
    assert_eq!(found["hits"], json!([]));
    assert!(k.check_consistency().problems.is_empty());
}

/// T01.10 for an artifact: its row comes back, and neither its name nor its
/// file.
#[test]
fn a_forgotten_artifact_stays_forgotten() {
    let w = world();
    let k = open(&w.home());
    let file = w.save(&k, "secret file", b"secret");
    drop(k);
    let old = w.backup();
    let k = open(&w.home());
    w.forget(&k, &file);
    drop(k);
    w.backup();
    w.wipe();
    let said = w.restore(&old);
    assert!(said.contains("1 thing(s) forgotten"), "{said}");
    let k = open(&w.home());
    let id = json!({"artifact_id": file["artifact_id"]});
    let kept = read(&k, command::ARTIFACT_READ, id);
    assert_eq!(
        (&kept["name"], &kept["base64"]),
        (&Value::Null, &Value::Null)
    );
    assert!(kept["forgotten_at"].is_i64(), "{kept}");
    assert_eq!(files(&w.home().join("content")).len(), 0);
    let found = read(&k, command::SEARCH_RUN, json!({"query": "secret"}));
    assert_eq!(found["hits"], json!([]));
    assert!(k.check_consistency().problems.is_empty());
}

/// T01.10 for a concept and a claim: also when the backup is from before what
/// was forgotten with them, or from when things hung together differently.
#[test]
fn a_forgotten_concept_or_claim_stays_forgotten() {
    let w = world();
    let k = open(&w.home());
    let concept = |label: &str| {
        w.write(&k, command::CONCEPT_CREATE, json!({"label": label}))["concept_id"].clone()
    };
    let claim = |text: &str, about: &[&Value]| {
        let params = json!({"text": text, "claim_type": "fact", "subjects": about});
        w.write(&k, command::CLAIM_CREATE, params)["claim_id"].clone()
    };
    let (anna, bob, once) = (concept("Anna"), concept("Bob"), concept("Once merged"));
    let (own, both) = (claim("own", &[&anna]), claim("both", &[&anna, &bob]));
    let (older, newer) = (claim("older", &[&bob]), claim("newer", &[&bob]));
    let supersede = json!({"old_claim_id": older, "new_claim_id": newer});
    w.write(&k, command::CLAIM_SUPERSEDE, supersede);
    let link = json!({"relation_type": "related_to", "from": anna, "to": bob});
    let link = w.write(&k, command::RELATION_CREATE, link)["relation_id"].clone();
    w.write(
        &k,
        command::CONCEPT_MERGE,
        json!({"from": once, "into": anna}),
    );
    drop(k);
    let a = w.backup();
    let k = open(&w.home());
    w.write(&k, command::CONCEPT_UNMERGE, json!({"concept_id": once}));
    let said = w.write(&k, command::CONCEPT_FORGET, json!({"concept_id": anna}));
    assert_eq!(said["erased"], true, "{said}");
    assert_eq!(said.get("backups_behind"), None, "{said}");
    w.write(&k, command::CLAIM_FORGET, json!({"claim_id": newer}));
    drop(k);
    let b = w.backup();

    // the concept, its claim and its relation, and the other claim
    for (dir, again) in [(&b, 0), (&a, 4), (&a, 4)] {
        w.wipe();
        let said = w.restore(dir);
        let expected = format!("{again} thing(s) forgotten");
        assert!(said.contains(&expected), "{said}");
        let k = open(&w.home());
        for (cmd, field, id) in [
            (command::CONCEPT_SHOW, "concept_id", &anna),
            (command::CLAIM_SHOW, "claim_id", &own),
            (command::CLAIM_SHOW, "claim_id", &newer),
            (command::RELATION_SHOW, "relation_id", &link),
        ] {
            let r = k.handle(&Request::new(cmd, json!({field: id})));
            assert_eq!(r.error.map(|e| e.code.as_str()), Some("not_found"), "{cmd}");
        }
        let shown = read(&k, command::CLAIM_SHOW, json!({"claim_id": both}));
        assert_eq!(shown["claim"]["subjects"], json!([bob]));
        let shown = read(&k, command::CLAIM_SHOW, json!({"claim_id": older}));
        assert_eq!(shown["claim"]["status"], "active");
        let shown = read(&k, command::CONCEPT_SHOW, json!({"concept_id": once}));
        assert_eq!(shown["concept"]["status"], "accepted");
        assert!(k.check_consistency().problems.is_empty());
        assert_eq!(component(&k)["state"], "healthy");
        for (path, bytes) in files(&w.home()) {
            assert!(!holds(&bytes, b"Anna"), "a word is in {path:?}");
        }
    }
    // the home that came from A tells the next one too
    let c = w.backup();
    w.wipe();
    let said = w.restore(&c);
    assert!(said.contains("0 thing(s) forgotten"), "{said}");
}

/// T01.10, S01.11: without a record it can trust, a restore stops.
#[test]
fn a_restore_without_a_trustworthy_record_stops() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "secret x");
    drop(k);
    let a = w.backup();
    let record = w.folder().join(RECORD);
    let old = fs::read(&record).unwrap();
    let k = open(&w.home());
    w.forget(&k, &x);
    drop(k);
    let b = w.backup();
    let good = fs::read(&record).unwrap();
    w.wipe();

    for backup in [&a, &b] {
        for flags in [&[][..], &["--verify"][..]] {
            // an older copy of it, which does not list x
            fs::write(&record, &old).unwrap();
            let said = w.no_restore(flags, backup, "does not list everything");
            assert!(said.contains("--record-lost"), "{said}");
            fs::remove_file(&record).unwrap();
            w.no_restore(flags, backup, "is missing");
            for at in [0, 20, 60, good.len() - 1] {
                let mut bad = good.clone();
                bad[at] ^= 1;
                fs::write(&record, bad).unwrap();
                w.no_restore(flags, backup, "forgotten.rikuri");
            }
            fs::write(&record, &good[..good.len() - 1]).unwrap();
            w.no_restore(flags, backup, "is damaged");
        }
    }
    // moved out of its folder, it has no record
    let alone = w.dir.path().join("alone/moved");
    copy(&a, &alone);
    w.no_restore(&[], &alone, "is missing");

    // the owner may insist, and is told what it means, for good
    let args = |dir| {
        w.restore_args(&["--record-lost"], dir, &w.spare())
            .join("\n")
    };
    let said = w.good(&args(&alone).split('\n').collect::<Vec<_>>());
    assert!(said.contains("WARNING"), "{said}");
    let k = open(&w.home());
    w.assert_text(&k, &x, Some("secret x"));
    let detail = component(&k)["detail"].clone();
    assert!(detail.as_str().unwrap().contains("may be back"), "{detail}");
    drop(k);

    // an old one is followed as far as it goes, and still not trusted
    fs::write(&record, &old).unwrap();
    w.wipe();
    let said = w.good(&args(&a).split('\n').collect::<Vec<_>>());
    assert!(said.contains("WARNING"), "{said}");

    // what an untrusted record does list still stays forgotten
    let more = w.backup();
    assert!(more.exists());
    fs::write(&record, &good).unwrap();
    w.wipe();
    let said = w.good(&args(&a).split('\n').collect::<Vec<_>>());
    assert!(
        !said.contains("WARNING"),
        "a good record is trusted: {said}"
    );
    w.assert_text(&open(&w.home()), &x, None);
}

/// The stick was in a drawer during the forget.
#[test]
fn a_folder_that_was_away_is_told_later() {
    let w = world();
    let k = open(&w.home());
    let (x, y) = (w.put(&k, "x"), w.put(&k, "y"));
    drop(k);
    let a = w.backup();
    let name = a.file_name().unwrap().to_owned();
    let away = w.dir.path().join("drawer");
    fs::rename(w.folder(), &away).unwrap();
    let path = w.folder().canonicalize().unwrap_or(w.folder());
    // an empty mount point is not the folder
    fs::create_dir(w.folder()).unwrap();

    let k = open(&w.home());
    let said = w.forget(&k, &x);
    assert_eq!(said["erased"], true);
    let behind = said["backups_behind"].as_array().unwrap();
    assert_eq!(behind.len(), 1, "{said}");
    assert!(behind[0].as_str().unwrap().ends_with("stick"), "{said}");
    let health = component(&k);
    assert_eq!(health["state"], "degraded", "{health}");
    let detail = health["detail"].as_str().unwrap();
    assert!(
        detail.contains("stick") && detail.contains("is missing"),
        "{detail}"
    );
    assert!(
        fs::read_dir(&path).unwrap().next().is_none(),
        "wrote to an empty mount point"
    );
    drop(k);
    assert_eq!(component(&open(&w.home()))["state"], "degraded");

    // connected again, the next start tells it
    fs::remove_dir(w.folder()).unwrap();
    fs::rename(&away, w.folder()).unwrap();
    let k = open(&w.home());
    assert_eq!(component(&k)["state"], "healthy");
    drop(k);
    w.wipe();
    w.restore(&w.folder().join(&name));
    let k = open(&w.home());
    w.assert_text(&k, &x, None);
    w.assert_text(&k, &y, Some("y"));

    // gone for good, it can be dropped, by the name health gives
    drop(k);
    fs::rename(w.folder(), &away).unwrap();
    let k = open(&w.home());
    w.forget(&k, &y);
    assert_eq!(component(&k)["state"], "degraded");
    drop(k);
    w.refused(&["backup", "--drop", "/no/such"], "is not a folder this");
    let said = w.good(&["backup", "--drop", w.folder().to_str().unwrap()]);
    assert!(said.contains("can still bring back"), "{said}");
    assert_eq!(component(&open(&w.home()))["state"], "healthy");
}

/// A folder that is gone is dropped by the path it was used with, also if a
/// part of that path is a link (as `/tmp` is on macOS) or it is a relative one.
#[test]
fn a_folder_that_is_gone_is_dropped_by_any_path_to_it() {
    for relative in [false, true] {
        let w = world();
        drop(open(&w.home()));
        let link = w.dir.path().join("link");
        std::os::unix::fs::symlink(w.dir.path(), &link).unwrap();
        let path = link.join("stick");
        w.good(&["backup", path.to_str().unwrap()]);
        fs::remove_dir_all(w.folder()).unwrap();
        if relative {
            let out = Command::new(env!("CARGO_BIN_EXE_rikurid"))
                .current_dir(w.dir.path())
                .args(["--home", w.home().to_str().unwrap()])
                .args(["backup", "--drop", "stick"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        } else {
            w.refused(
                &["backup", "--drop", link.join("other").to_str().unwrap()],
                "is not a folder this",
            );
            w.good(&["backup", "--drop", path.to_str().unwrap()]);
        }
        w.refused(
            &["backup", "--drop", path.to_str().unwrap()],
            "is not a folder this",
        );
    }
}

/// A restored home learns what the folder knows, and passes it on to others.
#[test]
fn one_folder_learns_from_another() {
    let w = world();
    let k = open(&w.home());
    let (x, y) = (w.put(&k, "x"), w.put(&k, "y"));
    drop(k);
    let a = w.backup();
    let second = w.dir.path().join("second");
    fs::create_dir(&second).unwrap();
    let said = w.good(&["backup", second.to_str().unwrap()]);
    assert!(!said.contains("NOTE"), "{said}");
    let k = open(&w.home());
    w.forget(&k, &x);
    drop(k);
    // one folder is behind on y
    let away = w.dir.path().join("drawer");
    fs::rename(&second, &away).unwrap();
    let k = open(&w.home());
    w.forget(&k, &y);
    drop(k);
    w.wipe();
    w.restore(&a);
    // A was made before there was a second folder, and still it is known
    let health = component(&open(&w.home()));
    assert_eq!(health["state"], "degraded", "{health}");
    assert!(
        health["detail"].as_str().unwrap().contains("second"),
        "{health}"
    );
    fs::rename(&away, &second).unwrap();
    // the new home never saw it: it is asked about, and then told
    assert_eq!(component(&open(&w.home()))["state"], "degraded");
    w.good(&["backup", "--same", second.to_str().unwrap()]);
    assert_eq!(component(&open(&w.home()))["state"], "healthy");
    w.wipe();
    let b = files(&second)
        .into_iter()
        .find(|(p, _)| p.ends_with("manifest.rikuri"))
        .unwrap();
    w.restore(b.0.parent().unwrap());
    let k = open(&w.home());
    w.assert_text(&k, &x, None);
    w.assert_text(&k, &y, None);
}

/// T01.13: `--verify` does all of it, and changes nothing.
#[test]
fn verify_tries_it_out_and_keeps_nothing() {
    let w = world();
    let k = open(&w.home());
    w.put(&k, "x");
    drop(k);
    let a = w.backup();
    // also while rikurid runs
    let running = open(&w.home());
    let home = files(&w.home());
    let folder = files(&w.folder());
    let args = w.restore_args(&["--verify"], &a, &w.spare()).join("\n");
    let said = w.good(&args.split('\n').collect::<Vec<_>>());
    assert!(files(&w.home()) == home, "the home changed");
    drop(running);
    assert!(
        said.contains("is good") && said.contains("all 1 text(s)"),
        "{said}"
    );
    w.no_leftovers();
    assert!(files(&w.folder()) == folder, "the folder changed");
    // each file of a backup is needed, and each byte of it checked
    for (path, bytes) in files(&a) {
        for at in [0, 20, 70, bytes.len() / 2, bytes.len() - 1] {
            let at = at.min(bytes.len() - 1);
            let mut bad = bytes.clone();
            bad[at] ^= 1;
            fs::write(&path, &bad).unwrap();
            let args = args.split('\n').collect::<Vec<_>>();
            w.refused(&args, path.file_name().unwrap().to_str().unwrap());
        }
        fs::remove_file(&path).unwrap();
        w.refused(&args.split('\n').collect::<Vec<_>>(), "is missing");
        fs::write(&path, &bytes).unwrap();
        w.no_leftovers();
    }
    w.good(&args.split('\n').collect::<Vec<_>>());
}

#[test]
fn a_restore_never_touches_what_is_there() {
    let w = world();
    let a = w.backup();
    let before = files(&w.home());
    let args = w.restore_args(&[], &a, &w.spare()).join("\n");
    let args: Vec<_> = args.split('\n').collect();
    w.refused(&args, "is already there");
    assert!(files(&w.home()) == before, "the home changed");
    // a link is not followed, even to nothing
    let moved = w.dir.path().join("moved");
    fs::rename(w.home(), &moved).unwrap();
    symlink(&moved, w.home()).unwrap();
    w.refused(&args, "is already there");
    fs::remove_file(w.home()).unwrap();
    // nor is something that only has the name of a half-made restore
    let half = w.dir.path().join("home.restoring");
    fs::create_dir(&half).unwrap();
    fs::write(half.join("mine"), "m").unwrap();
    w.refused(&args, "no restore made it");
    assert_eq!(fs::read(half.join("mine")).unwrap(), b"m");
    // a stopped restore's is cleared away, unless one is running there
    let marker = fs::File::create(half.join(".restore")).unwrap();
    marker.lock().unwrap();
    w.refused(&args, "another restore is running");
    assert!(half.join("mine").exists());
    drop(marker);
    // one that was stopped before its marker was there
    fs::remove_dir_all(&half).unwrap();
    fs::create_dir(&half).unwrap();
    // an empty directory at the home's place is fine
    fs::create_dir(w.home()).unwrap();
    w.good(&args);
    w.no_leftovers();
}

#[test]
fn wrong_keys_names_and_places_are_refused() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    let stick = w.folder().to_str().unwrap().to_owned();
    w.refused(&["backup", &stick], "stop it first");
    drop(k);
    w.refused(&["backup", "/no/such/folder"], "cannot use");
    let inside = w.home().join("backups");
    fs::create_dir(&inside).unwrap();
    w.refused(
        &["backup", inside.to_str().unwrap()],
        "inside the Rikuri home",
    );
    for bad in [
        &["backup"][..],
        &["backup", "--drop"],
        &["backup", "--verify", "x"],
        &["backup", "a", "b"],
        &["restore", "x"],
        &["restore", "--verify", "--verify", "a", "b"],
        &["restore", "--force", "a", "b"],
    ] {
        w.refused(bad, "usage");
    }
    assert!(w.backups().is_empty());

    let a = w.backup();
    let b = w.backup();
    // the key of another home
    let other = w.dir.path().join("other");
    drop(open(&other));
    let other_spare = w.dir.path().join("safe/other.txt");
    let out = Command::new(env!("CARGO_BIN_EXE_rikurid"))
        .args(["--home", other.to_str().unwrap(), "key", "save"])
        .arg(&other_spare)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    w.refused(
        &w.restore_args(&["--verify"], &a, &other_spare),
        "another Rikuri home",
    );
    // and another home may not use this one's folder
    let before = files(&w.folder());
    let out = Command::new(env!("CARGO_BIN_EXE_rikurid"))
        .args(["--home", other.to_str().unwrap(), "backup", &stick])
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("another Rikuri home"), "{err}");
    assert!(files(&w.folder()) == before, "the folder changed");
    // the folder instead of a backup in it: it says which there are
    w.wipe();
    let said = w.no_restore(&[], &w.folder(), "name one of the backups");
    for dir in [&a, &b] {
        assert!(
            said.contains(dir.file_name().unwrap().to_str().unwrap()),
            "{said}"
        );
    }
    w.no_restore(&[], Path::new("/no/such"), "cannot use");

    // a stored text whose file is gone or changed is not backed up as good
    w.restore(&b);
    let blob = files(&w.home().join("content"))[0].0.clone();
    let good = fs::read(&blob).unwrap();
    let id = x["content_id"].as_str().unwrap().to_owned();
    fs::write(&blob, &good[1..]).unwrap();
    w.refused(&["backup", &stick], &id);
    fs::remove_file(&blob).unwrap();
    w.refused(&["backup", &stick], "no backup was made");
    fs::write(&blob, &good).unwrap();
    assert_eq!(
        w.backups()
            .iter()
            .filter(|b| b.extension().is_none())
            .count(),
        2
    );
    // what the failed ones left is cleared by the next
    w.good(&["backup", &stick]);
    assert_eq!(w.backups().len(), 3);
}

#[test]
fn a_damaged_record_is_put_aside_by_the_home_that_knows() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    let a = w.backup();
    let k = open(&w.home());
    w.forget(&k, &x);
    drop(k);
    fs::write(w.folder().join(RECORD), "junk").unwrap();
    let health = component(&open(&w.home()));
    assert_eq!(health["state"], "healthy", "it was told before: {health}");
    let said = w.good(&["backup", w.folder().to_str().unwrap()]);
    assert!(said.contains("forgotten.rikuri.damaged-1"), "{said}");
    assert_eq!(
        fs::read(w.folder().join("forgotten.rikuri.damaged-1")).unwrap(),
        b"junk"
    );
    w.wipe();
    w.restore(&a);
    w.assert_text(&open(&w.home()), &x, None);
}

#[test]
fn a_backup_warns_about_what_it_cannot_do() {
    let w = world();
    fs::remove_file(w.spare()).unwrap();
    let k = open(&w.home());
    w.write(
        &k,
        command::CONCEPT_CREATE,
        json!({"label": "Boats", "privacy_class": "local_only"}),
    );
    read(&k, command::PROJECTION_BUILD, json!({}));
    drop(k);
    let stick = w.folder().to_str().unwrap().to_owned();
    let said = w.good(&["backup", &stick]);
    assert!(
        !said.contains("WARNING") && !said.contains("NOTE"),
        "{said}"
    );
    let page = files(&w.home().join("knowledge/projection/concepts"))[0]
        .0
        .clone();
    fs::write(page, "mine").unwrap();
    let said = w.good(&["backup", &stick]);
    assert!(said.contains("projection build"), "{said}");
    // another home, that never saved a spare
    let other = w.dir.path().join("other");
    drop(open(&other));
    let third = w.dir.path().join("third");
    fs::create_dir(&third).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rikurid"))
        .args(["--home", other.to_str().unwrap(), "backup"])
        .arg(&third)
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("no spare key was ever saved"), "{said}");
}

/// Forgotten here, and restored without a record, it is forgotten again as
/// soon as any folder that knows is connected; and that folder still knows.
#[test]
fn a_folder_that_knows_more_is_followed() {
    let w = world();
    let k = open(&w.home());
    let (x, y) = (w.put(&k, "x"), w.put(&k, "y"));
    drop(k);
    let second = w.dir.path().join("second");
    fs::create_dir(&second).unwrap();
    w.good(&["backup", second.to_str().unwrap()]);
    let a = w.backup();
    let k = open(&w.home());
    w.forget(&k, &x);
    drop(k);
    w.wipe();
    let away = w.dir.path().join("drawer");
    fs::rename(&second, &away).unwrap();
    fs::remove_file(w.folder().join(RECORD)).unwrap();
    w.good(&w.restore_args(&["--record-lost"], &a, &w.spare()));
    let k = open(&w.home());
    w.assert_text(&k, &x, Some("x"));
    drop(k);
    fs::rename(&away, &second).unwrap();
    let k = open(&w.home());
    w.assert_text(&k, &x, None);
    w.assert_text(&k, &y, Some("y"));
    assert_eq!(files(&w.home().join("content")).len(), 1);
    assert!(k.check_consistency().problems.is_empty());
    drop(k);
    let b = w.backup();
    w.wipe();
    w.restore(&b);
    w.assert_text(&open(&w.home()), &x, None);
}

/// Learned, but not carried out yet: health says so, and the start does it.
#[test]
fn what_is_known_to_be_forgotten_and_still_here_shows_in_health() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    let db = rusqlite::Connection::open(kernel::database_path(&w.home())).unwrap();
    let claim = json!({"text": "y", "claim_type": "fact"});
    let y = json!({"claim_id": w.write(&k, command::CLAIM_CREATE, claim)["claim_id"]});
    let shown = read(&k, command::CLAIM_SHOW, y.clone());
    for unit in [&x["deletion_unit_id"], &shown["claim"]["deletion_unit"]] {
        db.execute("INSERT INTO backup_forgotten VALUES (?1)", [unit.as_str()])
            .unwrap();
    }
    drop(db);
    let health = component(&k);
    assert_eq!(health["state"], "degraded", "{health}");
    let detail = health["detail"].as_str().unwrap();
    assert!(detail.starts_with("2 thing(s)"), "{detail}");
    drop(k);
    let k = open(&w.home());
    w.assert_text(&k, &x, None);
    assert!(
        k.handle(&Request::new(command::CLAIM_SHOW, y))
            .error
            .is_some()
    );
    assert_eq!(component(&k)["state"], "healthy");
}

#[test]
fn a_home_in_doubt_is_not_backed_up() {
    let w = world();
    let k = open(&w.home());
    let task = w.write(&k, command::TASK_CREATE, json!({"title": "Sail"}));
    drop(k);
    // state and history disagree
    let db = rusqlite::Connection::open(kernel::database_path(&w.home())).unwrap();
    let id = task["task_id"].as_str().unwrap();
    db.execute("DELETE FROM objects WHERE id = ?1", [id])
        .unwrap();
    drop(db);
    w.refused(
        &["backup", w.folder().to_str().unwrap()],
        "this Rikuri home has a problem",
    );
}

/// A folder that is not where it was may be a copy: the owner says which.
#[test]
fn a_moved_folder_is_missed_until_the_owner_says_so() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    w.backup();
    let second = w.dir.path().join("second");
    copy(&w.folder(), &second);
    // the folder itself is there too, so this one is certainly a copy
    let said = w.refused(&["backup", "--same", second.to_str().unwrap()], "is a copy");
    assert!(said.contains("backup --copy FOLDER"), "{said}");
    w.good(&["backup", "--copy", second.to_str().unwrap()]);
    let away = w.dir.path().join("drawer");
    fs::rename(w.folder(), &away).unwrap();
    let k = open(&w.home());
    let said = w.forget(&k, &x);
    assert!(
        said["backups_behind"].to_string().contains("stick"),
        "{said}"
    );
    drop(k);
    // moved, it is not guessed to be the same one
    let to = away.to_str().unwrap();
    let said = w.refused(&["backup", to], "backup --same");
    assert!(said.contains("--copy") && said.contains("stick"), "{said}");
    w.good(&["backup", "--same", to]);
    let k = open(&w.home());
    assert_eq!(component(&k)["state"], "healthy");
    drop(k);
    let said = w.good(&["backup", to]);
    assert!(!said.contains("NOTE"), "{said}");
    let stick = w.folder();
    w.refused(
        &["backup", "--drop", stick.to_str().unwrap()],
        "is not a folder this",
    );
}

#[test]
fn the_new_home_may_be_named_from_here() {
    let w = world();
    let a = w.backup();
    let run = |home: &str| {
        Command::new(env!("CARGO_BIN_EXE_rikurid"))
            .current_dir(w.dir.path())
            .args(["--home", home, "restore"])
            .args([&a, &w.spare()])
            .output()
            .unwrap()
    };
    let out = run("new");
    assert!(out.status.success(), "{out:?}");
    drop(open(&w.dir.path().join("new")));
    for (home, why) in [
        ("safe/spare.txt/home", "cannot use"),
        ("safe/..", "already there"),
    ] {
        let out = run(home);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && err.contains(why), "{home}: {err}");
    }
    assert!(w.good(&["-h"]).contains("restore"));
}

/// Review round 1, I2: a new record, begun by a home that does not know all
/// that was forgotten, must not vouch for older backups, however long it gets.
#[test]
fn a_record_begun_again_does_not_vouch_for_older_backups() {
    for others_beside in [true, false] {
        let w = world();
        let b0 = w.backup();
        let k = open(&w.home());
        let x = w.put(&k, "x");
        drop(k);
        let b1 = w.backup();
        let k = open(&w.home());
        w.forget(&k, &x);
        drop(k);
        let b2 = w.backup();
        w.wipe();
        fs::remove_file(w.folder().join(RECORD)).unwrap();
        if !others_beside {
            // nothing left says that x was forgotten
            fs::remove_dir_all(&b2).unwrap();
        }
        w.good(&w.restore_args(&["--record-lost"], &b0, &w.spare()));
        let b3 = w.backup();
        let k = open(&w.home());
        for text in ["y", "z"] {
            let stored = w.put(&k, text);
            w.forget(&k, &stored);
        }
        drop(k);
        w.wipe();
        // its own backups it can vouch for, and the doubt is not forgotten
        w.restore(&b3);
        let detail = component(&open(&w.home()))["detail"].clone();
        assert!(detail.as_str().unwrap().contains("may be back"), "{detail}");
        w.wipe();
        if others_beside {
            w.good(&w.restore_args(&["--record-lost"], &b1, &w.spare()));
            w.assert_text(&open(&w.home()), &x, None);
        } else {
            let said = w.no_restore(&[], &b1, "nothing was restored");
            assert!(said.contains("--record-lost"), "{said}");
        }
    }
}

/// Review round 1, I3: two sticks used at the same place are two folders.
#[test]
fn two_sticks_at_one_place_are_told_apart() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    let a = w.backup();
    let drawer = w.dir.path().join("drawer");
    fs::rename(w.folder(), &drawer).unwrap();
    fs::create_dir(w.folder()).unwrap();
    let said = w.good(&["backup", w.folder().to_str().unwrap()]);
    assert!(said.contains("counts as a new folder"), "{said}");
    let k = open(&w.home());
    let said = w.forget(&k, &x);
    assert_eq!(
        said["backups_behind"].as_array().map(Vec::len),
        Some(1),
        "{said}"
    );
    assert_eq!(component(&k)["state"], "degraded");
    drop(k);
    // the first one is connected again, in the place of the second
    fs::rename(w.folder(), w.dir.path().join("pocket")).unwrap();
    fs::rename(&drawer, w.folder()).unwrap();
    assert_eq!(component(&open(&w.home()))["state"], "healthy");
    w.wipe();
    w.restore(&a);
    w.assert_text(&open(&w.home()), &x, None);
}

/// Of two at one place, the one that is gone is dropped, not the one there.
#[test]
fn dropping_a_place_drops_what_is_not_there() {
    let w = world();
    let stick = w.folder().to_str().unwrap().to_owned();
    w.backup();
    fs::rename(w.folder(), w.dir.path().join("lost")).unwrap();
    fs::create_dir(w.folder()).unwrap();
    w.backup();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    let b = w.backup();
    let said = w.good(&["backup", "--drop", &stick]);
    assert!(said.contains("is no longer told"), "{said}");
    let k = open(&w.home());
    let said = w.forget(&k, &x);
    assert_eq!(said.get("backups_behind"), None, "{said}");
    drop(k);
    w.wipe();
    w.restore(&b);
    w.assert_text(&open(&w.home()), &x, None);
    assert!(
        w.good(&["backup", "--drop", &stick])
            .contains("is no longer told")
    );
    w.refused(&["backup", "--drop", &stick], "is not a folder this");
}

/// Review round 2, R1: a copy of a folder is another folder, also while the
/// original is in a drawer: that one still has to be told.
#[test]
fn a_copy_does_not_stand_in_for_its_original() {
    for (place, used) in [("stick", true), ("stick", false), ("second", true)] {
        let w = world();
        let k = open(&w.home());
        let x = w.put(&k, "x");
        drop(k);
        let a = w.backup();
        let drawer = w.dir.path().join("drawer");
        fs::rename(w.folder(), &drawer).unwrap();
        let place = w.dir.path().join(place);
        copy(&drawer, &place);
        if used {
            w.refused(&["backup", place.to_str().unwrap()], "backup --copy");
            w.good(&["backup", "--copy", place.to_str().unwrap()]);
        }
        let k = open(&w.home());
        let said = w.forget(&k, &x);
        let behind = said["backups_behind"].to_string();
        assert!(behind.contains("stick"), "{place:?} {used}: {said}");
        assert_eq!(component(&k)["state"], "degraded");
        drop(k);
        // connected in its own place again, it is told
        if place == w.folder() {
            fs::rename(&place, w.dir.path().join("pocket")).unwrap();
        }
        fs::rename(&drawer, w.folder()).unwrap();
        let state = component(&open(&w.home()))["state"].clone();
        assert_eq!(state, "healthy", "{place:?} {used}");
        w.wipe();
        w.restore(&a);
        w.assert_text(&open(&w.home()), &x, None);
    }
}

/// V1 (S01.10, review round 3): also when the last write of the folder's list
/// failed, and the stick is then copied to a bigger one.
#[test]
fn a_copy_of_a_folder_that_could_not_be_written_is_still_a_copy() {
    for used in [true, false] {
        let w = world();
        let k = open(&w.home());
        let x = w.put(&k, "x");
        drop(k);
        w.backup();
        // no room for the next list
        let blocked = w.folder().join("forgotten.tmp");
        fs::create_dir(&blocked).unwrap();
        drop(open(&w.home()));
        fs::remove_dir(&blocked).unwrap();
        let drawer = w.dir.path().join("drawer");
        fs::rename(w.folder(), &drawer).unwrap();
        copy(&drawer, &w.folder());
        if used {
            w.refused(&["backup", w.folder().to_str().unwrap()], "backup --copy");
            w.good(&["backup", "--copy", w.folder().to_str().unwrap()]);
        }
        let k = open(&w.home());
        let said = w.forget(&k, &x);
        assert!(
            said["backups_behind"].to_string().contains("stick"),
            "{used}: {said}"
        );
        assert_eq!(component(&k)["state"], "degraded");
        drop(k);
        // the original is still known when it returns
        fs::rename(w.folder(), w.dir.path().join("pocket")).unwrap();
        fs::rename(&drawer, w.folder()).unwrap();
        assert_eq!(component(&open(&w.home()))["state"], "healthy", "{used}");
    }
}

/// Review of V1, I1: doing what Rikuri says never makes it stop telling a
/// folder that is in use: two sticks in one port, before and after a restore,
/// and a folder that has another place on the new computer.
#[test]
fn what_rikuri_says_to_do_loses_no_folder() {
    for restored in [false, true] {
        let w = world();
        let k = open(&w.home());
        let (x, y) = (w.put(&k, "x"), w.put(&k, "y"));
        drop(k);
        let port = w.folder().to_str().unwrap().to_owned();
        let [one, two, third, moved] =
            ["one", "two", "third", "moved"].map(|n| w.dir.path().join(n));
        let first = w.backup();
        fs::rename(w.folder(), &one).unwrap();
        fs::create_dir(w.folder()).unwrap();
        w.good(&["backup", &port]);
        let insert = |stick: &Path| fs::rename(stick, w.folder()).unwrap();
        let eject = |stick: &Path| fs::rename(w.folder(), stick).unwrap();
        fs::create_dir(&third).unwrap();
        w.good(&["backup", third.to_str().unwrap()]);
        if restored {
            let a = fs::read_dir(&third).unwrap().map(|e| e.unwrap().path());
            let a = a.into_iter().find(|p| p.is_dir()).unwrap();
            let said = w.good(&w.restore_args(&["--verify"], &a, &w.spare()));
            assert!(!said.contains("other folder"), "{said}");
            w.wipe();
            let said = w.restore(&a);
            assert!(said.contains("in 2 other folder"), "{said}");
            w.good(&["backup", "--same", &port]);
            eject(&two);
            // the other stick has another place now
            w.good(&["backup", "--same", one.to_str().unwrap()]);
            fs::rename(&one, &moved).unwrap();
            w.good(&["backup", "--same", moved.to_str().unwrap()]);
        } else {
            let k = open(&w.home());
            w.forget(&k, &x);
            // another stick is no copy, and there is nothing to say about it
            let detail = component(&k)["detail"].clone();
            let detail = detail.as_str().unwrap();
            assert!(!detail.contains("--same"), "{detail}");
            assert!(
                detail.contains("another backup folder is connected"),
                "{detail}"
            );
            drop(k);
            eject(&two);
            insert(&one);
            assert_eq!(component(&open(&w.home()))["state"], "healthy");
            eject(&moved);
        }
        // both are away: each is missed, and dropped only by its own name
        if restored {
            fs::rename(&moved, &one).unwrap();
        }
        let k = open(&w.home());
        let said = w.forget(&k, &y);
        assert_eq!(
            said["backups_behind"].as_array().unwrap().len(),
            2,
            "{said}"
        );
        let detail = component(&k)["detail"].clone();
        drop(k);
        if !restored {
            let said = w.refused(&["backup", "--drop", &port], "2 folders");
            let ids: Vec<&str> = said
                .split_whitespace()
                .filter(|s| s.starts_with("bfolder_"))
                .collect();
            assert_eq!(ids.len(), 2, "{said}");
            assert!(
                detail.as_str().unwrap().contains(ids[0])
                    || detail.as_str().unwrap().contains(ids[1])
            );
            insert(&moved);
            assert_eq!(component(&open(&w.home()))["state"], "degraded");
            w.good(&["backup", "--drop", &port]);
            assert_eq!(component(&open(&w.home()))["state"], "healthy");
            w.wipe();
            w.restore(&first);
            w.assert_text(&open(&w.home()), &y, None);
        }
    }
}

/// Review of V1, I2: two of one name connected at once are one too many, also
/// where the home cannot tell which is the copy.
#[test]
fn the_same_folder_cannot_be_in_two_places() {
    for restored in [true, false] {
        let w = world();
        let k = open(&w.home());
        let x = w.put(&k, "x");
        drop(k);
        let [second, copied] = ["second", "copied"].map(|n| w.dir.path().join(n));
        fs::create_dir(&second).unwrap();
        w.good(&["backup", second.to_str().unwrap()]);
        if restored {
            let a = w.backup();
            w.wipe();
            w.restore(&a);
        }
        copy(&second, &copied);
        let record = second.join(RECORD);
        // something else touched it
        fs::set_permissions(&record, fs::Permissions::from_mode(0o640)).unwrap();
        for args in [&["backup"][..], &["backup", "--same"]] {
            let args = [args, &[copied.to_str().unwrap()]].concat();
            let said = w.refused(&args, "one of the two is a copy");
            assert!(said.contains("second"), "{said}");
        }
        let k = open(&w.home());
        let said = w.forget(&k, &x);
        let behind = said["backups_behind"].to_string();
        assert!(behind.contains("second"), "{restored}: {said}");
        drop(k);
        // the same place by another name is not another place
        let link = w.dir.path().join("link");
        symlink(&second, &link).unwrap();
        w.good(&["backup", "--same", link.to_str().unwrap()]);
        let link_state = component(&open(&w.home()))["state"].clone();
        assert_eq!(link_state, "healthy");
        // moved, and its old name now leads to it
        let moved = w.dir.path().join("moved");
        fs::rename(&second, &moved).unwrap();
        symlink(&moved, &second).unwrap();
        w.good(&["backup", "--same", moved.to_str().unwrap()]);
        fs::remove_file(&second).unwrap();
        fs::rename(&moved, &second).unwrap();
        // with the copy as the only one there, the owner's word counts
        fs::rename(&second, w.dir.path().join("away")).unwrap();
        w.good(&["backup", "--same", copied.to_str().unwrap()]);
        assert_eq!(component(&open(&w.home()))["state"], "healthy");
    }
}

/// Review of V1, I2-b: an original that cannot be read just now may still be
/// there, and is not given up for a copy.
#[test]
fn an_original_that_cannot_be_read_is_not_given_up() {
    let break_it: [fn(&Path); 2] = [
        // reading it is an error
        |record| fs::create_dir(record).unwrap(),
        |record| fs::write(record, "nothing that Rikuri wrote").unwrap(),
    ];
    for break_it in break_it {
        let w = world();
        let k = open(&w.home());
        let x = w.put(&k, "x");
        drop(k);
        let a = w.backup();
        let [copied, whole] = ["copied", "whole"].map(|n| w.dir.path().join(n));
        copy(&w.folder(), &copied);
        let record = w.folder().join(RECORD);
        fs::rename(&record, &whole).unwrap();
        break_it(&record);
        for args in [&["backup"][..], &["backup", "--same"]] {
            let args = [args, &[copied.to_str().unwrap()]].concat();
            let said = w.refused(&args, "cannot be read now");
            assert!(said.contains(w.folder().to_str().unwrap()), "{said}");
            assert!(said.contains("backup --copy"), "{said}");
        }
        // the original is still asked for, also once the copy is in use
        w.good(&["backup", "--copy", copied.to_str().unwrap()]);
        let k = open(&w.home());
        let said = w.forget(&k, &x);
        let behind = said["backups_behind"].as_array().unwrap();
        assert_eq!(behind.len(), 1, "{said}");
        assert_eq!(component(&k)["state"], "degraded");
        drop(k);
        if record.is_dir() {
            fs::remove_dir(&record).unwrap();
        }
        fs::rename(&whole, &record).unwrap();
        w.good(&["backup", "--same", w.folder().to_str().unwrap()]);
        assert_eq!(component(&open(&w.home()))["state"], "healthy");
        w.wipe();
        w.restore(&a);
        w.assert_text(&open(&w.home()), &x, None);
    }
}

/// Two sticks that changed places: the original is where the other one was.
#[test]
fn the_original_is_looked_for_at_every_known_place() {
    let w = world();
    drop(open(&w.home()));
    w.backup();
    let [second, copied, away] = ["second", "copied", "away"].map(|n| w.dir.path().join(n));
    fs::create_dir(&second).unwrap();
    w.good(&["backup", second.to_str().unwrap()]);
    copy(&w.folder(), &copied);
    fs::rename(&second, &away).unwrap();
    fs::rename(w.folder(), &second).unwrap();
    let same = ["backup", "--same", copied.to_str().unwrap()];
    let said = w.refused(&same, "one of the two is a copy");
    assert!(said.contains(second.to_str().unwrap()), "{said}");
    // what is certain is said before what is not
    fs::create_dir_all(w.folder().join(RECORD)).unwrap();
    w.refused(&same, "one of the two is a copy");
    fs::remove_dir_all(w.folder()).unwrap();
    // and it may be there if that place cannot be read
    let [record, whole] = [second.join(RECORD), w.dir.path().join("whole")];
    fs::rename(&record, &whole).unwrap();
    fs::create_dir(&record).unwrap();
    w.refused(&same, "cannot be read now");
    fs::remove_dir(&record).unwrap();
    fs::rename(&whole, &record).unwrap();
    // each in its own place again, and the original gone: the word counts
    fs::rename(&second, w.dir.path().join("gone")).unwrap();
    fs::rename(&away, &second).unwrap();
    w.good(&same);
}

/// Review of V1, I3: what a folder was told is what its list says, also when
/// the list could then not be written.
#[test]
fn a_folder_taken_for_the_same_was_told_what_it_lists() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    w.backup();
    let old = w.dir.path().join("old");
    copy(&w.folder(), &old);
    let k = open(&w.home());
    let said = w.forget(&k, &x);
    assert_eq!(said.get("backups_behind"), None, "{said}");
    drop(k);
    fs::rename(w.folder(), w.dir.path().join("away")).unwrap();
    fs::create_dir(old.join("forgotten.tmp")).unwrap();
    w.refused(
        &["backup", "--same", old.to_str().unwrap()],
        "no backup was made",
    );
    let health = component(&open(&w.home()));
    assert_eq!(health["state"], "degraded", "{health}");
    fs::remove_dir(old.join("forgotten.tmp")).unwrap();
    w.good(&["backup", "--same", old.to_str().unwrap()]);
    assert_eq!(component(&open(&w.home()))["state"], "healthy");
}

/// Review of V1, P1: a record that cannot be trusted still names the folders.
#[test]
fn a_restore_without_a_trusted_list_knows_the_folders_it_names() {
    let w = world();
    let a = w.backup();
    fs::remove_file(w.folder().join(RECORD)).unwrap();
    w.wipe();
    w.good(&w.restore_args(&["--record-lost"], &a, &w.spare()));
    // without its list, it is a new folder, and the old entry can be named
    let stick = w.folder().to_str().unwrap().to_owned();
    w.refused(&["backup", "--same", &stick], "as a new folder");
    let said = w.good(&["backup", &stick]);
    let id = said.split_whitespace().find(|s| s.starts_with("bfolder_"));
    let said = w.good(&["backup", "--drop", id.unwrap()]);
    assert!(said.contains("is no longer told"), "{said}");
    let third = w.dir.path().join("third");
    fs::create_dir(&third).unwrap();
    w.good(&["backup", third.to_str().unwrap()]);
    drop(open(&w.home()));
    w.wipe();
    let said = w.good(&w.restore_args(&["--record-lost"], &a, &w.spare()));
    assert!(said.contains("third"), "{said}");
}

/// V1: a restored home has never seen the other folders, so none of them, and
/// no copy, is taken for one that was told.
#[test]
fn after_a_restore_the_other_folders_are_asked_about() {
    for copied in [true, false] {
        let w = world();
        let k = open(&w.home());
        let (x, y) = (w.put(&k, "x"), w.put(&k, "y"));
        drop(k);
        let second = w.dir.path().join("second");
        let drawer = w.dir.path().join("drawer");
        fs::create_dir(&second).unwrap();
        w.good(&["backup", second.to_str().unwrap()]);
        let a = w.backup();
        if copied {
            fs::rename(&second, &drawer).unwrap();
        }
        w.wipe();
        let said = w.restore(&a);
        assert!(said.contains("in 1 other folder"), "{said}");
        drop(open(&w.home()));
        if copied {
            copy(&drawer, &second);
        }
        let k = open(&w.home());
        let said = w.forget(&k, &x);
        let behind = said["backups_behind"].as_array().unwrap();
        assert_eq!(behind.len(), 1, "{copied}: {said}");
        assert!(behind[0].as_str().unwrap().ends_with("second"), "{said}");
        let detail = component(&k)["detail"].clone();
        assert!(
            detail
                .as_str()
                .unwrap()
                .contains("rikurid backup --same FOLDER"),
            "{detail}"
        );
        drop(k);
        // the way out that is named
        w.refused(&["backup", second.to_str().unwrap()], "backup --same");
        w.good(&["backup", "--same", second.to_str().unwrap()]);
        let k = open(&w.home());
        assert_eq!(component(&k)["state"], "healthy");
        let said = w.forget(&k, &y);
        assert_eq!(said.get("backups_behind"), None, "{said}");
    }
}

/// A restore after one that had no trustworthy list says so itself:
/// `--verify` has no health to say it.
#[test]
fn a_restore_names_an_earlier_one_without_a_list() {
    let w = world();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    let a = w.backup();
    let k = open(&w.home());
    w.forget(&k, &x);
    drop(k);
    fs::remove_file(w.folder().join(RECORD)).unwrap();
    w.wipe();
    w.good(&w.restore_args(&["--record-lost"], &a, &w.spare()));
    let b = w.backup();
    let said = w.good(&w.restore_args(&["--verify"], &b, &w.spare()));
    assert!(said.contains("had no trustworthy record"), "{said}");
    w.wipe();
    let said = w.restore(&b);
    assert!(said.contains("had no trustworthy record"), "{said}");
}

/// Review round 2, R2: a home restored from a folder that was behind cannot
/// know what was forgotten in between, and must not make the folder's record
/// say that it does.
#[test]
fn what_a_restored_home_cannot_know_is_said_at_every_later_restore() {
    let w = world();
    let b0 = w.backup();
    let k = open(&w.home());
    let x = w.put(&k, "x");
    drop(k);
    let b1 = w.backup();
    let away = w.dir.path().join("drawer");
    fs::rename(w.folder(), &away).unwrap();
    let k = open(&w.home());
    w.forget(&k, &x);
    drop(k);
    w.wipe();
    fs::rename(&away, w.folder()).unwrap();
    let said = w.restore(&b0);
    assert!(!said.contains("may be missing"), "{said}");
    drop(open(&w.home()));
    for _ in 0..2 {
        w.wipe();
        let said = w.restore(&b1);
        assert!(
            said.contains("forgotten between") && said.contains("may be missing"),
            "{said}"
        );
        w.assert_text(&open(&w.home()), &x, Some("x"));
    }
    // it goes with the home to other folders
    let second = w.dir.path().join("second");
    fs::create_dir(&second).unwrap();
    w.good(&["backup", second.to_str().unwrap()]);
    let dir = fs::read_dir(&second).unwrap().map(|e| e.unwrap().path());
    let dir = dir.into_iter().find(|p| p.is_dir()).unwrap();
    w.wipe();
    let said = w.restore(&dir);
    assert_eq!(said.matches("forgotten between").count(), 3, "{said}");
}

/// Review round 1, I4: what no restore would accept is not a backup.
#[test]
fn a_text_that_cannot_be_read_is_named_and_not_backed_up() {
    let w = world();
    let k = open(&w.home());
    let (bad, good) = (w.put(&k, "bad"), w.put(&k, "good"));
    drop(k);
    let db = rusqlite::Connection::open(kernel::database_path(&w.home())).unwrap();
    db.execute_batch(
        "DROP TRIGGER content_unit_key_erase_only;
         UPDATE content_unit_key SET sealed = randomblob(72) WHERE slot = 1",
    )
    .unwrap();
    drop(db);
    let unit = bad["deletion_unit_id"].as_str().unwrap();
    let said = w.refused(&["backup", w.folder().to_str().unwrap()], unit);
    assert!(said.contains("rikuri content forget"), "{said}");
    assert!(w.backups().is_empty());
    // the way on that it names
    let k = open(&w.home());
    w.forget(&k, &bad);
    drop(k);
    let a = w.backup();
    w.wipe();
    w.restore(&a);
    w.assert_text(&open(&w.home()), &good, Some("good"));
}

#[derive(Debug, Clone)]
enum Step {
    Put,
    Forget(usize),
    Backup,
    /// Lose the computer, and restore this backup.
    Restore(usize),
    /// The backup folder is away for the next steps, or back.
    Move,
    /// The folder's record is lost.
    LoseRecord,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        3 => Just(Step::Put),
        3 => any::<usize>().prop_map(Step::Forget),
        2 => Just(Step::Backup),
        2 => any::<usize>().prop_map(Step::Restore),
        1 => Just(Step::Move),
        1 => Just(Step::LoseRecord),
    ];
    prop::collection::vec(step, 4..16)
}

/// Follows `steps` and checks after each one what can be read.
#[cfg(test)]
fn follow(steps: Vec<Step>) -> Result<(), TestCaseError> {
    let w = world();
    let away = w.dir.path().join("drawer");
    let mut texts: Vec<Value> = vec![];
    let mut here: BTreeSet<usize> = BTreeSet::new();
    let mut gone: BTreeSet<usize> = BTreeSet::new();
    let mut gap = 0;
    // after a restore that did not trust the record, the home may not
    // take the folder for the one it knows, and then says it is behind
    let mut unsure = false;
    let mut backups: Vec<(PathBuf, BTreeSet<usize>, BTreeSet<usize>, u32)> = vec![];
    for step in steps {
        let connected = w.folder().exists();
        let record = w.folder().join(RECORD).exists();
        match step {
            Step::Put => {
                here.insert(texts.len());
                let (k, text) = (open(&w.home()), format!("t{}", texts.len()));
                let claim = json!({"text": text, "claim_type": "fact"});
                // every other one is a claim: its words are in the database
                texts.push(match texts.len() % 2 {
                    0 => w.put(&k, &text),
                    _ => w.write(&k, command::CLAIM_CREATE, claim),
                });
            }
            Step::Forget(n) if !here.is_empty() => {
                let n = *here.iter().nth(n % here.len()).unwrap();
                let k = open(&w.home());
                let said = match texts[n].get("claim_id") {
                    Some(id) => w.write(&k, command::CLAIM_FORGET, json!({"claim_id": id})),
                    None => w.forget(&k, &texts[n]),
                };
                drop(k);
                let behind = said.get("backups_behind").is_some();
                let expected = !record && !backups.is_empty();
                prop_assert!(behind == expected || behind && unsure);
                here.remove(&n);
                gone.insert(n);
            }
            Step::Backup if connected => {
                let again = !record && !backups.is_empty();
                backups.push((w.backup(), here.clone(), gone.clone(), gap));
                // it could be a copy; the owner says that it is not
                if again {
                    let out = w.run(&["backup", "--drop", w.folder().to_str().unwrap()]);
                    if !out.status.success() {
                        // several were used there: each is dropped by its ID
                        let said = String::from_utf8(out.stderr).unwrap();
                        let ids = said.lines().filter(|l| l.starts_with("bfolder_"));
                        let ids: Vec<&str> = ids.filter_map(|l| l.split(' ').next()).collect();
                        prop_assert!(ids.len() > 1, "{}", said);
                        for id in ids {
                            w.good(&["backup", "--drop", id]);
                        }
                    } else {
                        let said = String::from_utf8(out.stdout).unwrap();
                        prop_assert!(said.contains("is no longer told"), "{}", said);
                    }
                }
            }
            Step::Restore(n) if connected && !backups.is_empty() => {
                // the folder learns of anything forgotten while it was away
                drop(open(&w.home()));
                w.wipe();
                let (dir, had, _, its_gap) = &backups[n % backups.len()];
                let args = w.restore_args(&[], dir, &w.spare()).join("\n");
                let plain = w.run(&args.split('\n').collect::<Vec<_>>());
                // the record holds all of `gone`, if there is one
                let trusted = record && gap == *its_gap;
                prop_assert_eq!(plain.status.success(), trusted, "{:?}", plain);
                if !trusted {
                    gap += 1;
                    unsure = true;
                    w.good(&w.restore_args(&["--record-lost"], dir, &w.spare()));
                    if !record {
                        gone = backups.iter().flat_map(|b| b.2.clone()).collect();
                    }
                }
                here = had - &gone;
            }
            Step::LoseRecord if record => {
                fs::remove_file(w.folder().join(RECORD)).unwrap();
            }
            Step::Move if connected => fs::rename(w.folder(), &away).unwrap(),
            Step::Move => fs::rename(&away, w.folder()).unwrap(),
            _ => {}
        }
        let k = open(&w.home());
        prop_assert!(k.check_consistency().problems.is_empty());
        for (n, stored) in texts.iter().enumerate() {
            if let Some(id) = stored.get("claim_id") {
                let r = k.handle(&Request::new(command::CLAIM_SHOW, json!({"claim_id": id})));
                let text = r.result.map(|r| r["claim"]["text"].clone());
                prop_assert_eq!(text, here.contains(&n).then(|| json!(format!("t{n}"))));
                continue;
            }
            if here.contains(&n) {
                w.assert_text(&k, stored, Some(&format!("t{n}")));
            } else {
                let id = json!({"content_id": stored["content_id"]});
                let shown = k.handle(&Request::new(command::CONTENT_SHOW, id));
                prop_assert!(shown.error.is_some(), "t{} is back", n);
            }
        }
    }
    Ok(())
}

/// Two lists were lost, and the backups from then name both folders: a home
/// restored from one drops the old entries by their IDs.
#[test]
fn a_restored_home_that_names_two_lost_folders_goes_on() {
    use Step::{Backup, LoseRecord, Restore};
    let steps = vec![Backup, LoseRecord, Backup, LoseRecord, Restore(1), Backup];
    follow(steps).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// E3: in any order of writing, forgetting, backing up and restoring,
    /// what a folder was told is forgotten is never readable again, and what
    /// was not forgotten comes back from each backup that had it. If the
    /// record is lost, a restore refuses, and one that insists still leaves
    /// out what any backup there knew.
    #[test]
    fn no_order_of_events_brings_something_forgotten_back(steps in steps()) {
        follow(steps)?;
    }
}
