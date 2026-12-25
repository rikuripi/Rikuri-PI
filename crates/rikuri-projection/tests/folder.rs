//! T01.16 for the folder: an unchanged page is written again without an edit
//! being reported, a changed one is kept first, and neither a stop nor an
//! editor at any moment of a build loses a byte somebody wrote.
#![cfg(unix)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Seek, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use rikuri_domain::PrivacyClass;
use rikuri_projection::*;

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        pub dir: tempfile::TempDir,
        pub folder: Folder,
        /// What was kept: path, text and the base's text. As the daemon
        /// does, the same edit is not kept twice.
        pub kept: BTreeSet<(String, String, String)>,
    }

    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        World {
            folder: Folder::new(dir.path()),
            dir,
            kept: BTreeSet::new(),
        }
    }

    pub fn page(path: &str, text: &str) -> Page {
        Page {
            path: path.into(),
            text: text.into(),
            record: None,
            sources: vec![],
            units: vec![],
            privacy_class: PrivacyClass::Normal,
        }
    }

    impl World {
        pub fn at(&self, path: &str) -> PathBuf {
            self.folder.pages().join(path)
        }
        pub fn read(&self, path: &str) -> String {
            fs::read_to_string(self.at(path)).unwrap()
        }
        pub fn type_in(&self, path: &str, text: &str) {
            fs::write(self.at(path), text).unwrap();
        }
        pub fn try_build(
            &mut self,
            pages: &[Page],
            watch: &mut dyn FnMut(Step, &Path) -> io::Result<()>,
        ) -> Result<Report, ProjectionError> {
            let kept = &mut self.kept;
            let mut keep = |e: &Edit<'_>| {
                kept.insert((e.path.into(), e.text.into(), e.base.text.clone()));
                Ok(())
            };
            self.folder.build(pages, &mut keep, watch)
        }
        pub fn build(&mut self, pages: &[Page]) -> Report {
            self.try_build(pages, &mut |_, _| Ok(())).unwrap()
        }
        pub fn forget(&self, path: &str, text: &str) {
            self.folder.forget(path, text, &mut |_, _| Ok(())).unwrap();
        }
        pub fn status(&self, pages: &[Page]) -> Status {
            self.folder.status(pages).unwrap()
        }
        pub fn manifest(&self) -> PathBuf {
            self.dir.path().join("knowledge/projection.json")
        }
        pub fn work(&self) -> PathBuf {
            self.dir.path().join("knowledge/projection-work")
        }
        pub fn aside(&self) -> Vec<PathBuf> {
            let all = fs::read_dir(self.work()).unwrap();
            all.map(|e| e.unwrap().path()).collect()
        }
        /// Every page there is, and its text.
        pub fn all(&self) -> BTreeMap<String, String> {
            let mut found = BTreeMap::new();
            for folder in ["", "concepts/", "claims/"] {
                for entry in fs::read_dir(self.at(folder)).unwrap() {
                    let entry = entry.unwrap();
                    if entry.path().is_file() {
                        let name = format!("{folder}{}", entry.file_name().display());
                        found.insert(name, fs::read_to_string(entry.path()).unwrap());
                    }
                }
            }
            found
        }
        pub fn kept_texts(&self) -> Vec<&str> {
            self.kept.iter().map(|(_, t, _)| t.as_str()).collect()
        }
    }

    pub fn texts(pages: &[Page]) -> BTreeMap<String, String> {
        let pairs = pages.iter().map(|p| (p.path.clone(), p.text.clone()));
        pairs.collect()
    }

    pub fn before() -> Vec<Page> {
        vec![
            page("Index.md", "index 1"),
            page("concepts/same.md", "same"),
            page("concepts/old.md", "old 1"),
            page("concepts/edited.md", "edited 1"),
            page("claims/gone.md", "gone 1"),
            page("claims/gone too.md", "gone too 1"),
        ]
    }

    pub fn after() -> Vec<Page> {
        vec![
            page("Index.md", "index 2"),
            page("concepts/same.md", "same"),
            page("concepts/old.md", "old 2"),
            page("concepts/edited.md", "edited 2"),
            page("claims/new.md", "new 2"),
        ]
    }

    /// Built once, then two pages changed by hand.
    pub fn edited_world() -> World {
        let mut w = world();
        w.build(&before());
        w.type_in("concepts/edited.md", "my own words");
        w.type_in("claims/gone too.md", "my other words");
        w
    }

    pub fn both_edits() -> BTreeSet<(String, String, String)> {
        let edit = |path: &str, text: &str, base: &str| (path.into(), text.into(), base.into());
        BTreeSet::from([
            edit("concepts/edited.md", "my own words", "edited 1"),
            edit("claims/gone too.md", "my other words", "gone too 1"),
        ])
    }

    /// Whether the words are in the folder, in the work folder or kept.
    pub fn somewhere(w: &World, words: &str) -> bool {
        let files = w.all().into_values();
        let aside = w
            .aside()
            .into_iter()
            .map(|p| fs::read_to_string(p).unwrap());
        let kept = w.kept.iter().map(|(_, text, _)| text.clone());
        files.chain(aside).chain(kept).any(|t| t == words)
    }

    /// How an editor saves.
    #[derive(Debug, Clone, Copy)]
    pub enum Editor {
        InPlace,
        ByRename,
    }

    pub fn save(how: Editor, path: &Path, text: &str) {
        match how {
            Editor::InPlace => fs::write(path, text).unwrap(),
            Editor::ByRename => {
                let temp = path.with_file_name(".swap");
                fs::write(&temp, text).unwrap();
                fs::rename(&temp, path).unwrap();
            }
        }
    }
}
use support::*;

