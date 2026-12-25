//! S01.10 (ADR 0014): what a backup folder promises. A backup is whole or
//! refused, a stopped or failed write harms nothing that was there, and the
//! record is only trusted if no backup beside it knows more.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rikuri_backup::{
    Backup, BackupError, BackupFolder, Forgotten, KnownFolder, MANIFEST, Manifest, NewBackup,
    Origin, OtherFolder, RECORD,
};
use rikuri_content::{BackupKey, ContentError, ContentStore, SecretKey};
use rikuri_domain::{BackupFolderId, BackupId, ContentId, DeletionUnitId, Timestamp};
use rikuri_storage::{Store, StoreFailure};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

const PART: usize = 1024;

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        pub dir: tempfile::TempDir,
        pub key: BackupKey,
        pub ids: FixtureIds,
    }

    pub fn key(byte: u8) -> BackupKey {
        let dir = tempfile::tempdir().unwrap();
        ContentStore::open(&dir.path().join("blobs"), SecretKey::from_bytes([byte; 32]))
            .unwrap()
            .backup_key()
    }

    pub fn world() -> World {
        World {
            dir: tempfile::tempdir().unwrap(),
            key: key(7),
            ids: FixtureIds::sequential(T0),
        }
    }

    pub fn never_fails() -> io::Result<()> {
        Ok(())
    }

    impl World {
        pub fn folder(&self) -> BackupFolder<'_> {
            BackupFolder::new(self.dir.path(), &self.key, &never_fails)
        }
        pub fn forgotten(&self, n: usize) -> Forgotten {
            let unit = || DeletionUnitId::generate(&self.ids).unwrap();
            Forgotten {
                as_of: T0_TIME,
                units: std::iter::repeat_with(unit).take(n).collect(),
                folder: BackupFolderId::generate(&self.ids).unwrap(),
                gap: None,
                unheard: BTreeSet::from([(Timestamp(1), T0_TIME)]),
                others: vec![OtherFolder {
                    id: BackupFolderId::generate(&self.ids).unwrap(),
                    path: "/other".into(),
                    told: 3,
                }],
            }
        }
        pub fn save_in(
            &self,
            folder: &BackupFolder<'_>,
            database: &[u8],
            content: &BTreeMap<ContentId, Vec<u8>>,
        ) -> Result<PathBuf, BackupError> {
            let ids: Vec<ContentId> = content.keys().copied().collect();
            folder.save(&mut NewBackup {
                id: BackupId::generate(&self.ids).unwrap(),
                at: T0_TIME,
                day: "2026-09-21",
                schema: BTreeMap::from([("content".to_owned(), 2)]),
                database,
                content: &ids,
                part_bytes: PART,
                read: &mut |id| Ok(content[&id].clone()),
            })
        }
        pub fn content(&self, sizes: &[usize]) -> BTreeMap<ContentId, Vec<u8>> {
            let item = |(n, size): (usize, &usize)| {
                (
                    ContentId::generate(&self.ids).unwrap(),
                    vec![n as u8; *size],
                )
            };
            sizes.iter().enumerate().map(item).collect()
        }
        pub fn open(&self, dir: &Path) -> Result<Backup<'_>, BackupError> {
            Backup::open(dir, &self.key)
        }
        /// `value` as a sealed file of this world.
        pub fn sealed(&self, what: &str, value: &impl serde::Serialize) -> Vec<u8> {
            let mut bytes = format!("rikuri-backup-1 {}\n", self.key.id()).into_bytes();
            let json = serde_json::to_vec(value).unwrap();
            bytes.extend(self.key.seal(what, &json).unwrap());
            bytes
        }
    }

    pub fn read_all(backup: &Backup<'_>) -> (Vec<u8>, BTreeMap<ContentId, Vec<u8>>) {
        let mut content = BTreeMap::new();
        backup
            .content(&mut |id, sealed| {
                content.insert(id, sealed.to_vec());
                Ok(())
            })
            .unwrap();
        (backup.database().unwrap().to_vec(), content)
    }

    pub fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}
use support::*;

