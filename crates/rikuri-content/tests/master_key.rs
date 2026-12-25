//! The master key's file (ADR 0020 §7) and the reads the daemon checks
//! itself with.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use rikuri_content::{
    AuditRow, BackupKey, ContentError, ContentStore, ItemRow, NewContent, SecretKey, UnitRow,
    audit, items, master_key, place_spare, spare_was_saved, unit,
};
use rikuri_domain::{ActorId, ContentRef, DeletionUnitId, PrivacyClass, SpaceId};
use rikuri_storage::{Store, StoreFailure};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

#[cfg(test)]
mod support {
    use super::*;

    pub struct Home {
        pub dir: tempfile::TempDir,
        pub store: Store,
        pub ids: FixtureIds,
    }

    pub fn home() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&rikuri_content::MIGRATIONS],
        )
        .unwrap();
        Home {
            dir,
            store,
            ids: FixtureIds::sequential(T0),
        }
    }

    impl Home {
        pub fn path(&self) -> PathBuf {
            self.dir.path().join("keys/master.key")
        }
        pub fn key(&self) -> Result<SecretKey, ContentError> {
            master_key(&self.path(), &self.store)
        }
        pub fn content(&self) -> ContentStore {
            let dir = self.dir.path().join("content/encrypted-blobs");
            ContentStore::open(&dir, self.key().unwrap()).unwrap()
        }
        pub fn put(&self, new: &NewContent) -> ContentRef {
            let content = self.content();
            self.store
                .write(|tx| content.put(tx, &self.ids, T0_TIME, new, b"text"))
                .unwrap()
        }
        pub fn new_content(&self) -> NewContent {
            NewContent {
                space_id: SpaceId::generate(&self.ids).unwrap(),
                deletion_unit_id: DeletionUnitId::generate(&self.ids).unwrap(),
                created_by: ActorId::generate(&self.ids).unwrap(),
                privacy_class: PrivacyClass::Private,
            }
        }
        pub fn check(&self, content: &ContentStore) -> Result<(), ContentError> {
            self.store.read(|tx| content.check_keys(tx))
        }
        /// Everything in the keys directory.
        pub fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.dir.path().join("keys"))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    pub fn failure<T>(r: Result<T, ContentError>) -> ContentError {
        let Err(e) = r else { panic!("accepted") };
        assert!(e.store_failure().is_some(), "counts against health: {e}");
        e
    }
}
use support::*;

#[test]
fn the_key_is_made_once_owner_only_and_read_back_after() {
    let h = home();
    let first = h.key().unwrap();
    assert_ne!(first.as_bytes(), &[0; 32]);
    assert_eq!(h.names(), ["master.key"]);
    let mode = |p: PathBuf| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(h.path()), 0o600);
    assert_eq!(mode(h.dir.path().join("keys")), 0o700);
    assert_eq!(h.key().unwrap().as_bytes(), first.as_bytes());
    // written out here rather than taken from the code: the owner's copy
    // must keep working in later versions
    let hex: String = first
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let text = fs::read_to_string(h.path()).unwrap();
    assert_eq!(text, format!("rikuri-master-key-1 {hex}\n"));
    // and as someone may type it back
    fs::write(
        h.path(),
        format!("rikuri-master-key-1 {}  \n\n", hex.to_uppercase()),
    )
    .unwrap();
    assert_eq!(h.key().unwrap().as_bytes(), first.as_bytes());

    assert_ne!(home().key().unwrap().as_bytes(), first.as_bytes());
}

#[test]
fn a_missing_key_is_remade_only_while_nothing_is_protected() {
    let h = home();
    let unused = h.key().unwrap();
    fs::remove_file(h.path()).unwrap();
    assert_ne!(h.key().unwrap().as_bytes(), unused.as_bytes());

    h.put(&h.new_content());
    let copy = fs::read(h.path()).unwrap();
    fs::remove_file(h.path()).unwrap();
    let e = failure(h.key());
    assert!(matches!(e, ContentError::MasterKeyMissing { .. }), "{e}");
    assert!(h.names().is_empty(), "a new key was made: {:?}", h.names());

    fs::write(h.path(), copy).unwrap();
    fs::set_permissions(h.path(), fs::Permissions::from_mode(0o600)).unwrap();
    h.check(&h.content()).unwrap();
}