#[test]
fn an_unchanged_folder_is_written_again_without_a_warning() {
    let mut w = world();
    assert_eq!(w.status(&before()).outdated, 6);
    assert!(!w.status(&before()).built);
    let first = w.build(&before());
    assert_eq!((first.written, first.unchanged), (6, 0));
    assert_eq!(w.all(), texts(&before()));
    let now = w.status(&before());
    assert!(now.built);
    assert_eq!((now.current, now.outdated), (6, 0));
    let again = w.build(&before());
    let nothing = Report {
        unchanged: 6,
        ..Report::default()
    };
    assert_eq!(again, nothing);

    // and from other records
    let status = w.status(&after());
    // written: Index, old, edited, new; removed: gone, gone too
    assert_eq!((status.current, status.outdated), (1, 6));
    let next = w.build(&after());
    assert_eq!((next.written, next.unchanged, next.removed), (4, 1, 2));
    assert_eq!(next.kept + next.blocked.len() + next.unknown.len(), 0);
    assert_eq!(w.all(), texts(&after()));
    // a page the owner deleted comes back
    fs::remove_file(w.at("claims/new.md")).unwrap();
    assert_eq!(w.status(&after()).outdated, 1);
    assert_eq!(w.build(&after()).written, 1);
    assert_eq!(w.all(), texts(&after()));
    assert!(w.kept.is_empty());
}

#[test]
fn an_edit_is_kept_with_its_base_and_only_then_replaced() {
    let mut w = edited_world();
    let status = w.status(&after());
    assert_eq!(status.edited, ["claims/gone too.md", "concepts/edited.md"]);
    let report = w.build(&after());
    assert_eq!((report.kept, report.written, report.removed), (2, 4, 2));
    assert!(report.blocked.is_empty());
    assert_eq!(w.kept, both_edits());
    assert_eq!(w.all(), texts(&after()));

    // also when the records did not change
    w.type_in("Index.md", "index 2, and more");
    assert_eq!(w.build(&after()).kept, 1);
    assert_eq!(w.read("Index.md"), "index 2");
    // an edit that says just what the new page says is none
    w.type_in("Index.md", "index 1");
    let report = w.build(&before());
    assert_eq!(report.kept, 0);
    assert_eq!(w.kept.len(), 3);
}

#[test]
fn an_edit_that_cannot_be_kept_stays() {
    let w = edited_world();
    for _ in 0..2 {
        let mut full = |_: &Edit<'_>| Err("the disk is full".to_owned());
        let build = w.folder.build(&after(), &mut full, &mut |_, _| Ok(()));
        let report = build.unwrap();
        assert_eq!(report.kept, 0);
        let left: Vec<&str> = report.blocked.iter().map(|b| b.path.as_str()).collect();
        assert_eq!(left, ["claims/gone too.md", "concepts/edited.md"]);
        assert!(report.blocked[0].reason.contains("the disk is full"));
        assert_eq!(w.read("concepts/edited.md"), "my own words");
        assert_eq!(w.read("claims/gone too.md"), "my other words");
        // the rest went on
        assert_eq!(w.read("concepts/old.md"), "old 2");
        assert_eq!(w.status(&after()).edited.len(), 2);
    }
    let mut w = w;
    assert_eq!(w.build(&after()).kept, 2);
    assert_eq!(w.kept, both_edits());
}

