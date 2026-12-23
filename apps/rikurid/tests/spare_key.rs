//! The spare of the master key (part of S01.10, ADR 0020 §8), through the
//! real `rikurid key` commands: a lost key file comes back from it; a bad
//! spare changes nothing; nothing is overwritten, deleted or printed.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rikuri_api::{Request, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikurid::crash::NoCrash;
use rikurid::{Idempotency, Kernel, KernelConfig, kernel};
use serde_json::{Value, json};

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        pub dir: tempfile::TempDir,
        /// The first text stored, if any.
        pub stored: Value,
    }

    pub fn send(k: &Kernel, cmd: &str, params: Value, key: &str) -> Value {
        let mut req = Request::new(cmd, params);
        if !key.is_empty() {
            req = req.with_idempotency_key(key);
        }
        let r = k.handle(&req);
        assert!(r.error.is_none(), "refused: {r:?}");
        r.result.unwrap()
    }

    /// A stopped home, with one stored text unless `empty`.
    pub fn world(empty: bool) -> World {
        let mut w = World {
            dir: tempfile::tempdir().unwrap(),
            stored: Value::Null,
        };
        let k = w.start();
        send(&k, command::SYSTEM_INIT, json!({}), "");
        send(&k, command::SPACE_CREATE, json!({"name": "P"}), "spare-01");
        if !empty {
            w.stored = send(&k, command::CONTENT_PUT, json!({"text": "t"}), "spare-02");
        }
        drop(k);
        w
    }

    impl World {
        pub fn home(&self) -> PathBuf {
            self.dir.path().join("home")
        }
        pub fn key_file(&self) -> PathBuf {
            kernel::master_key_path(&self.home())
        }
        pub fn spare(&self) -> PathBuf {
            self.dir.path().join("stick/spare.txt")
        }
        pub fn start(&self) -> Kernel {
            Kernel::open(
                &self.home(),
                KernelConfig {
                    ids: Box::new(SystemIdSource::new()),
                    clock: Box::new(SystemClock),
                    crash: Box::new(NoCrash),
                    idempotency: Idempotency::Enforced,
                },
            )
            .unwrap()
        }
        pub fn reads(&self) {
            let id = json!({"content_id": self.stored["content_id"]});
            let k = self.start();
            assert_eq!(k.content_problem(), None);
            assert_eq!(send(&k, command::CONTENT_SHOW, id, "")["text"], "t");
        }
        pub fn health(&self) -> String {
            let h = send(&self.start(), command::SYSTEM_HEALTH, json!({}), "");
            let c = h["components"].as_array().unwrap().iter();
            let content = c.clone().find(|c| c["component"] == "content").unwrap();
            assert_eq!(content["state"], "healthy", "{content}");
            content["detail"].as_str().unwrap().to_owned()
        }
        pub fn run(&self, verb: &str, file: &Path) -> Output {
            let out = Command::new(env!("CARGO_BIN_EXE_rikurid"))
                .arg("--home")
                .arg(self.home())
                .args(["key", verb])
                .arg(file)
                .output()
                .unwrap();
            // whatever happened, the key was not shown
            for shown in [&out.stdout, &out.stderr] {
                let shown = String::from_utf8_lossy(shown).replace([' ', '\n'], "");
                for key in self.keys() {
                    assert!(!shown.contains(&key), "{verb} printed the key");
                }
            }
            out
        }
        pub fn good(&self, verb: &str, file: &Path) -> String {
            let out = self.run(verb, file);
            assert!(out.status.success(), "{verb}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        }
        /// `verb` must fail for `reason` and change nothing in the home.
        pub fn refused(&self, verb: &str, file: &Path, reason: &str) {
            let before = self.keys_dir();
            let out = self.run(verb, file);
            let err = String::from_utf8(out.stderr).unwrap();
            assert_eq!(out.status.code(), Some(1), "{verb}: {err}");
            assert!(out.stdout.is_empty());
            assert!(err.contains(reason), "{verb}: expected {reason:?} in {err}");
            assert_eq!(
                self.keys_dir(),
                before,
                "{verb} ({reason}) changed something"
            );
        }
        /// Everything in the keys directory, by name.
        pub fn keys_dir(&self) -> Vec<(String, Vec<u8>)> {
            let mut all: Vec<_> = fs::read_dir(self.key_file().parent().unwrap())
                .into_iter()
                .flatten()
                .map(|e| e.unwrap().path())
                .map(|p| {
                    let name = p.file_name().unwrap().to_str().unwrap().to_owned();
                    (name, fs::read(&p).unwrap_or_default())
                })
                .collect();
            all.sort();
            all
        }
        fn keys(&self) -> Vec<String> {
            self.keys_dir()
                .iter()
                .filter_map(|(_, b)| std::str::from_utf8(b).ok()?.split(' ').nth(1))
                .map(|k| k.trim_end().to_owned())
                .filter(|k| k.len() == 64)
                .collect()
        }
        pub fn save(&self) {
            fs::create_dir_all(self.spare().parent().unwrap()).unwrap();
            self.good("save", &self.spare());
        }
    }

    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// Held by each test: a program started by one test briefly inherits the
    /// store locks another test's thread has open, which then look taken.
    pub fn alone() -> MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
}
use support::*;

#[test]
fn a_lost_key_comes_back_from_the_spare() {
    let _alone = alone();
    let w = world(false);
    assert!(w.health().contains("no spare key was ever saved"));
    assert!(w.start().needs_spare_key());
    w.save();
    assert!(!w.health().contains("spare"), "{}", w.health());
    assert!(!w.start().needs_spare_key());
    let spare = fs::read_to_string(w.spare()).unwrap();
    let perms = fs::metadata(w.spare()).unwrap().permissions();
    assert_eq!(perms.mode() & 0o777, 0o600);
    let said = w.good("check", &w.spare());
    assert!(said.contains("is good"), "{said}");
    let said = w.good("restore", &w.spare());
    assert!(said.contains("nothing to do"), "{said}");

    let key = fs::read(w.key_file()).unwrap();
    // the whole folder, and then the file alone
    fs::remove_dir_all(w.key_file().parent().unwrap()).unwrap();
    w.good("check", &w.spare());
    assert!(!w.key_file().exists(), "checking restored it");
    assert!(w.good("restore", &w.spare()).contains("the key is back"));
    assert_eq!(fs::read(w.key_file()).unwrap(), key);
    assert!(!w.health().contains("spare"));
    fs::remove_file(w.key_file()).unwrap();
    w.good("restore", &w.spare());
    w.reads();
    assert_eq!(fs::read_to_string(w.spare()).unwrap(), spare);
}

#[test]
fn a_spare_may_be_typed_in_by_hand() {
    let _alone = alone();
    let w = world(false);
    w.save();
    let spare = fs::read_to_string(w.spare()).unwrap();
    let label = "rikuri-spare-key-1";
    let code: String = spare
        .split(label)
        .nth(1)
        .unwrap()
        .split_whitespace()
        .collect();
    assert_eq!(code.len(), 72);
    // laid out for a person: three lines of six groups of four
    let lines: Vec<&str> = spare.lines().rev().take(3).collect();
    for line in lines {
        let groups: Vec<usize> = line.split(' ').map(str::len).collect();
        assert_eq!(groups, [4; 6]);
    }
    // shared, as on a USB stick; capitals, dashes, other breaks, no last one
    let typed = w.dir.path().join("typed.txt");
    let halves = code.to_uppercase();
    let label = "Rikuri-Spare-Key-1";
    let (a, b) = halves.split_at(33);
    fs::write(&typed, format!("my notes\r\n{label} {a}-\r\n\t{b}")).unwrap();
    mode(&typed, 0o644);
    fs::remove_file(w.key_file()).unwrap();
    w.good("restore", &typed);
    w.reads();
}

#[test]
fn a_spare_that_is_not_right_is_refused_and_changes_nothing() {
    let _alone = alone();
    let w = world(false);
    w.save();
    let spare = fs::read_to_string(w.spare()).unwrap();
    let (head, code) = spare.split_once("rikuri-spare-key-1\n").unwrap();
    let whole = |code: &str| format!("{head}rikuri-spare-key-1\n{code}");
    let digit = |at: usize, to: &str| {
        let mut c = code.to_owned();
        let to = if &c[at..=at] == to { "1" } else { to };
        c.replace_range(at..=at, to);
        whole(&c)
    };
    let other = world(false);
    other.save();
    let bad = w.dir.path().join("bad.txt");
    for lost in [false, true] {
        if lost {
            fs::remove_file(w.key_file()).unwrap();
        }
        for (text, reason) in [
            (String::new(), "does not hold"),
            (head.to_owned(), "does not hold"),
            (whole(""), "missing or left over"),
            (whole(&code[1..]), "missing or left over"),
            (format!("{spare}0"), "missing or left over"),
            (digit(0, "0"), "a character is wrong"),
            (digit(40, "0"), "a character is wrong"),
            (digit(code.len() - 2, "0"), "a character is wrong"),
            (digit(0, "g"), "other than 0-9 and a-f"),
            (format!("{}{spare}", " ".repeat(16 * 1024)), "too long"),
            (
                fs::read_to_string(other.spare()).unwrap(),
                "not the key of the content stored here",
            ),
        ] {
            fs::write(&bad, text).unwrap();
            w.refused("check", &bad, reason);
            w.refused("restore", &bad, reason);
        }
        w.refused("restore", &w.dir.path().join("nowhere"), "nowhere");
        w.refused("restore", Path::new("/dev/zero"), "not a file");
    }
    // as large as is allowed is still read
    let pad = " ".repeat(16 * 1024 - spare.len());
    fs::write(&bad, format!("{pad}{spare}")).unwrap();
    w.good("restore", &bad);
    w.reads();
}

#[test]
fn saving_overwrites_nothing_and_stays_out_of_the_home() {
    let _alone = alone();
    let w = world(false);
    let taken = w.dir.path().join("taken");
    fs::write(&taken, "mine").unwrap();
    w.refused("save", &taken, "exists");
    assert_eq!(fs::read_to_string(&taken).unwrap(), "mine");
    let link = w.dir.path().join("way-in");
    symlink(w.home().join("state"), &link).unwrap();
    for inside in [
        w.home().join("spare"),
        w.home().join("keys/spare"),
        link.join("spare"),
    ] {
        w.refused("save", &inside, "inside the Rikuri home");
        assert!(!inside.exists());
    }
    // nor does one that got there otherwise count as a spare
    let stray = w.home().join("stray");
    fs::write(&stray, "x").unwrap();
    w.refused("check", &stray, "inside the Rikuri home");
    // the keys folder may be a link to another place
    let keys = w.key_file().parent().unwrap().to_path_buf();
    let moved = w.dir.path().join("moved");
    fs::rename(&keys, &moved).unwrap();
    symlink(&moved, &keys).unwrap();
    w.refused("save", &moved.join("spare"), "inside the Rikuri home");
    w.good("save", &w.dir.path().join("beside"));

    // a stick that is not plugged in must not become a folder on this disk
    let absent = w.dir.path().join("stick/spare.txt");
    w.refused("save", &absent, "cannot use");
    assert!(!absent.parent().unwrap().exists());

    // a key that does not open the content is not worth a spare
    let good = fs::read(w.key_file()).unwrap();
    let other = world(false);
    fs::copy(other.key_file(), w.key_file()).unwrap();
    let to = w.dir.path().join("spare");
    w.refused("save", &to, "not the master key");
    fs::remove_file(w.key_file()).unwrap();
    w.refused("save", &to, "is missing");
    assert!(!to.exists());
    fs::write(w.key_file(), good).unwrap();
    mode(&w.key_file(), 0o644);
    w.refused("save", &to, "chmod 600");
}

/// A bare file name means the folder the owner is in.
#[test]
fn a_bare_file_name_is_in_the_current_folder() {
    let _alone = alone();
    let w = world(false);
    let run = |folder: &Path, verb: &str| {
        Command::new(env!("CARGO_BIN_EXE_rikurid"))
            .current_dir(folder)
            .arg("--home")
            .arg(w.home())
            .args(["key", verb, "bare.txt"])
            .output()
            .unwrap()
    };
    let out = run(&w.home(), "save");
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("inside the Rikuri home"), "{err}");
    for verb in ["save", "check"] {
        let out = run(w.dir.path(), verb);
        assert!(out.status.success(), "{verb}: {out:?}");
    }
    assert!(w.dir.path().join("bare.txt").exists());
}

