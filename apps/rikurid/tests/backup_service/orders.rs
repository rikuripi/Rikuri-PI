//! E3 (Stage Plan S01.13): in random orders of writing, forgetting, backing
//! up, swapping and copying sticks, losing their lists, and losing the
//! computer, no restore brings back something forgotten without saying so.
//!
//! The test keeps its own diary: what the owner wrote and when they forgot it.
//! It never predicts what Rikuri will do. It compares what can be read after
//! each step with the diary, by these rules:
//!
//! 1. What was never forgotten is there after a restore from any backup that
//!    had it.
//! 2. Once a stick's list names a thing, no restore from that stick gives it
//!    back, unless the list itself was lost or replaced by an older one.
//! 3. A forgotten thing that is back was announced: the restore printed times
//!    it cannot vouch for, and it was forgotten then. Where a list was lost,
//!    now or before, a warning without times is enough.
//! 4. A forget reaches every stick this home uses, or its answer names those
//!    it did not reach.
//! 5. A stick nobody tampered with is refused only if its list and the backup
//!    are from before and after a restore that had no list, or from after two
//!    of them; and then it always is (ADR 0014 §2, a home's gap).
//! 6. What cannot be read is not found by a search, and its words are in no
//!    file of the home, the generated pages included.
//!
//! The gate runs the same orders each time. Others, as many as wanted:
//! `PROPTEST_CASES=1000 cargo test -p rikurid --test backup_service orders`
//! (a failure prints its steps).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write;

use proptest::test_runner::{RngSeed, TestCaseResult, TestError, TestRunner};
use rikuri_backup::{Backup, BackupFolder, Forgotten};
use rikuri_content::BackupKey;
use rikuri_domain::{BackupFolderId, Clock, Timestamp};

use super::*;

/// Where a stick can be connected.
const PLACES: usize = 2;
/// Two at first; the others are copies.
const MOST_STICKS: usize = 4;

#[derive(Debug, Clone, Copy)]
enum Kind {
    Text,
    Chat,
    Idea,
    Artifact,
    Claim,
    /// With a claim about it.
    Concept,
}

#[derive(Debug, Clone)]
enum Step {
    Write(Kind),
    Forget(usize),
    /// To one of the connected sticks.
    Backup(usize),
    /// Connect a stick at a place, instead of what is there.
    Connect(usize, usize),
    Disconnect(usize),
    /// Lose the computer now, whatever is connected, and restore from a
    /// connected stick.
    LoseComputer(usize, usize),
    /// Copy a stick, with all its files.
    Copy(usize),
    LoseList(usize),
    /// The list as it was after one of the backups, as a program that
    /// synchronises folders may bring it back.
    OldList(usize, usize),
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let kind = prop::sample::select(vec![
        Kind::Text,
        Kind::Chat,
        Kind::Idea,
        Kind::Artifact,
        Kind::Claim,
        Kind::Concept,
    ]);
    let n = any::<usize>;
    let step = prop_oneof![
        5 => kind.prop_map(Step::Write),
        6 => n().prop_map(Step::Forget),
        5 => n().prop_map(Step::Backup),
        5 => (n(), n()).prop_map(|(p, s)| Step::Connect(p, s)),
        1 => n().prop_map(Step::Disconnect),
        5 => (n(), n()).prop_map(|(p, b)| Step::LoseComputer(p, b)),
        2 => n().prop_map(Step::Copy),
        2 => n().prop_map(Step::LoseList),
        2 => (n(), n()).prop_map(|(p, l)| Step::OldList(p, l)),
    ];
    prop::collection::vec(step, 15..50)
}

/// One thing the owner wrote.
struct Thing {
    kind: Kind,
    /// A word that is nowhere else.
    word: String,
    /// What the daemon answered when it was written.
    made: Value,
    units: BTreeSet<String>,
    /// Between which times the owner last forgot it.
    forgotten: Option<(i64, i64)>,
}

/// A backup folder on a stick, wherever that is now.
#[derive(Clone)]
struct Stick {
    /// Where it is connected, if it is.
    place: Option<usize>,
    /// Each backup, with what could be read when it was made.
    backups: Vec<(std::ffi::OsString, BTreeSet<usize>)>,
    /// What its list named, since it was last lost or replaced.
    named: BTreeSet<usize>,
    /// Its list was lost or replaced since the last backup to it.
    tampered: bool,
    /// The owner knows it is a copy and has not said so yet.
    copy: bool,
    /// Its list after each backup.
    old_lists: Vec<Vec<u8>>,
}