#[test]
fn a_stop_at_any_step_loses_nothing_and_warns_of_nothing() {
    let mut stops = 0;
    loop {
        let mut w = edited_world();
        // so that every kind of step is there: something to tidy
        w.type_in("Index.md", "index 0");
        w.build(&before());
        w.kept.clear();
        w.type_in("concepts/edited.md", "my own words");
        w.type_in("claims/gone too.md", "my other words");
        let mut left = stops;
        let stopped = w.try_build(&after(), &mut |_, _| {
            if left == 0 {
                return Err(io::Error::other("stopped"));
            }
            left -= 1;
            Ok(())
        });
        for words in ["my own words", "my other words"] {
            assert!(somewhere(&w, words), "stop {stops}: {words:?} is lost");
        }
        let done = stopped.is_ok();
        let report = w.build(&after());
        assert!(report.blocked.is_empty(), "stop {stops}: {report:?}");
        assert!(report.unknown.is_empty(), "stop {stops}: {report:?}");
        assert_eq!(w.all(), texts(&after()), "stop {stops}");
        assert_eq!(w.kept, both_edits(), "stop {stops}");
        w.build(&after());
        assert_eq!(w.kept, both_edits(), "stop {stops}");
        assert!(w.aside().is_empty(), "stop {stops}: {:?}", w.aside());
        if done {
            break;
        }
        stops += 1;
    }
    // two saves, and for each of six pages up to four steps
    assert!(stops > 20, "only {stops} steps");
}

#[test]
fn an_editor_that_saves_at_any_step_is_not_overwritten() {
    let targets = [
        "concepts/edited.md",
        "concepts/old.md",
        "claims/gone.md",
        "claims/new.md",
    ];
    for how in [Editor::InPlace, Editor::ByRename] {
        for target in targets {
            let mut moment = 0;
            loop {
                let at = format!("{how:?} {target} at step {moment}");
                let mut w = edited_world();
                let path = w.at(target);
                let mut left = moment;
                let mut saved = false;
                w.try_build(&after(), &mut |_, _| {
                    if left == 0 {
                        save(how, &path, "typed just now");
                        saved = true;
                    }
                    left -= 1;
                    Ok(())
                })
                .unwrap();
                if !saved {
                    assert!(moment > 10, "{at}");
                    break;
                }
                assert!(somewhere(&w, "typed just now"), "{at}: lost");
                w.build(&after());
                let last = w.build(&after());
                // a new file that was there first is not ours to touch
                let stays = w.at(target).exists() && w.read(target) == "typed just now";
                assert!(
                    stays || w.kept_texts().contains(&"typed just now"),
                    "{at}: lost at the next build"
                );
                assert_eq!(
                    stays,
                    !last.blocked.is_empty() || !last.unknown.is_empty(),
                    "{at}: {last:?}"
                );
                let mut others = w.kept.clone();
                others.retain(|(_, text, _)| text != "typed just now");
                assert!(others.is_subset(&both_edits()), "{at}: {others:?}");
                moment += 1;
            }
        }
    }
}

#[test]
fn an_editor_that_still_has_the_old_page_open_is_heard() {
    let mut w = world();
    w.build(&before());
    let mut open = fs::File::options()
        .write(true)
        .open(w.at("concepts/old.md"))
        .unwrap();
    w.build(&after());
    open.rewind().unwrap();
    open.write_all(b"written late").unwrap();
    // the page is the new one, and nothing is lost
    assert_eq!(w.read("concepts/old.md"), "old 2");
    w.folder.clear().unwrap();
    assert_eq!(w.aside().len(), 1);
    // it cannot be kept yet
    let mut full = |_: &Edit<'_>| Err("no room".to_owned());
    for _ in 0..2 {
        let report = w.folder.build(&after(), &mut full, &mut |_, _| Ok(()));
        let report = report.unwrap();
        assert!(report.blocked[0].reason.contains("no room"), "{report:?}");
        assert_eq!(w.aside().len(), 1);
    }
    assert_eq!(w.build(&after()).kept, 1);
    let edit = ("concepts/old.md", "written late", "old 1");
    assert!(
        w.kept
            .contains(&(edit.0.into(), edit.1.into(), edit.2.into()))
    );
    assert!(w.aside().is_empty());
}

#[test]
fn what_is_not_ours_is_never_touched() {
    let mut w = world();
    w.build(&before());
    w.type_in("My note.md", "mine");
    w.type_in("concepts/Mine too.md", "mine too");
    fs::create_dir(w.at("My folder")).unwrap();
    w.type_in("My folder/a.md", "a");
    fs::create_dir(w.at(".obsidian")).unwrap();
    w.type_in(".obsidian/app.json", "{}");
    // where a page is to go
    w.type_in("claims/new.md", "I was here first");
    let unknown = ["My folder", "My note.md", "concepts/Mine too.md"];
    let status = w.status(&after());
    assert_eq!(status.unknown, unknown);
    assert_eq!(status.blocked[0].path, "claims/new.md");
    let report = w.build(&after());
    assert_eq!(report.unknown, unknown);
    assert_eq!(report.blocked.len(), 1);
    assert_eq!(report.blocked[0].path, "claims/new.md");
    assert_eq!(w.read("claims/new.md"), "I was here first");
    assert_eq!(w.read("My note.md"), "mine");
    assert_eq!(w.read("My folder/a.md"), "a");
    assert_eq!(w.read(".obsidian/app.json"), "{}");
    assert!(w.kept.is_empty());
    // moved away, the page comes
    fs::remove_file(w.at("claims/new.md")).unwrap();
    assert!(w.build(&after()).blocked.is_empty());
    assert_eq!(w.read("claims/new.md"), "new 2");
}