/// Not being able to look is not the same as there being nothing.
#[test]
fn a_path_that_cannot_be_looked_at_is_not_called_missing() {
    let h = home();
    h.put(&h.new_content());
    let unreadable = h.path().with_file_name("k".repeat(300));
    let e = failure(master_key(&unreadable, &h.store));
    assert!(matches!(e, ContentError::Io { .. }), "{e}");
}

#[test]
fn a_leftover_of_an_interrupted_start_is_replaced() {
    let h = home();
    fs::create_dir(h.dir.path().join("keys")).unwrap();
    fs::set_permissions(h.dir.path().join("keys"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(h.dir.path().join("keys/master.tmp"), "rikuri-mas").unwrap();
    h.key().unwrap();
    assert_eq!(h.names(), ["master.key"]);
}

#[test]
fn a_file_that_is_not_exactly_a_private_key_file_is_refused_and_kept() {
    let good = format!("rikuri-master-key-1 {}\n", "ab".repeat(32));
    for bad in [
        String::new(),
        "ab".repeat(32),
        good.replace("key-1", "key-2"),
        good.replace("abab\n", "ab\n"),
        good.replace("abab\n", "ababab\n"),
        good.replace("abab\n", "abag\n"),
        good.replace("abab\n", "gbab\n"),
        good.replace("abab\n", "ab+b\n"),
        format!("{good}{good}"),
        format!("{good}{}", " ".repeat(300)),
    ] {
        let h = home();
        h.key().unwrap();
        fs::write(h.path(), &bad).unwrap();
        let e = failure(h.key());
        assert!(e.to_string().contains("does not hold"), "{bad:?}: {e}");
        assert!(bad.len() < 40 || !e.to_string().contains(&bad[..40]));
        assert_eq!(fs::read_to_string(h.path()).unwrap(), bad);
    }
    // the unchanged neighbour is accepted
    let h = home();
    h.key().unwrap();
    fs::write(h.path(), &good).unwrap();
    assert_eq!(h.key().unwrap().as_bytes(), &[0xab; 32]);
    // as is one with white space after it, up to the size limit
    fs::write(h.path(), format!("{good:<256}")).unwrap();
    assert_eq!(h.key().unwrap().as_bytes(), &[0xab; 32]);
    fs::write(h.path(), format!("{good:<257}")).unwrap();
    assert!(failure(h.key()).to_string().contains("does not hold"));
    fs::write(h.path(), &good).unwrap();

    for mode in [0o640, 0o620, 0o604, 0o602, 0o610, 0o601] {
        fs::set_permissions(h.path(), fs::Permissions::from_mode(mode)).unwrap();
        assert!(
            failure(h.key()).to_string().contains("chmod 600"),
            "{mode:o}"
        );
    }
    let elsewhere = h.dir.path().join("elsewhere");
    fs::rename(h.path(), &elsewhere).unwrap();
    fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&elsewhere, h.path()).unwrap();
    assert!(failure(h.key()).to_string().contains("regular file"));
    fs::remove_file(&elsewhere).unwrap(); // now a dangling link
    assert!(failure(h.key()).to_string().contains("regular file"));
    fs::remove_file(h.path()).unwrap();
    fs::set_permissions(h.dir.path().join("keys"), fs::Permissions::from_mode(0o750)).unwrap();
    assert!(failure(h.key()).to_string().contains("chmod 700"));
}

#[test]
fn the_wrong_master_key_and_a_damaged_space_key_are_found_without_reading_content() {
    let h = home();
    let content = h.content();
    h.check(&content).unwrap();
    h.put(&h.new_content());
    h.put(&h.new_content());
    h.check(&content).unwrap();
    let dir = h.dir.path().join("content/encrypted-blobs");
    let wrong = ContentStore::open(&dir, SecretKey::from_bytes([1; 32])).unwrap();
    assert!(matches!(
        failure(h.check(&wrong)),
        ContentError::WrongMasterKey
    ));
    h.store
        .write(|tx| -> Result<(), ContentError> {
            Ok(tx.execute_batch(
                "DROP TRIGGER content_space_key_no_update;
                 UPDATE content_space_key SET wrapped_key = zeroblob(48)
                  WHERE space_id = (SELECT max(space_id) FROM content_space_key)",
            )?)
        })
        .unwrap();
    assert!(matches!(
        failure(h.check(&content)),
        ContentError::Corrupt { .. }
    ));
}

#[test]
fn rows_say_what_is_stored_and_what_was_erased() {
    let h = home();
    let content = h.content();
    let (a, b) = (h.new_content(), h.new_content());
    let first = h.put(&a);
    let second = h.put(&a);
    h.put(&b);
    let read = |id| {
        h.store
            .read(|tx| -> Result<_, ContentError> { Ok((unit(tx, id)?, items(tx, id)?)) })
            .unwrap()
    };
    let mut row = UnitRow {
        id: a.deletion_unit_id,
        space_id: a.space_id,
        created_at: T0_TIME,
        has_key: true,
        forgotten_at: None,
        purged_at: None,
    };
    let item = |id, erased| ItemRow {
        id,
        deletion_unit_id: a.deletion_unit_id,
        space_id: a.space_id,
        created_by: a.created_by,
        privacy_class: a.privacy_class,
        created_at: T0_TIME,
        erased,
    };
    let both = |erased| {
        vec![
            item(first.content_id, erased),
            item(second.content_id, erased),
        ]
    };
    assert_eq!(read(a.deletion_unit_id), (Some(row.clone()), both(false)));
    let unknown = DeletionUnitId::generate(&h.ids).unwrap();
    assert_eq!(read(unknown), (None, vec![]));

    h.store
        .write(|tx| content.forget(tx, T0_TIME, a.space_id, a.deletion_unit_id))
        .unwrap();
    row.has_key = false;
    row.forgotten_at = Some(T0_TIME);
    assert_eq!(read(a.deletion_unit_id), (Some(row.clone()), both(true)));
    content.purge(&h.store).unwrap();
    row.purged_at = Some(T0_TIME);
    assert_eq!(read(a.deletion_unit_id), (Some(row.clone()), both(true)));

    let (mut units, mut all) = (vec![], vec![]);
    h.store
        .read(|tx| {
            audit(tx, |r| match r {
                AuditRow::Unit(u) => units.push(u),
                AuditRow::Item(i) => all.push(i),
            })
        })
        .unwrap();
    assert_eq!((units.len(), all.len()), (2, 3));
    assert!(units.contains(&row) && all.contains(&both(true)[1]));
}

#[test]
fn a_live_item_without_its_file_is_missing_and_a_forgotten_one_is_not() {
    let h = home();
    let content = h.content();
    let (a, b) = (h.new_content(), h.new_content());
    let (gone, lost) = (h.put(&a), h.put(&b));
    h.put(&b);
    let missing = || h.store.read(|tx| content.missing(tx)).unwrap();
    h.store
        .write(|tx| content.forget(tx, T0_TIME, a.space_id, a.deletion_unit_id))
        .unwrap();
    content.purge(&h.store).unwrap();
    assert_eq!(missing(), (2, vec![]));
    let blobs = h.dir.path().join("content/encrypted-blobs");
    assert!(!blobs.join(format!("{}.blob", gone.content_id)).exists());
    fs::remove_file(blobs.join(format!("{}.blob", lost.content_id))).unwrap();
    assert_eq!(missing(), (2, vec![lost.content_id]));
}

/// S01.10: a restored home gets its key from the spare, if it is the key of
/// what the database holds, and never over a key that is there.
#[test]
fn a_spare_is_placed_only_where_it_opens_and_no_key_is() {
    let h = home();
    h.put(&h.new_content());
    let spare = h.dir.path().join("spare");
    rikuri_content::save_spare(&h.path(), &spare, &h.store).unwrap();
    let id = h.content().backup_key().id().to_owned();
    assert_eq!(BackupKey::from_spare(&spare).unwrap().id(), id);
    let first = fs::read(h.path()).unwrap();

    let other = home();
    let other_spare = other.dir.path().join("spare");
    other.put(&other.new_content());
    rikuri_content::save_spare(&other.path(), &other_spare, &other.store).unwrap();
    fs::remove_dir_all(h.dir.path().join("keys")).unwrap();
    assert!(place_spare(&other_spare, &h.path(), &h.store).is_err());
    assert!(!h.path().exists());
    place_spare(&spare, &h.path(), &h.store).unwrap();
    assert_eq!(fs::read(h.path()).unwrap(), first);
    assert!(spare_was_saved(&h.path(), &h.content()));
    h.check(&h.content()).unwrap();
    // there is a key now
    assert!(place_spare(&spare, &h.path(), &h.store).is_err());
    assert_eq!(fs::read(h.path()).unwrap(), first);
}