/// How often what matters happened, to show that the orders reach it.
#[derive(Debug, Default)]
struct Tally {
    restores: u32,
    /// Restores that left out something their backup had.
    left_out: u32,
    refused: u32,
    /// Forgotten things that came back, announced.
    announced: u32,
    /// Forgets that named a stick they did not reach.
    behind: u32,
    /// Copies the owner was asked about.
    copies: u32,
}

struct Diary<'a> {
    w: World,
    tally: &'a RefCell<Tally>,
    things: Vec<Thing>,
    /// What can be read now.
    here: BTreeSet<usize>,
    sticks: Vec<Stick>,
    /// The sticks this home uses, by the name in their list, and where. A
    /// name stays when its list is lost, as it does in the home.
    used: BTreeMap<BackupFolderId, (usize, usize)>,
}

fn now() -> i64 {
    SystemClock.now().millis()
}

/// A time as `rikurid` prints it.
fn shown(t: Timestamp) -> String {
    let t = rikuri_projection::time(t);
    format!("{} {} UTC", &t[..10], &t[11..16])
}

fn no_step() -> std::io::Result<()> {
    Ok(())
}

impl Diary<'_> {
    fn new(tally: &RefCell<Tally>) -> Diary<'_> {
        let w = world();
        for n in 0..PLACES {
            fs::create_dir(place(&w, n)).unwrap();
        }
        let stick = |n| Stick {
            place: Some(n),
            backups: vec![],
            named: BTreeSet::new(),
            tampered: false,
            copy: false,
            old_lists: vec![],
        };
        Diary {
            w,
            tally,
            things: vec![],
            here: BTreeSet::new(),
            sticks: (0..PLACES).map(stick).collect(),
            used: BTreeMap::new(),
        }
    }

    fn path(&self, stick: usize) -> PathBuf {
        match self.sticks[stick].place {
            Some(p) => place(&self.w, p),
            None => self.w.dir.path().join(format!("drawer-{stick}")),
        }
    }

    /// One of the connected sticks, with a backup on it if `saved`, and where.
    fn some(&self, n: usize, saved: bool) -> Option<(usize, usize)> {
        let sticks = self.sticks.iter().enumerate();
        let ready = sticks.filter(|(_, s)| !saved || !s.backups.is_empty());
        let ready: Vec<_> = ready.filter_map(|(s, t)| Some((s, t.place?))).collect();
        ready.get(n % ready.len().max(1)).copied()
    }

    fn at(&self, p: usize) -> Option<usize> {
        self.sticks.iter().position(|s| s.place == Some(p))
    }

    fn list(&self, stick: usize) -> Option<Forgotten> {
        let key = BackupKey::from_spare(&self.w.spare()).unwrap();
        let list = BackupFolder::new(&self.path(stick), &key, &no_step).record();
        list.ok()
    }

    fn names(&self, list: &Forgotten, thing: usize) -> bool {
        let listed = |u: &String| list.units.iter().any(|l| l.to_string() == *u);
        self.things[thing].units.iter().all(listed)
    }

    fn write(&mut self, kind: Kind) {
        let n = self.things.len();
        let word = format!("canary{n}end");
        let k = open(&self.w.home());
        let (w, text) = (&self.w, format!("about {word}"));
        let made = match kind {
            Kind::Text => w.put(&k, &text),
            Kind::Idea => w.write(&k, command::IDEA_CAPTURE, json!({"text": text})),
            Kind::Artifact => w.save(&k, &word, word.as_bytes()),
            Kind::Claim => {
                let claim = json!({"text": text, "claim_type": "fact"});
                w.write(&k, command::CLAIM_CREATE, claim)
            }
            Kind::Chat => {
                let chat = json!({"kind": "chatgpt_conversation", "text": "{}", "title": word});
                let mut chat = w.write(&k, command::SOURCE_CAPTURE, chat);
                let message = json!({"conversation_id": chat["conversation_id"], "role": "user",
                    "source_version_id": chat["source_version_id"], "text": text});
                let message = w.write(&k, command::MESSAGE_ADD, message);
                chat["message_id"] = message["message_id"].clone();
                chat
            }
            Kind::Concept => {
                let mut concept = w.write(&k, command::CONCEPT_CREATE, json!({"label": word}));
                let claim = json!({"text": text, "claim_type": "fact",
                    "subjects": [concept["concept_id"]]});
                let claim = w.write(&k, command::CLAIM_CREATE, claim);
                concept["claim_id"] = claim["claim_id"].clone();
                concept
            }
        };
        drop(k);
        let units = self.units(&made);
        self.things.push(Thing {
            kind,
            word,
            made,
            units,
            forgotten: None,
        });
        self.here.insert(n);
    }

    /// What a list must name for this to be forgotten.
    fn units(&self, made: &Value) -> BTreeSet<String> {
        if let Some(unit) = made["deletion_unit_id"].as_str() {
            return BTreeSet::from([unit.to_owned()]);
        }
        let db = rusqlite::Connection::open(kernel::database_path(&self.w.home())).unwrap();
        let unit = |table: &str| {
            let id = made[format!("{table}_id")].as_str()?;
            let sql = format!("SELECT deletion_unit_id FROM {table} WHERE {table}_id = ?1");
            Some(db.query_row(&sql, [id], |r| r.get(0)).unwrap())
        };
        let units: BTreeSet<String> = ["concept", "claim"].into_iter().filter_map(unit).collect();
        assert!(!units.is_empty(), "{made}");
        units
    }

    /// The words of a thing, by every command that shows them.
    fn words(&self, k: &Kernel, thing: &Thing) -> Vec<String> {
        let ask = |cmd, id: &str, field: &str| {
            let r = k.handle(&Request::new(cmd, json!({id: thing.made[id]})));
            let found = r.result.unwrap_or_default().pointer(field).cloned();
            found.and_then(|t| Some(t.as_str()?.to_owned()))
        };
        let claim = || ask(command::CLAIM_SHOW, "claim_id", "/claim/text");
        let words = match thing.kind {
            Kind::Text => vec![ask(command::CONTENT_SHOW, "content_id", "/text")],
            Kind::Chat => vec![ask(command::MESSAGE_SHOW, "message_id", "/text")],
            Kind::Idea => vec![ask(command::IDEA_SHOW, "idea_id", "/text")],
            Kind::Artifact => vec![ask(command::ARTIFACT_READ, "artifact_id", "/name")],
            Kind::Claim => vec![claim()],
            Kind::Concept => vec![
                ask(command::CONCEPT_SHOW, "concept_id", "/concept/label"),
                claim(),
            ],
        };
        words.into_iter().flatten().collect()
    }

    /// Reads everything, by each way there is, and compares it with the
    /// diary. Nothing may be back but after a restore.
    fn look(&mut self, restored: bool) -> TestCaseResult {
        let k = open(&self.w.home());
        prop_assert!(k.check_consistency().problems.is_empty());
        read(&k, command::PROJECTION_BUILD, json!({}));
        let before = std::mem::take(&mut self.here);
        for (n, thing) in self.things.iter().enumerate() {
            let words = self.words(&k, thing);
            let found = read(&k, command::SEARCH_RUN, json!({"query": thing.word}));
            let found = !found["hits"].as_array().unwrap().is_empty();
            prop_assert_eq!(found, !words.is_empty(), "search on {} {:?}", n, thing.kind);
            if words.is_empty() {
                prop_assert!(
                    !before.contains(&n) || thing.forgotten.is_some(),
                    "{} {:?} was never forgotten and is gone",
                    n,
                    thing.kind
                );
                continue;
            }
            let all = if matches!(thing.kind, Kind::Concept) {
                2
            } else {
                1
            };
            prop_assert_eq!(words.len(), all, "half of {} is there", n);
            prop_assert!(words.iter().all(|t| t.contains(&thing.word)));
            prop_assert!(before.contains(&n), "{} is back, restored: {}", n, restored);
            self.here.insert(n);
        }
        drop(k);
        let files = files(&self.w.home());
        for (n, thing) in self.things.iter().enumerate() {
            if !self.here.contains(&n) {
                let word = thing.word.as_bytes();
                let left = files.iter().find(|(_, bytes)| holds(bytes, word));
                prop_assert!(left.is_none(), "{} is in {:?}", n, left.map(|(p, _)| p));
            }
        }
        // what the lists name from here on
        for s in 0..self.sticks.len() {
            if let Some(list) = self.list(s) {
                let named = (0..self.things.len()).filter(|n| self.names(&list, *n));
                let named: Vec<usize> = named.collect();
                self.sticks[s].named.extend(named);
            }
        }
        Ok(())
    }

    /// Looks into a restored home that no program has opened yet. At its
    /// first start it would forget what the restore left by mistake.
    fn look_before_the_start(&self, known: &BTreeSet<String>) -> TestCaseResult {
        let files = files(&self.w.home());
        for thing in self.things.iter().filter(|t| t.units.is_subset(known)) {
            let word = thing.word.as_bytes();
            prop_assert!(!files.iter().any(|(_, bytes)| holds(bytes, word)));
        }
        let db = rusqlite::Connection::open(kernel::database_path(&self.w.home())).unwrap();
        let live = "SELECT deletion_unit_id FROM content_unit WHERE forgotten_at_ms IS NULL";
        let mut live = db.prepare(live).unwrap();
        for unit in live.query_map([], |r| r.get::<_, String>(0)).unwrap() {
            let unit = unit.unwrap();
            prop_assert!(!known.contains(&unit), "{} was restored", unit);
        }
        Ok(())
    }

    fn forget(&mut self, n: usize) -> TestCaseResult {
        // a stick connected since may name something this home still had
        self.look(false)?;
        let Some(n) = self.here.iter().nth(n % self.here.len().max(1)).copied() else {
            return Ok(());
        };
        let k = open(&self.w.home());
        let (w, made, from) = (&self.w, &self.things[n].made, now());
        let said = match self.things[n].kind {
            Kind::Claim => {
                let id = json!({"claim_id": made["claim_id"]});
                w.write(&k, command::CLAIM_FORGET, id)
            }
            Kind::Concept => {
                let id = json!({"concept_id": made["concept_id"]});
                w.write(&k, command::CONCEPT_FORGET, id)
            }
            _ => w.forget(&k, made),
        };
        drop(k);
        self.things[n].forgotten = Some((from, now()));
        // rule 4
        let mut untold: BTreeMap<usize, usize> = BTreeMap::new();
        for (id, (s, p)) in &self.used {
            let list = self.list(*s).filter(|l| l.folder == *id);
            let stick = &self.sticks[*s];
            // under this name: a list that was begun again has another
            let there = list.is_some() && stick.place == Some(*p) && !stick.tampered;
            let told = list.is_some_and(|l| self.names(&l, n));
            prop_assert!(told || !there, "stick {} is there and was not told", s);
            if !told {
                *untold.entry(*p).or_default() += 1;
            }
        }
        for (p, count) in untold {
            // as Rikuri names it: on a Mac the temporary folder is behind a link
            let path = place(&self.w, p).canonicalize().unwrap();
            let behind = said["backups_behind"].as_array();
            let named = behind.map_or(0, |b| b.iter().filter(|f| **f == json!(path)).count());
            prop_assert!(named >= count, "{} not told at {}: {}", count, p, said);
            self.tally.borrow_mut().behind += 1;
        }
        self.look(false)?;
        prop_assert!(!self.here.contains(&n), "{} was just forgotten", n);
        Ok(())
    }

    fn backup(&mut self, n: usize) -> TestCaseResult {
        let Some((s, p)) = self.some(n, false) else {
            return Ok(());
        };
        let folder = place(&self.w, p);
        let dirs = || -> BTreeSet<_> {
            let all = fs::read_dir(&folder).unwrap().map(|e| e.unwrap());
            let all = all.filter(|e| e.path().is_dir());
            all.map(|e| e.file_name()).collect()
        };
        let before = dirs();
        let to = folder.to_str().unwrap();
        let mut out = self.w.run(&["backup", to]);
        if !out.status.success() {
            // Rikuri asks, and the owner says what they know
            let asked = String::from_utf8_lossy(&out.stderr).into_owned();
            prop_assert!(asked.contains("--copy FOLDER"), "{}", asked);
            let known = self.list(s).and_then(|l| self.used.get(&l.folder)) == Some(&(s, p));
            let stick = &self.sticks[s];
            prop_assert!(
                !known || stick.tampered,
                "asked about stick {}: {}",
                s,
                asked
            );
            let is = if stick.copy { "--copy" } else { "--same" };
            self.tally.borrow_mut().copies += u32::from(stick.copy);
            out = self.w.run(&["backup", is, to]);
            if !out.status.success() {
                // both are connected, and only a copy can go on
                let said = String::from_utf8_lossy(&out.stderr).into_owned();
                prop_assert!(!self.sticks[s].copy, "{}", said);
                prop_assert!(said.contains("is the copy, run"), "{}", said);
                return self.look(false);
            }
        }
        let new: Vec<_> = dirs().difference(&before).cloned().collect();
        prop_assert_eq!(new.len(), 1);
        self.look(false)?;
        let here = self.here.clone();
        let list = self.list(s);
        prop_assert!(list.is_some(), "a backup without a list");
        self.used.extend(list.map(|l| (l.folder, (s, p))));
        let old = fs::read(folder.join(RECORD)).unwrap();
        let stick = &mut self.sticks[s];
        stick.backups.push((new[0].clone(), here));
        (stick.tampered, stick.copy) = (false, false);
        stick.old_lists.push(old);
        Ok(())
    }

    fn lose_computer(&mut self, n: usize, b: usize) -> TestCaseResult {
        let Some((s, p)) = self.some(n, true) else {
            return Ok(());
        };
        let backups = &self.sticks[s].backups;
        let (name, had) = backups[b % backups.len()].clone();
        let (dir, spare) = (place(&self.w, p).join(name), self.w.spare());
        let list = self.list(s);
        // everything any part of this stick names
        let key = BackupKey::from_spare(&spare).unwrap();
        let mut known: BTreeSet<String> = BTreeSet::new();
        known.extend(list.iter().flat_map(|l| &l.units).map(|u| u.to_string()));
        for (name, _) in backups {
            let backup = Backup::open(&place(&self.w, p).join(name), &key).unwrap();
            known.extend(backup.manifest().forgotten.iter().map(|u| u.to_string()));
        }
        // trying it out says what the restore will
        let tried = self
            .w
            .run(&self.w.restore_args(&["--verify"], &dir, &spare));
        self.w.wipe();
        let mut out = self.w.run(&self.w.restore_args(&[], &dir, &spare));
        self.w.no_leftovers();
        let trusted = out.status.success();
        prop_assert_eq!(tried.status.success(), trusted, "{:?} {:?}", tried, out);
        self.tally.borrow_mut().restores += 1;
        let gap = Backup::open(&dir, &key).unwrap().manifest().gap;
        let one_gap = list.as_ref().is_some_and(|l| l.gap == gap);
        prop_assert!(one_gap || !trusted, "stick {} was trusted: {:?}", s, out);
        if !trusted {
            // rule 5
            let excused = self.sticks[s].tampered || !one_gap;
            prop_assert!(excused, "stick {} was refused: {:?}", s, out);
            prop_assert!(!self.w.home().exists());
            self.tally.borrow_mut().refused += 1;
            let args = self.w.restore_args(&["--record-lost"], &dir, &spare);
            out = self.w.run(&args);
            prop_assert!(out.status.success(), "{:?}", out);
        }
        let said = String::from_utf8(out.stdout).unwrap();
        let again = |said: &str| {
            let line = said.lines().find(|l| l.contains(" thing(s) forgotten"));
            line.map(str::to_owned)
        };
        if trusted {
            let tried = String::from_utf8(tried.stdout).unwrap();
            prop_assert_eq!(again(&tried), again(&said));
        }
        // the new home uses only this stick, and asks about the others
        self.used = list.iter().map(|l| (l.folder, (s, p))).collect();
        self.sticks[s].copy = false;
        self.here = had.clone();
        self.look_before_the_start(&known)?;
        // Every stick is pulled out first: a home that starts beside one
        // forgets what its list names, and would hide that the restore did not.
        let places: Vec<_> = self.sticks.iter().map(|t| t.place).collect();
        for (t, place) in places.iter().enumerate() {
            if place.is_some() {
                self.put(t, None);
            }
        }
        self.look(true)?;
        for (t, place) in places.into_iter().enumerate() {
            if place.is_some() {
                self.put(t, place);
            }
        }
        if self.here != had {
            self.tally.borrow_mut().left_out += 1;
        }

        for n in &self.here {
            let thing = &self.things[*n];
            let all_known = thing.units.iter().all(|u| known.contains(u));
            prop_assert!(!all_known, "{} is back, and the stick names it", n);
            let Some((from, to)) = thing.forgotten else {
                continue;
            };
            // rule 2
            prop_assert!(!self.sticks[s].named.contains(n), "{} is back", n);
            // rule 3
            let Some(list) = list.as_ref().filter(|_| trusted) else {
                prop_assert!(said.contains("may be back. Forget them again"), "{}", said);
                self.tally.borrow_mut().announced += 1;
                continue;
            };
            let told = format!("was last told what was forgotten at {}.", shown(list.as_of));
            let between = |(a, b): &(Timestamp, Timestamp)| {
                let line = format!("forgotten between {} and {} may", shown(*a), shown(*b));
                a.millis() <= from && to <= b.millis() && said.contains(&line)
            };
            let announced = list.as_of.millis() <= from && said.contains(&told)
                || list.unheard.iter().any(between)
                || list.gap.is_some() && said.contains("had no trustworthy record");
            prop_assert!(announced, "{} is back without a word: {}", n, said);
            self.tally.borrow_mut().announced += 1;
        }
        Ok(())
    }

    /// Moves a stick to the drawer, or from it to a free place.
    fn put(&mut self, stick: usize, to: Option<usize>) {
        let from = self.path(stick);
        let was = self.sticks[stick].place;
        self.sticks[stick].place = to;
        fs::rename(&from, self.path(stick)).unwrap();
        if was.is_some() {
            // where nothing is connected is an empty directory
            fs::create_dir(from).unwrap();
        }
    }

    fn tamper(&mut self, p: usize, list: Option<Vec<u8>>) {
        let path = place(&self.w, p).join(RECORD);
        match (self.at(p), list) {
            (Some(s), list) if path.exists() => {
                match list {
                    Some(old) => fs::write(path, old).unwrap(),
                    None => fs::remove_file(path).unwrap(),
                }
                self.sticks[s].tampered = true;
                self.sticks[s].named.clear();
            }
            _ => {}
        }
    }

    fn follow(&mut self, step: &Step) -> TestCaseResult {
        match *step {
            Step::Write(kind) => self.write(kind),
            Step::Forget(n) => self.forget(n)?,
            Step::Backup(n) => self.backup(n)?,
            Step::LoseComputer(n, b) => self.lose_computer(n, b)?,
            Step::Connect(p, s) => {
                let (p, s) = (p % PLACES, s % self.sticks.len());
                if self.sticks[s].place == Some(p) {
                    return Ok(());
                }
                if self.sticks[s].place.is_some() {
                    self.put(s, None);
                }
                if let Some(there) = self.at(p) {
                    self.put(there, None);
                }
                self.put(s, Some(p));
            }
            Step::Disconnect(p) => {
                if let Some(s) = self.at(p % PLACES) {
                    self.put(s, None);
                }
            }
            Step::Copy(s) if self.sticks.len() < MOST_STICKS => {
                let s = s % self.sticks.len();
                let copied = Stick {
                    place: None,
                    copy: true,
                    ..self.sticks[s].clone()
                };
                self.sticks.push(copied);
                copy(&self.path(s), &self.path(self.sticks.len() - 1));
            }
            Step::Copy(_) => {}
            Step::LoseList(p) => self.tamper(p % PLACES, None),
            Step::OldList(p, l) => {
                let p = p % PLACES;
                let lists = self.at(p).map(|s| &self.sticks[s].old_lists);
                let lists = lists.filter(|all| !all.is_empty());
                let old = lists.map(|all| all[l % all.len()].clone());
                if old.is_some() {
                    self.tamper(p, old);
                }
            }
        }
        Ok(())
    }
}