#[test]
fn a_page_that_became_something_else_is_left() {
    let mut w = world();
    w.build(&before());
    let elsewhere = w.dir.path().join("elsewhere.md");
    fs::write(&elsewhere, "old 1").unwrap();
    fs::remove_file(w.at("concepts/old.md")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, w.at("concepts/old.md")).unwrap();
    fs::remove_file(w.at("claims/gone.md")).unwrap();
    fs::create_dir(w.at("claims/gone.md")).unwrap();
    fs::write(w.at("Index.md"), [0xff, 0xfe]).unwrap();
    let huge = fs::File::create(w.at("concepts/edited.md")).unwrap();
    huge.set_len(MAX_PAGE_BYTES as u64 + 1).unwrap();
    for _ in 0..2 {
        let report = w.build(&after());
        let blocked: Vec<_> = report.blocked.iter().map(|b| b.path.as_str()).collect();
        assert_eq!(
            blocked,
            [
                "Index.md",
                "claims/gone.md",
                "concepts/edited.md",
                "concepts/old.md"
            ]
        );
        assert!(report.blocked[0].reason.contains("not text"));
        assert!(report.blocked[2].reason.contains("too large"));
    }
    assert!(w.at("concepts/old.md").is_symlink());
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "old 1");
    assert_eq!(fs::read(w.at("Index.md")).unwrap(), [0xff, 0xfe]);
    assert!(w.kept.is_empty());
    // the largest page that can be kept
    fs::write(w.at("concepts/edited.md"), "x".repeat(MAX_PAGE_BYTES)).unwrap();
    assert_eq!(w.build(&after()).kept, 1);
}

/// Without a manifest nobody can tell an old page from an edit.
#[test]
fn a_lost_or_damaged_manifest_makes_conflicts_not_losses() {
    let sound = |w: &World| fs::read_to_string(w.manifest()).unwrap();
    type Damage = fn(&World, String);
    let damages: [(&str, Damage); 8] = [
        ("gone", |w, _| fs::remove_file(w.manifest()).unwrap()),
        ("cut", |w, m| {
            fs::write(w.manifest(), &m[..m.len() / 2]).unwrap()
        }),
        ("another text", |w, m| {
            fs::write(w.manifest(), m.replace("old 1", "old 9")).unwrap();
        }),
        ("another version", |w, m| {
            fs::write(w.manifest(), m.replace("\"version\":1", "\"version\":2")).unwrap();
        }),
        ("a path outside", |w, m| {
            fs::write(w.manifest(), m.replace("concepts/old.md", "../old.md")).unwrap();
        }),
        ("a hidden path", |w, m| {
            fs::write(
                w.manifest(),
                m.replace("concepts/old.md", "concepts/.old.md"),
            )
            .unwrap();
        }),
        ("not a page", |w, m| {
            fs::write(
                w.manifest(),
                m.replace("concepts/old.md", "concepts/old.txt"),
            )
            .unwrap();
        }),
        ("a deeper path", |w, m| {
            fs::write(
                w.manifest(),
                m.replace("concepts/old.md", "concepts/a/old.md"),
            )
            .unwrap();
        }),
    ];
    for (what, damage) in damages {
        let mut w = edited_world();
        damage(&w, sound(&w));
        assert_eq!(w.status(&after()).history_lost, what != "gone", "{what}");
        assert_eq!(w.status(&after()).built, what != "gone", "{what}");
        let report = w.build(&after());
        assert_eq!(report.history_lost, what != "gone", "{what}");
        let blocked: Vec<_> = report.blocked.iter().map(|b| b.path.as_str()).collect();
        // same.md is what it should be, whoever wrote it
        assert_eq!(
            blocked,
            ["Index.md", "concepts/edited.md", "concepts/old.md"],
            "{what}"
        );
        assert_eq!(
            report.unknown,
            ["claims/gone too.md", "claims/gone.md"],
            "{what}"
        );
        assert_eq!((report.unchanged, report.written), (1, 1), "{what}");
        assert_eq!(w.read("concepts/edited.md"), "my own words", "{what}");
        assert_eq!(w.read("claims/gone too.md"), "my other words", "{what}");
        assert!(w.kept.is_empty(), "{what}");
    }
}