#[test]
fn a_backup_gives_back_what_went_in() {
    let w = world();
    let folder = w.folder();
    assert!(folder.begin_record(&w.forgotten(0)).unwrap().is_none());
    folder.write_record(&w.forgotten(2)).unwrap();
    let database: Vec<u8> = (0..PART + 5).map(|n| (n % 251) as u8).collect();
    // the second passes the size of a part, so the third starts another
    let content = w.content(&[3, PART, 0, 4]);
    let dir = w.save_in(&folder, &database, &content).unwrap();
    let parts = [
        "content-0001",
        "content-0002",
        "database-0001",
        "database-0002",
    ];
    assert_eq!(names(&dir), [&parts[..], &[MANIFEST]].concat());
    assert_eq!(names(w.dir.path()).len(), 2);
    let name = dir.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("rikuri-2026-09-21-"), "{name}");
    let backup = w.open(&dir).unwrap();
    assert!(read_all(&backup) == (database, content));
    let m = backup.manifest();
    assert_eq!((m.format, m.made_at), (1, T0_TIME));
    assert_eq!(m.forgotten, folder.record().unwrap().units);
    assert_eq!(m.schema["content"], 2);
    assert_eq!(folder.backups().unwrap(), std::slice::from_ref(&dir));

    // authentic parts in each other's place are refused
    let [one, two] = ["database-0001", "database-0002"].map(|n| dir.join(n));
    let keep = [&one, &two].map(|p| fs::read(p).unwrap());
    fs::write(&two, &keep[0]).unwrap();
    assert!(matches!(backup.check(), Err(BackupError::Damaged { .. })));
    fs::write(&two, &keep[1]).unwrap();
    backup.check().unwrap();
    // longer than it was made: refused before it is read into memory
    let mut long = keep[0].clone();
    long.extend([0; 4096]);
    fs::write(&one, long).unwrap();
    let e = backup.check().unwrap_err().to_string();
    assert!(e.contains("longer"), "{e}");
}

#[test]
fn parts_of_two_backups_do_not_mix() {
    let w = world();
    let folder = w.folder();
    folder.begin_record(&w.forgotten(0)).unwrap();
    let content = w.content(&[]);
    let a = w.save_in(&folder, b"one", &content).unwrap();
    let b = w.save_in(&folder, b"two", &content).unwrap();
    assert_eq!(names(&a), ["database-0001", MANIFEST]);
    fs::copy(a.join("database-0001"), b.join("database-0001")).unwrap();
    let e = w.open(&b).unwrap().check().unwrap_err();
    assert!(e.to_string().contains("not what was written"), "{e}");
    // nor does one kind of file stand in for another
    fs::copy(a.join("database-0001"), a.join(MANIFEST)).unwrap();
    assert!(matches!(w.open(&a), Err(BackupError::Damaged { .. })));
}

#[test]
fn a_newer_format_and_another_key_are_named_as_that() {
    let w = world();
    let folder = w.folder();
    folder.begin_record(&w.forgotten(0)).unwrap();
    let dir = w.save_in(&folder, b"db", &w.content(&[1])).unwrap();
    let e = Backup::open(&dir, &key(8)).unwrap_err();
    assert!(matches!(e, BackupError::OtherKey { .. }), "{e}");
    let other = key(8);
    let e = BackupFolder::new(w.dir.path(), &other, &never_fails)
        .begin_record(&w.forgotten(0))
        .unwrap_err();
    assert!(matches!(e, BackupError::OtherKey { .. }), "{e}");
    // whatever else a newer one says
    let newer = serde_json::json!({"format": 2, "new": true});
    fs::write(dir.join(MANIFEST), w.sealed("manifest", &newer)).unwrap();
    let e = w.open(&dir).unwrap_err();
    assert!(matches!(e, BackupError::TooNew { found: 2, .. }), "{e}");
    let nonsense = serde_json::json!({"format": 1});
    fs::write(dir.join(MANIFEST), w.sealed("manifest", &nonsense)).unwrap();
    assert!(matches!(w.open(&dir), Err(BackupError::Damaged { .. })));
}