/// Whatever is in the key file's place is kept, whatever it is.
#[test]
fn restoring_moves_aside_what_is_there_and_deletes_nothing() {
    let _alone = alone();
    let w = world(false);
    w.save();
    let wrong = world(false);
    let wrong = fs::read(wrong.key_file()).unwrap();
    let old = |n: u32| {
        w.key_file()
            .with_file_name(format!("master.key.replaced-{n}"))
    };
    fs::write(w.key_file(), &wrong).unwrap();
    let said = w.good("restore", &w.spare());
    assert!(said.contains("master.key.replaced-1"), "{said}");
    w.reads();
    fs::write(w.key_file(), b"garbage").unwrap();
    w.good("restore", &w.spare());
    fs::remove_file(w.key_file()).unwrap();
    symlink("elsewhere", w.key_file()).unwrap();
    w.good("restore", &w.spare());
    assert_eq!(fs::read(old(1)).unwrap(), wrong);
    assert_eq!(fs::read(old(2)).unwrap(), b"garbage");
    assert_eq!(fs::read_link(old(3)).unwrap(), Path::new("elsewhere"));
    w.reads();

    // one that others can read is not left lying about under another name
    mode(&w.key_file(), 0o640);
    w.refused("restore", &w.spare(), "chmod 600");
    mode(&w.key_file(), 0o600);
    let dir = w.key_file().parent().unwrap().to_path_buf();
    mode(&dir, 0o750);
    w.refused("restore", &w.spare(), "chmod 700");
    mode(&dir, 0o700);
    assert!(w.good("restore", &w.spare()).contains("nothing to do"));
}