/// The names in the manifest are files to remove, so only our own count.
#[test]
fn a_file_set_aside_that_nothing_explains_stays() {
    let mut w = world();
    w.build(&before());
    w.build(&after());
    let aside = w.aside();
    assert_eq!(aside.len(), 5);
    let m = fs::read_to_string(w.manifest()).unwrap();
    let name = aside[0].file_name().unwrap().to_str().unwrap();
    for other in ["../projection.json", "old-1-1", "old-", "new-page"] {
        fs::write(w.manifest(), m.replace(name, other)).unwrap();
        assert!(w.status(&after()).history_lost, "{other}");
    }
    // changed since, and the manifest is gone: whose it was is not known
    fs::write(&aside[0], "changed").unwrap();
    fs::remove_file(w.manifest()).unwrap();
    fs::write(w.work().join("my file"), "mine").unwrap();
    fs::write(w.work().join("new-page"), "half a pa").unwrap();
    let report = w.build(&after());
    assert_eq!(report.blocked.len(), 2);
    assert_eq!(w.aside().len(), 2);
    assert_eq!(fs::read_to_string(&aside[0]).unwrap(), "changed");
    assert_eq!(
        fs::read_to_string(w.work().join("my file")).unwrap(),
        "mine"
    );
    assert!(w.kept.is_empty());
}

/// After a build an edited page is still aside; a forget may not wait.
#[test]
fn clearing_leaves_no_word_of_a_kept_edit() {
    let mut w = edited_world();
    w.folder.clear().unwrap();
    w.build(&after());
    assert_eq!(w.aside().len(), 5);
    let hash = blake3::hash(b"my own words").to_hex().to_string();
    assert!(fs::read_to_string(w.manifest()).unwrap().contains(&hash));
    w.folder.clear().unwrap();
    assert!(w.aside().is_empty());
    let manifest = fs::read_to_string(w.manifest()).unwrap();
    assert!(!manifest.contains(&hash) && !manifest.contains("my own words"));
    assert_eq!(w.build(&after()).unchanged, 5);
    // nothing was ever built: nothing to clear
    world().folder.clear().unwrap();
}