#[test]
fn a_record_is_trusted_only_if_no_backup_knows_more() {
    let w = world();
    let folder = w.folder();
    let trusted = |dir: &Path| folder.trusted_record(w.open(dir).unwrap().manifest());
    folder.begin_record(&w.forgotten(0)).unwrap();
    let old = fs::read(w.dir.path().join(RECORD)).unwrap();
    let before = w.save_in(&folder, b"1", &w.content(&[])).unwrap();
    let record = w.forgotten(1);
    folder.write_record(&record).unwrap();
    let after = w.save_in(&folder, b"2", &w.content(&[])).unwrap();
    for dir in [&before, &after] {
        let t = trusted(dir).unwrap();
        assert_eq!((t.record, t.unread), (record.clone(), vec![]));
    }
    let heard = folder.heard().unwrap();
    assert_eq!(heard.units, record.units.clone());

    let refused = |dir: &Path| {
        let e = trusted(dir).unwrap_err();
        assert!(matches!(e, BackupError::RecordTooOld { .. }), "{e}");
    };
    // as many, or more, but not the same
    folder.write_record(&w.forgotten(3)).unwrap();
    refused(&before);
    fs::write(w.dir.path().join(RECORD), &old).unwrap();
    refused(&before);
    // also if the owner gave it another name
    let named = w.dir.path().join("before moving.house");
    fs::rename(&after, &named).unwrap();
    refused(&before);
    // or moved it out: it still knows what it knows
    let out = tempfile::tempdir().unwrap();
    let gone = out.path().join("b");
    fs::rename(&named, &gone).unwrap();
    refused(&gone);
    trusted(&before).unwrap();
    fs::rename(&gone, &after).unwrap();
    // a backup that cannot be read vouches for nothing, and is named
    fs::write(after.join(MANIFEST), "x").unwrap();
    assert_eq!(
        trusted(&before).unwrap().unread,
        std::slice::from_ref(&after)
    );
    fs::remove_file(after.join(MANIFEST)).unwrap();
    assert_eq!(trusted(&before).unwrap().unread, [after]);
    // what is not a backup at all is not, nor is an unfinished one
    for other in ["photos", "rikuri-x.unfinished"] {
        fs::create_dir(w.dir.path().join(other)).unwrap();
    }
    fs::write(w.dir.path().join("rikuri-x.unfinished").join(MANIFEST), "x").unwrap();
    assert_eq!(trusted(&before).unwrap().unread.len(), 1);
}

/// A home with a gap in what it knows vouches only for its own backups.
#[test]
fn a_record_with_a_gap_vouches_only_for_backups_with_the_same() {
    let w = world();
    let folder = w.folder();
    let mut record = w.forgotten(1);
    let mut made = vec![];
    for gap in [None, Some(0), Some(1)] {
        record.gap = gap.map(|_| BackupId::generate(&w.ids).unwrap());
        folder.write_record(&record).unwrap();
        made.push(w.save_in(&folder, b"db", &w.content(&[])).unwrap());
        for (n, dir) in made.iter().enumerate() {
            let backup = w.open(dir).unwrap();
            let trusted = folder.trusted_record(backup.manifest());
            if n + 1 == made.len() {
                trusted.unwrap();
            } else {
                let e = trusted.unwrap_err();
                assert!(matches!(e, BackupError::RecordBegunAgain { .. }), "{e}");
            }
        }
    }
}

#[test]
fn a_damaged_record_is_kept_aside() {
    let w = world();
    let folder = w.folder();
    let path = w.dir.path().join(RECORD);
    for n in 1..=2 {
        fs::write(&path, format!("junk {n}")).unwrap();
        let aside = folder.begin_record(&w.forgotten(0)).unwrap().unwrap();
        assert!(aside.ends_with(format!("{RECORD}.damaged-{n}")));
        assert_eq!(fs::read_to_string(aside).unwrap(), format!("junk {n}"));
        assert!(folder.record().unwrap().units.is_empty());
    }
}

/// Only a folder that says there is no record has none: another problem must
/// not lead to a new, empty one.
#[test]
fn a_record_that_cannot_be_looked_for_is_not_missing() {
    let w = world();
    let file = w.dir.path().join("a file");
    fs::write(&file, "x").unwrap();
    let folder = BackupFolder::new(&file, &w.key, &never_fails);
    for e in [
        folder.record().unwrap_err(),
        folder.begin_record(&w.forgotten(0)).unwrap_err(),
    ] {
        assert!(matches!(e, BackupError::Io { .. }), "{e}");
    }
    // in the way of the next write, and not a leftover of the last
    let folder = w.folder();
    folder.begin_record(&w.forgotten(0)).unwrap();
    fs::create_dir(w.dir.path().join("forgotten.tmp")).unwrap();
    assert!(folder.write_record(&w.forgotten(1)).is_err());
    assert!(folder.record().unwrap().units.is_empty());
}