/// Each state a crash can leave a restore in: the old file moved, and then
/// the new one part written. The daemon makes no key meanwhile.
#[test]
fn an_interrupted_restore_finishes_when_run_again() {
    let _alone = alone();
    let w = world(false);
    w.save();
    fs::rename(
        w.key_file(),
        w.key_file().with_file_name("master.key.replaced-1"),
    )
    .unwrap();
    for part in [None, Some("rikuri-mas")] {
        if let Some(part) = part {
            fs::write(w.key_file().with_extension("tmp"), part).unwrap();
        }
        assert!(w.start().content_problem().unwrap().contains("is missing"));
        assert!(!w.key_file().exists());
        w.good("restore", &w.spare());
        w.reads();
        fs::remove_file(w.key_file()).unwrap();
    }
}

#[test]
fn a_home_without_content_takes_only_the_key_in_use() {
    let _alone = alone();
    let w = world(true);
    assert!(!w.health().contains("spare"), "nothing could be lost yet");
    assert!(!w.start().needs_spare_key());
    w.save();
    w.good("check", &w.spare());
    let other = world(true);
    other.save();
    let reason = "no content is stored here";
    w.refused("check", &other.spare(), reason);
    w.refused("restore", &other.spare(), reason);
    fs::remove_file(w.key_file()).unwrap();
    w.refused("restore", &w.spare(), reason);
    w.refused("save", &w.dir.path().join("x"), "there is no key yet");
    // a new key was made since: the note about the old spare does not count
    drop(w.start());
    let k = w.start();
    send(&k, command::CONTENT_PUT, json!({"text": "t"}), "spare-09");
    drop(k);
    assert!(w.health().contains("no spare key was ever saved"));
}

#[test]
fn the_commands_need_a_stopped_home_that_exists() {
    let _alone = alone();
    let w = world(false);
    w.save();
    let k = w.start();
    for verb in ["check", "restore"] {
        w.refused(verb, &w.spare(), "stop it first");
    }
    w.refused("save", &w.dir.path().join("x"), "stop it first");
    drop(k);
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_rikurid"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let nowhere = w.dir.path().join("typo");
    let nowhere = nowhere.to_str().unwrap();
    let spare = w.spare();
    let spare = spare.to_str().unwrap();
    let said = run(&["--home", nowhere, "key", "restore", spare]);
    assert!(said.contains("no Rikuri home"), "{said}");
    assert!(!Path::new(nowhere).exists());
    for args in [
        &["--home", nowhere, "key"][..],
        &["--home", nowhere, "key", "save"],
        &["--home", nowhere, "key", "show", spare],
        &["--home", nowhere, "key", "check", spare, "more"],
        &["--home", nowhere, "--socket", "s", "key", "check", spare],
    ] {
        let said = run(args);
        assert!(said.contains("usage: rikurid"), "{args:?}: {said}");
    }
}