#[test]
fn everything_is_the_owners_alone_and_in_the_folder() {
    let mut w = world();
    w.build(&before());
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    for dir in [w.at(""), w.at("concepts"), w.at("claims"), w.work()] {
        assert_eq!(mode(&dir), 0o700, "{}", dir.display());
    }
    for file in [w.at("Index.md"), w.at("concepts/same.md"), w.manifest()] {
        assert_eq!(mode(&file), 0o600, "{}", file.display());
    }
    // a folder that is a link could be anywhere
    let elsewhere = w.dir.path().join("elsewhere");
    fs::rename(w.at("concepts"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, w.at("concepts")).unwrap();
    let refused = w.try_build(&after(), &mut |_, _| Ok(())).unwrap_err();
    assert!(
        refused.to_string().contains("not a file or a link"),
        "{refused}"
    );
    assert_eq!(
        fs::read_to_string(elsewhere.join("old.md")).unwrap(),
        "old 1"
    );
}

/// Stopped anywhere, and then the records changed: the page that was just
/// written is still known as ours, not taken for an edit.
#[test]
fn a_stop_before_yet_another_version_warns_of_nothing() {
    let third: Vec<Page> = after()
        .iter()
        .map(|p| page(&p.path, &format!("{} third", p.text)))
        .collect();
    for stop in 0.. {
        let mut w = edited_world();
        let mut step = 0;
        let stopped = w.try_build(&after(), &mut |_, _| {
            step += 1;
            match step > stop {
                true => Err(io::Error::other("stopped")),
                false => Ok(()),
            }
        });
        w.build(&third);
        assert_eq!(w.all(), texts(&third), "stop {stop}");
        assert_eq!(w.kept, both_edits(), "stop {stop}");
        if stopped.is_ok() {
            assert!(stop > 5, "only {stop} steps");
            return;
        }
    }
}

/// Putting back what a page said before is an edit like any other.
#[test]
fn an_older_page_put_back_is_an_edit() {
    let mut w = world();
    w.build(&before());
    w.build(&after());
    w.type_in("concepts/old.md", "old 1");
    assert_eq!(w.status(&after()).edited, ["concepts/old.md"]);
    assert_eq!(w.build(&after()).kept, 1);
    let edit = ("concepts/old.md", "old 1", "old 2");
    let kept = w.kept.iter().map(|(p, t, b)| (&**p, &**t, &**b));
    assert_eq!(kept.collect::<Vec<_>>(), [edit]);
}

#[test]
fn nothing_is_written_when_nothing_changed() {
    let mut w = world();
    w.build(&before());
    let steps = &mut 0;
    let r = w.try_build(&before(), &mut |_, _| {
        *steps += 1;
        Ok(())
    });
    assert_eq!((r.unwrap().unchanged, *steps), (6, 0));
}

/// A page the owner deleted, whose record is gone as well.
#[test]
fn a_page_that_is_gone_already_is_not_removed() {
    let mut w = world();
    w.build(&before());
    fs::remove_file(w.at("claims/gone.md")).unwrap();
    assert_eq!(w.build(&after()).removed, 1, "only the other one");
    assert!(
        !fs::read_to_string(w.manifest())
            .unwrap()
            .contains("claims/gone.md")
    );
}

/// The same words typed in two pages are two files moved aside.
#[test]
fn the_same_edit_of_two_pages_is_two() {
    let mut w = world();
    w.build(&before());
    w.type_in("concepts/old.md", "the same");
    w.type_in("concepts/edited.md", "the same");
    assert_eq!(w.build(&before()).kept, 2);
    let aside = w.aside();
    assert_eq!(aside.len(), 2, "{aside:?}");
    assert_eq!(w.build(&before()).blocked, []);
    assert!(w.aside().is_empty());
}

/// A page taken away while it is replaced leaves nothing to lose.
#[test]
fn a_page_that_vanishes_is_written_again() {
    let mut w = world();
    w.build(&before());
    let page = w.at("concepts/old.md");
    let r = w.try_build(
        &after(),
        &mut |step, path| match step == Step::Move && path == page {
            true => fs::remove_file(path),
            false => Ok(()),
        },
    );
    assert_eq!(r.unwrap().blocked, []);
    assert_eq!(w.all(), texts(&after()));
}

/// What the disk refuses fails the build or the comparison; it is never
/// taken for a file that is not there, or for somebody else's.
#[test]
fn a_disk_that_fails_is_not_an_empty_folder() {
    // a page to be removed cannot be moved
    let mut w = world();
    w.build(&before());
    let fewer = &before()[..4];
    let name = format!("old-{}-0", blake3::hash(b"gone 1").to_hex());
    let in_the_way = w.work().join(name);
    let r = w.try_build(fewer, &mut |step, path| match step == Step::Move
        && path.ends_with("gone.md")
    {
        true => fs::create_dir(&in_the_way),
        false => Ok(()),
    });
    assert!(r.is_err(), "{r:?}");
    assert_eq!(w.read("claims/gone.md"), "gone 1");

    // the folder a page goes to is gone for a moment
    let mut w = world();
    w.build(&before());
    let (claims, away) = (w.at("claims"), w.dir.path().join("away"));
    let more = [
        page("claims/more.md", "more"),
        page("concepts/more.md", "more"),
    ];
    let more = [before(), more.to_vec()].concat();
    let r = w.try_build(&more, &mut |step, path| match step {
        Step::Publish if path.starts_with(&claims) => fs::rename(&claims, &away),
        Step::Stage if away.exists() => fs::rename(&away, &claims),
        _ => Ok(()),
    });
    assert!(r.is_err(), "{r:?}");

    // a file where a folder of pages was
    let w = world();
    fs::create_dir_all(w.at("concepts")).unwrap();
    fs::write(w.at("claims"), "a file").unwrap();
    assert!(w.folder.status(&[page("Index.md", "i")]).is_err());

    // a place the disk cannot have
    let w = world();
    fs::create_dir_all(w.at("concepts")).unwrap();
    let long = format!("concepts/{}.md", "a".repeat(300));
    assert!(w.folder.status(&[page(&long, "l")]).is_err());

    // a manifest that cannot be read is not one that is not there
    let mut w = world();
    w.build(&before());
    fs::remove_file(w.manifest()).unwrap();
    fs::create_dir(w.manifest()).unwrap();
    assert!(w.folder.status(&before()).is_err());
    assert!(w.try_build(&after(), &mut |_, _| Ok(())).is_err());
    assert_eq!(w.all(), texts(&before()));
}

/// Not shown where nothing is forbidden, as for `root`.
#[test]
fn what_may_not_be_read_or_removed_is_reported() {
    let mut w = edited_world();
    let closed = w.at("concepts/old.md");
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(&closed, 0o000);
    if fs::read(&closed).is_ok() {
        return;
    }
    let r = w.build(&after());
    let blocked: Vec<_> = r.blocked.iter().map(|b| b.path.as_str()).collect();
    assert_eq!(blocked, ["concepts/old.md"]);
    mode(&w.work(), 0o500);
    assert!(w.folder.clear().is_err());
    mode(&w.work(), 0o700);
    w.folder.clear().unwrap();
}

#[test]
fn a_page_of_32_mib_is_still_a_page() {
    assert_eq!(MAX_PAGE_BYTES, 33_554_432);
}

/// Stopped once or twice, with or without the clearing a start does: an edit
/// of a page of ours is kept with the page it was made on, not another
/// version of it.
#[test]
fn an_edit_after_a_stop_has_the_page_it_was_made_on() {
    let version = |v: &str| vec![page("Index.md", v), page("claims/a.md", &format!("a {v}"))];
    let [one, two, three, four] = ["1", "2", "3", "4"].map(version);
    let stop_at = |w: &mut World, pages: &[Page], stop: usize| {
        let mut step = 0;
        let r = w.try_build(pages, &mut |_, _| {
            step += 1;
            match step > stop {
                true => Err(io::Error::other("stopped")),
                false => Ok(()),
            }
        });
        r.is_ok()
    };
    let (mut first, mut done) = (0, false);
    while !done {
        for second in 0.. {
            let mut again = false;
            for clear in [false, true] {
                let mut w = world();
                w.build(&one);
                done = stop_at(&mut w, &two, first);
                if clear {
                    w.folder.clear().unwrap();
                }
                // no second build in the first round
                again = second > 0 && stop_at(&mut w, &three, second - 1);
                if clear {
                    w.folder.clear().unwrap();
                }
                let mut edits = BTreeSet::new();
                for (path, text) in w.all() {
                    let mine = format!("{text}, and mine");
                    w.type_in(&path, &mine);
                    edits.insert((path, mine, text));
                }
                w.build(&four);
                assert_eq!(w.kept, edits, "stops {first}, {second}, clear {clear}");
                assert_eq!(w.all(), texts(&four));
            }
            if again {
                break;
            }
        }
        first += 1;
    }
    assert!(first > 5, "only {first} steps");
}

/// Only the very edit, in a page of ours, is taken away.
#[test]
fn forgetting_takes_only_that_edit() {
    let w = edited_world();
    let path = "concepts/edited.md";
    for (path, text) in [
        (path, "my own word"),
        ("concepts/none.md", "my own words"),
        ("concepts/old.md", "my own words"),
    ] {
        w.forget(path, text);
        assert_eq!(w.read("concepts/edited.md"), "my own words");
        assert_eq!(w.all().len(), 6);
        assert!(w.folder.may_hold(None, None).unwrap());
    }
    // never outside the pages, nor what is hidden there
    for path in [
        "../mine.md",
        "concepts/../../mine.md",
        ".mine.md",
        "mine.txt",
    ] {
        fs::write(w.at("").join(path), "my own words").unwrap();
        w.forget(path, "my own words");
        assert_eq!(w.read(path), "my own words");
    }
    fs::remove_file(w.at("mine.txt")).unwrap();
    w.forget(path, "my own words");
    assert!(!w.at(path).exists());
    assert_eq!(w.aside(), Vec::<PathBuf>::new());
    // the other edited page
    assert!(w.folder.may_hold(None, None).unwrap());
    w.forget("claims/gone too.md", "my other words");
    assert!(!w.folder.may_hold(None, None).unwrap());
    // where nothing was ever built
    let w = world();
    w.forget(path, "my own words");
    assert!(!w.folder.may_hold(None, None).unwrap());
}

/// A page about something else does not matter; one that cannot be read, or
/// a file moved aside that nothing explains, does.
#[test]
fn what_may_hold_words_is_said() {
    let about = |n: u8| {
        let id = format!("concept_01M3250V00000000000000000{n}");
        Some(id.parse::<rikuri_domain::AnyId>().unwrap())
    };
    let mut pages = before();
    pages[2].record = about(1);
    pages[3].record = about(2);
    let mut w = world();
    w.build(&pages);
    w.type_in("concepts/old.md", "mine");
    assert!(w.folder.may_hold(about(1), None).unwrap());
    assert!(!w.folder.may_hold(about(2), None).unwrap());
    assert!(!w.folder.may_hold(None, None).unwrap());
    // replaced: now the page moved aside holds it
    w.build(&pages);
    assert!(w.folder.may_hold(about(1), None).unwrap());
    assert!(!w.folder.may_hold(about(2), None).unwrap());
    w.folder.clear().unwrap();
    assert!(!w.folder.may_hold(about(1), None).unwrap());
    // a page of ours half made is nobody's words
    fs::write(w.work().join("new-page"), "ours").unwrap();
    assert!(!w.folder.may_hold(about(1), None).unwrap());
    fs::remove_file(w.at("concepts/edited.md")).unwrap();
    assert!(!w.folder.may_hold(about(2), None).unwrap());
    fs::create_dir(w.at("concepts/edited.md")).unwrap();
    assert!(w.folder.may_hold(about(2), None).unwrap());
    fs::write(w.work().join("strange"), "?").unwrap();
    assert!(w.folder.may_hold(about(1), None).unwrap());
}

/// An editor that saves while the edit is taken away is not overwritten.
#[test]
fn an_editor_that_saves_during_a_forget_is_heard() {
    let path = "concepts/edited.md";
    for how in [Editor::InPlace, Editor::ByRename] {
        for back in [false, true] {
            let w = edited_world();
            let page = w.at(path);
            let mut watch = |step: Step, at: &Path| {
                match step {
                    Step::Move => save(how, at, "newer words"),
                    // and once more where the page was
                    _ if back => save(how, &page, "newest words"),
                    _ => {}
                }
                Ok(())
            };
            w.folder.forget(path, "my own words", &mut watch).unwrap();
            let now = if back { "newest words" } else { "newer words" };
            assert_eq!(w.read(path), now);
            assert!(somewhere(&w, "newer words"));
            assert_eq!(w.aside().len(), usize::from(back));
            assert!(w.folder.may_hold(None, None).unwrap());
        }
    }
}

/// A page moved aside by an earlier build, which could not be cleared, says
/// nothing about what a later stopped build did.
#[test]
fn an_older_page_left_aside_proves_nothing_about_a_later_stop() {
    let path = "Index.md";
    // the texts come back, so they alone do not tell the builds apart either
    for last in ["v3", "v1"] {
        for stop in 0..8 {
            for (clear, mine) in [(false, false), (false, true), (true, false), (true, true)] {
                let at = format!("{last}, stop {stop}, clear {clear}, mine {mine}");
                let mut w = world();
                w.build(&[page(path, "v0")]);
                w.build(&[page(path, "v1")]);
                fs::write(&w.aside()[0], b"\xff").unwrap();
                assert_eq!(w.build(&[page(path, "v0")]).blocked.len(), 1);
                let mut step = 0;
                let _ = w.try_build(&[page(path, last)], &mut |_, _| {
                    step += 1;
                    match step > stop {
                        true => Err(io::Error::other("stopped")),
                        false => Ok(()),
                    }
                });
                if clear {
                    w.folder.clear().unwrap();
                }
                let mut edits = BTreeSet::new();
                if mine && w.at(path).exists() {
                    let base = w.read(path);
                    let text = format!("{base} mine");
                    w.type_in(path, &text);
                    edits.insert((path.to_owned(), text, base));
                }
                w.build(&[page(path, "end")]);
                assert_eq!(w.kept, edits, "{at}");
                assert_eq!(w.read(path), "end", "{at}");
            }
        }
    }
}

/// With the words at hand every file is looked into; without them, one that
/// is not known may hold anything.
#[test]
fn forgotten_words_are_looked_for_in_every_file() {
    let about = |n: u8| {
        let id = format!("concept_01M3250V00000000000000000{n}");
        Some(id.parse::<rikuri_domain::AnyId>().unwrap())
    };
    let mut pages = before();
    pages[2].record = about(1);
    pages[3].record = about(2);
    let mut w = world();
    w.build(&pages);
    let kept = Some(("concepts/old.md", "words"));
    let holds = |w: &World, kept| w.folder.may_hold(about(1), kept).unwrap();
    assert!(!holds(&w, kept));
    // ours as it is, even with the same words on it
    assert!(!holds(&w, Some(("concepts/old.md", "same"))));
    // another page that was changed, but not to these words
    w.type_in("concepts/edited.md", "else");
    assert!(!holds(&w, kept) && !holds(&w, None));
    w.type_in("concepts/edited.md", "the words are here");
    assert!(holds(&w, kept) && !holds(&w, None));
    w.type_in("concepts/edited.md", "edited 1");
    // a file of somebody's
    w.type_in("notes.md", "else");
    assert!(!holds(&w, kept) && holds(&w, None));
    w.type_in("notes.md", "words");
    assert!(holds(&w, kept));
    // an edit without a word
    assert!(!holds(&w, Some(("concepts/old.md", ""))));
    fs::remove_file(w.at("notes.md")).unwrap();
    // its own place counts whatever was typed there, manifest or not
    w.type_in("concepts/old.md", "else");
    assert!(holds(&w, kept) && holds(&w, None));
    fs::remove_file(w.manifest()).unwrap();
    assert!(holds(&w, kept));
    fs::remove_file(w.at("concepts/old.md")).unwrap();
    assert!(!holds(&w, kept));
    // and what cannot be looked into
    fs::create_dir(w.at("claims/folder")).unwrap();
    assert!(holds(&w, kept));
}