/// What is wrong with the home's own content counts against its health, and
/// what is wrong with a folder does not.
#[test]
fn errors_say_whose_they_are() {
    let content = ContentError::Corrupt {
        what: "x".into(),
        reason: "r",
    };
    assert!(BackupError::from(content).store_failure().is_some());
    let id = "content_01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let e = BackupError::Unreadable {
        id,
        unit: "dunit_01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        why: "w".into(),
    };
    assert!(e.store_failure().is_some());
    let missing = BackupError::Missing { path: "x".into() };
    assert_eq!(missing.store_failure(), None);
}

/// Large enough for few files, small enough to hold in memory.
#[test]
fn a_part_is_sixteen_mebibytes() {
    assert_eq!(rikuri_backup::PART_BYTES, 16_777_216);
}

#[test]
fn only_finished_backups_count_and_only_unfinished_ones_are_cleared() {
    let w = world();
    let folder = w.folder();
    folder.begin_record(&w.forgotten(0)).unwrap();
    let at = |name: &str| w.dir.path().join(name);
    for dir in [
        "rikuri-x.unfinished",
        "rikuri-y",
        "photos",
        "photos.unfinished",
    ] {
        fs::create_dir(at(dir)).unwrap();
        fs::write(at(dir).join("f"), "f").unwrap();
    }
    fs::write(at("rikuri-z.unfinished"), "a file").unwrap();
    assert!(folder.backups().unwrap().is_empty());
    let dir = w.save_in(&folder, b"db", &w.content(&[])).unwrap();
    assert_eq!(folder.backups().unwrap(), [dir]);
    assert!(!at("rikuri-x.unfinished").exists());
    for kept in [
        "rikuri-y/f",
        "photos/f",
        "photos.unfinished/f",
        "rikuri-z.unfinished",
    ] {
        assert!(at(kept).exists(), "{kept} was removed");
    }
}

/// T01.14: a disk that is full, or gone, at any step.
#[test]
fn a_write_that_fails_at_any_step_harms_nothing() {
    let w = world();
    w.folder().begin_record(&w.forgotten(0)).unwrap();
    let old = w.forgotten(1);
    w.folder().write_record(&old).unwrap();
    let good = w.save_in(&w.folder(), b"good", &w.content(&[1])).unwrap();
    let new = Forgotten {
        units: old.units.union(&w.forgotten(1).units).copied().collect(),
        ..old.clone()
    };
    let mut steps = 0;
    loop {
        let left = Cell::new(steps);
        let step = || match left.get() {
            0 => Err(io::ErrorKind::StorageFull.into()),
            n => {
                left.set(n - 1);
                Ok(())
            }
        };
        let folder = BackupFolder::new(w.dir.path(), &w.key, &step);
        let wrote = folder.write_record(&new);
        let saved = w.save_in(&folder, b"new", &w.content(&[1, 2]));
        // the record is the old one or the new one, whole
        let now = w.folder().record().unwrap();
        assert!(now == old || now == new);
        assert_eq!(wrote.is_ok(), now == new);
        w.open(&good).unwrap().check().unwrap();
        let backups = w.folder().backups().unwrap();
        assert_eq!(backups.len(), if saved.is_ok() { 2 } else { 1 });
        if let Err(e) = &saved {
            assert!(matches!(e, BackupError::Io { .. }), "{e}");
            assert_eq!(e.store_failure(), None, "not the home's own failure");
        }
        if saved.is_ok() {
            break;
        }
        w.folder().write_record(&old).unwrap();
        steps += 1;
        assert!(steps < 100, "it never finishes");
    }
    assert!(steps > 8, "only {steps} steps");
}

#[test]
fn a_source_that_cannot_be_read_ends_the_backup() {
    let w = world();
    let folder = w.folder();
    folder.begin_record(&w.forgotten(0)).unwrap();
    let id = ContentId::generate(&w.ids).unwrap();
    let e = folder
        .save(&mut NewBackup {
            id: BackupId::generate(&w.ids).unwrap(),
            at: T0_TIME,
            day: "d",
            schema: BTreeMap::new(),
            database: b"db",
            content: &[id],
            part_bytes: PART,
            read: &mut |id| Err(BackupError::NotInBackup { id }),
        })
        .unwrap_err();
    assert!(e.to_string().contains(&id.to_string()));
    assert!(e.store_failure().is_some());
    assert!(folder.backups().unwrap().is_empty());
}