fn place(w: &World, n: usize) -> PathBuf {
    w.dir.path().join(format!("place-{n}"))
}

/// E3. See the top of this file.
#[test]
fn no_order_with_two_sticks_brings_something_back_unannounced() {
    let asked_for = std::env::var_os("PROPTEST_CASES").is_some();
    let mut config = ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    if !asked_for {
        // these notice most of the defects planted for the Build Record
        (config.cases, config.rng_seed) = (12, RngSeed::Fixed(7));
    }
    let tally = RefCell::new(Tally::default());
    let result = TestRunner::new(config).run(&steps(), |steps| {
        let mut diary = Diary::new(&tally);
        steps.iter().try_for_each(|step| diary.follow(step))
    });
    match result {
        Ok(()) => {}
        Err(TestError::Fail(why, steps)) => panic!("{why}\nafter {steps:?}"),
        Err(e) => panic!("{e}"),
    }
    let t = tally.into_inner();
    writeln!(std::io::stderr(), "E3: {t:?}").unwrap();
    // the gate's orders reach what they are here for
    let reached = [
        t.left_out,
        t.refused,
        t.announced,
        t.behind,
        t.copies,
        t.restores,
    ];
    assert!(asked_for || reached.iter().all(|n| *n > 0), "{t:?}");
}