#[test]
fn a_changed_manifest_entry_is_found() {
    let w = world();
    let folder = w.folder();
    folder.begin_record(&w.forgotten(0)).unwrap();
    let dir = w.save_in(&folder, b"db", &w.content(&[4, 4])).unwrap();
    let good: Manifest = w.open(&dir).unwrap().manifest().clone();
    let check = |m: &Manifest| {
        fs::write(dir.join(MANIFEST), w.sealed("manifest", m)).unwrap();
        w.open(&dir).unwrap().check()
    };
    check(&good).unwrap();
    let mut m = good.clone();
    m.content[1].bytes = 5;
    assert!(check(&m).unwrap_err().to_string().contains("shorter"));
    m = good.clone();
    m.content.swap(0, 1);
    assert!(check(&m).is_err());
    m = good;
    m.content[1].part = 2;
    assert!(check(&m).is_err());
}

#[test]
fn a_home_remembers_its_folders_and_what_was_forgotten() {
    let w = world();
    let store = Store::open(
        &w.dir.path().join("state/rikuri.db"),
        Box::new(FixtureClock::fixed(T0_TIME)),
        &[&rikuri_backup::MIGRATIONS],
    )
    .unwrap();
    let ids = [0, 1].map(|_| BackupFolderId::generate(&w.ids).unwrap());
    let folder = |n: usize, path: &str, told, at: Option<i64>| KnownFolder {
        id: ids[n],
        path: path.into(),
        told,
        saved_at: at.map(Timestamp),
        mark: None,
    };
    let units = w.forgotten(2).units;
    let id = BackupId::generate(&w.ids).unwrap();
    let origin = |as_of: Option<i64>| Origin {
        gap: as_of.is_none().then_some(id),
        backup_id: id,
        restored_at: T0_TIME,
        forgotten_as_of: as_of.map(Timestamp),
    };
    store
        .write(|tx| {
            use rikuri_backup as b;
            b::know_folder(tx, &folder(0, "/a", 1, None))?;
            b::know_folder(tx, &folder(1, "/a", 2, Some(9)))?;
            b::set_told(tx, ids[0], 5, 77)?;
            b::set_saved(tx, ids[0], Timestamp(6))?;
            let (mut first, second) = (folder(0, "/a", 5, Some(6)), folder(1, "/a", 2, Some(9)));
            first.mark = Some(77);
            assert_eq!(b::folders(tx)?, [first.clone(), second.clone()]);
            b::found_at(tx, ids[0], "/Z", 4, 78)?;
            (first.path, first.told, first.mark) = ("/Z".into(), 4, Some(78));
            assert_eq!(b::folders(tx)?, [first, second.clone()]);
            b::drop_folder(tx, ids[0])?;
            assert_eq!(b::folders(tx)?, [second]);

            assert_eq!(b::forgotten_elsewhere(tx)?, BTreeSet::new());
            b::remember_forgotten(tx, &units)?;
            b::remember_forgotten(tx, &units)?;
            assert_eq!(b::forgotten_elsewhere(tx)?, units);

            assert_eq!(b::unheard(tx)?, BTreeSet::new());
            let times =
                BTreeSet::from([(Timestamp(1), Timestamp(5)), (Timestamp(1), Timestamp(7))]);
            b::remember_unheard(tx, &times)?;
            b::remember_unheard(tx, &times)?;
            assert_eq!(b::unheard(tx)?, times);

            assert_eq!(b::origin(tx)?, None);
            for as_of in [Some(3), None] {
                b::set_origin(tx, &origin(as_of))?;
                assert_eq!(b::origin(tx)?, Some(origin(as_of)));
            }
            Ok::<_, BackupError>(())
        })
        .unwrap();
    for sql in [
        "DELETE FROM backup_forgotten",
        "UPDATE backup_forgotten SET deletion_unit_id = 'x'",
    ] {
        let e = store
            .write(|tx| Ok::<_, BackupError>(tx.execute_batch(sql)?))
            .unwrap_err();
        assert!(e.to_string().contains("stays forgotten"), "{e}");
    }
    let bad = "INSERT INTO backup_forgotten VALUES ('x')";
    let e = store
        .write(|tx| {
            tx.execute_batch(bad)?;
            rikuri_backup::forgotten_elsewhere(tx)
        })
        .unwrap_err();
    assert!(e.store_failure().is_some(), "{e}");
}
