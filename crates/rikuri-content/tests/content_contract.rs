//! S01.01 (ADR 0020): content is encrypted at rest, bound to its labels, and
//! gone once its deletion unit is forgotten and purged.

use proptest::prelude::*;
use rikuri_content::{
    Cipher, ContentError, ContentStore, KEY_BYTES, MAX_CONTENT_BYTES, NONCE_BYTES, NewContent,
    SecretKey, TAG_BYTES, XChaCha,
};
use rikuri_domain::{ActorId, ContentId, ContentRef, DeletionUnitId, PrivacyClass, SpaceId};
use rikuri_storage::rusqlite::params;
use rikuri_storage::{Store, StoreFailure};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

/// Fixtures. A `cfg(test)` module, so clippy's allow-unwrap-in-tests applies.
#[cfg(test)]
mod support {
    use super::*;
    use std::path::PathBuf;

    pub const MASTER: [u8; KEY_BYTES] = [7; KEY_BYTES];
    pub const TEXT: &[u8] = b"the diary entry nobody else may read";

    pub struct World {
        pub dir: tempfile::TempDir,
        pub store: Store,
        pub content: ContentStore,
        pub ids: FixtureIds,
        pub space: SpaceId,
        pub actor: ActorId,
    }

    pub fn open_store(dir: &tempfile::TempDir) -> Store {
        Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&rikuri_content::MIGRATIONS],
        )
        .unwrap()
    }

    pub fn blobs(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("content/encrypted-blobs")
    }

    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let content = ContentStore::open(&blobs(&dir), SecretKey::from_bytes(MASTER)).unwrap();
        let ids = FixtureIds::sequential(T0);
        World {
            space: SpaceId::generate(&ids).unwrap(),
            actor: ActorId::generate(&ids).unwrap(),
            dir,
            store,
            content,
            ids,
        }
    }

    impl World {
        pub fn unit(&self) -> DeletionUnitId {
            DeletionUnitId::generate(&self.ids).unwrap()
        }

        pub fn new_in(&self, unit: DeletionUnitId) -> NewContent {
            NewContent {
                space_id: self.space,
                deletion_unit_id: unit,
                created_by: self.actor,
                privacy_class: PrivacyClass::LocalOnly,
            }
        }

        pub fn try_put(&self, new: &NewContent, text: &[u8]) -> Result<ContentRef, ContentError> {
            self.store
                .write(|tx| self.content.put(tx, &self.ids, T0_TIME, new, text))
        }

        pub fn put(&self, unit: DeletionUnitId, text: &[u8]) -> ContentId {
            self.try_put(&self.new_in(unit), text).unwrap().content_id
        }

        pub fn get(&self, id: ContentId) -> Result<Vec<u8>, ContentError> {
            self.store
                .read(|tx| self.content.materialize(tx, self.space, id))
                .map(|p| p.bytes().to_vec())
        }

        pub fn forget(&self, unit: DeletionUnitId) -> rikuri_content::Forgotten {
            self.store
                .write(|tx| self.content.forget(tx, T0_TIME, self.space, unit))
                .unwrap()
        }

        pub fn pending(&self) -> Vec<DeletionUnitId> {
            self.store
                .read(|tx| self.content.pending_purge(tx))
                .unwrap()
        }

        pub fn orphans(&self) -> Vec<String> {
            self.store.read(|tx| self.content.orphans(tx)).unwrap()
        }

        pub fn blob(&self, id: ContentId) -> PathBuf {
            blobs(&self.dir).join(format!("{id}.blob"))
        }

        pub fn sql(&self, sql: &str) -> Result<(), ContentError> {
            self.store.write(|tx| Ok(tx.execute_batch(sql)?))
        }

        /// Raw SQL past the schema's guards: someone editing the database.
        pub fn tamper(&self, sql: &str) {
            self.sql(&format!(
                "DROP TRIGGER content_item_erase_only; DROP TRIGGER content_unit_forward_only;
                 DROP TRIGGER content_space_key_no_update; DROP TRIGGER content_unit_key_erase_only;
                 {sql}"
            ))
            .unwrap();
        }

        pub fn wrapped_key(&self, unit: DeletionUnitId) -> Vec<u8> {
            self.store
                .read(|tx| -> Result<_, ContentError> {
                    Ok(tx.query_row(
                        "SELECT substr(sealed, 25) FROM content_unit_key JOIN content_unit ON slot = key_slot
                         WHERE deletion_unit_id = ?1",
                        params![unit.to_string()],
                        |r| r.get(0),
                    )?)
                })
                .unwrap()
        }

        /// The database file and its log, as bytes.
        pub fn database_bytes(&self) -> Vec<u8> {
            ["rikuri.db", "rikuri.db-wal"]
                .iter()
                .flat_map(|f| std::fs::read(self.dir.path().join("state").join(f)).unwrap())
                .collect()
        }

        /// Whether the database file or its log holds `needle`.
        pub fn database_holds(&self, needle: &[u8]) -> bool {
            self.database_bytes()
                .windows(needle.len())
                .any(|w| w == needle)
        }
    }

    pub fn is_corrupt<T: std::fmt::Debug>(r: Result<T, ContentError>, why: &str) {
        match r {
            Err(e @ ContentError::Corrupt { .. }) => {
                assert!(e.to_string().contains(why), "{e}");
                assert!(e.store_failure().is_some(), "damage counts against health");
            }
            other => panic!("expected damage ({why}), got {other:?}"),
        }
    }

    pub fn is_refusal<T: std::fmt::Debug>(r: &Result<T, ContentError>) {
        assert!(r.as_ref().unwrap_err().store_failure().is_none(), "{r:?}");
    }

    /// The real cipher, failing where told to.
    pub struct Failing {
        pub random: bool,
        pub seal: bool,
    }

    /// No encryption at all, only the size of it: for the size limit, which
    /// is this crate's rule and slow to reach with the real cipher.
    pub struct SizeOnly;

    impl Cipher for SizeOnly {
        fn seal(
            &self,
            _: &SecretKey,
            _: &[u8; NONCE_BYTES],
            _: &[u8],
            p: &[u8],
        ) -> Result<Vec<u8>, ContentError> {
            Ok([p, &[0; TAG_BYTES]].concat())
        }

        fn open(
            &self,
            _: &SecretKey,
            _: &[u8; NONCE_BYTES],
            _: &[u8],
            c: &[u8],
        ) -> Option<zeroize::Zeroizing<Vec<u8>>> {
            Some(c[..c.len() - TAG_BYTES].to_vec().into())
        }

        fn random(&self, buf: &mut [u8]) -> Result<(), ContentError> {
            XChaCha.random(buf)
        }
    }

    impl Cipher for Failing {
        fn seal(
            &self,
            k: &SecretKey,
            n: &[u8; NONCE_BYTES],
            b: &[u8],
            p: &[u8],
        ) -> Result<Vec<u8>, ContentError> {
            if self.seal {
                return Err(ContentError::Cipher("test"));
            }
            XChaCha.seal(k, n, b, p)
        }

        fn open(
            &self,
            k: &SecretKey,
            n: &[u8; NONCE_BYTES],
            b: &[u8],
            c: &[u8],
        ) -> Option<zeroize::Zeroizing<Vec<u8>>> {
            XChaCha.open(k, n, b, c)
        }

        fn random(&self, buf: &mut [u8]) -> Result<(), ContentError> {
            if self.random {
                return Err(ContentError::Cipher("test"));
            }
            XChaCha.random(buf)
        }
    }
}

use support::*;

// ---- the cipher ----

/// draft-irtf-cfrg-xchacha, appendix A.3.1.
#[test]
fn the_cipher_matches_the_published_vector_and_refuses_every_changed_byte() {
    let key = SecretKey::from_bytes(std::array::from_fn(|i| 0x80 + i as u8));
    let nonce: [u8; NONCE_BYTES] = std::array::from_fn(|i| 0x40 + i as u8);
    let bound = [
        0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7,
    ];
    let text = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    let sealed = XChaCha.seal(&key, &nonce, &bound, text).unwrap();
    let hex: String = sealed.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb\
         731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452\
         2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9\
         21f9664c97637da9768812f615c68b13b52e\
         c0875924c1c7987947deafd8780acf49"
    );
    assert_eq!(sealed.len(), text.len() + TAG_BYTES);
    assert_eq!(
        XChaCha
            .open(&key, &nonce, &bound, &sealed)
            .unwrap()
            .as_slice(),
        text
    );
    for i in 0..sealed.len() {
        let mut changed = sealed.clone();
        changed[i] ^= 1;
        assert!(XChaCha.open(&key, &nonce, &bound, &changed).is_none());
    }
    assert!(XChaCha.open(&key, &nonce, b"other", &sealed).is_none());
    let mut other = nonce;
    other[0] ^= 1;
    assert!(XChaCha.open(&key, &other, &bound, &sealed).is_none());
}

#[test]
fn keys_and_content_never_show_in_debug_output() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    let plain = w
        .store
        .read(|tx| w.content.materialize(tx, w.space, id))
        .unwrap();
    assert_eq!(plain.created_by, w.actor);
    assert_eq!(plain.privacy_class, PrivacyClass::LocalOnly);
    let shown = format!(
        "{plain:?} {:?} {:?}",
        w.content,
        SecretKey::from_bytes(MASTER)
    );
    assert!(shown.contains("len: 36") && shown.contains("ContentStore"));
    assert!(shown.contains("SecretKey(..)"));
    assert!(!shown.contains("diary") && !shown.contains("7, 7") && !shown.contains("100, 105"));
}

// ---- store and read ----

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    #[test]
    fn what_is_stored_reads_back(items in prop::collection::vec(
        (0usize..3, prop::collection::vec(any::<u8>(), 0..5000)), 1..8))
    {
        let w = world();
        let units = [w.unit(), w.unit(), w.unit()];
        let ids: Vec<_> = items.iter().map(|(u, bytes)| w.put(units[*u], bytes)).collect();
        for (id, (_, bytes)) in ids.iter().zip(&items) {
            prop_assert_eq!(&w.get(*id).unwrap(), bytes);
        }
        prop_assert!(w.orphans().is_empty());
    }
}

#[test]
fn nothing_on_disk_holds_the_text_or_a_hash_of_it() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    let file = std::fs::read(w.blob(id)).unwrap();
    assert!(!file.windows(9).any(|p| p == b"the diary"));
    assert!(!w.database_holds(b"the diary"));
    let hash = blake3::hash(TEXT);
    assert!(!w.database_holds(hash.as_bytes()));
    assert!(!w.database_holds(hash.to_hex().as_bytes()));
}

#[test]
fn equal_content_is_encrypted_differently_each_time() {
    let w = world();
    let unit = w.unit();
    let (a, b) = (w.put(unit, TEXT), w.put(unit, TEXT));
    // without the tag, which differs anyway because the IDs do: this is the
    // nonce at work
    let body = |id| std::fs::read(w.blob(id)).unwrap()[..TEXT.len()].to_vec();
    assert_ne!(body(a), body(b));
    // two units never share a key
    let (u, v) = (w.unit(), w.unit());
    w.put(u, TEXT);
    w.put(v, TEXT);
    assert_ne!(w.wrapped_key(u), w.wrapped_key(v));
}

#[test]
fn the_random_source_fills_the_whole_buffer_afresh() {
    let draw = || {
        let mut b = [0u8; 256];
        XChaCha.random(&mut b).unwrap();
        b
    };
    let (a, b) = (draw(), draw());
    assert_ne!(a, b);
    // 32 zero bytes in a row do not happen by chance
    assert!(a.chunks(32).all(|c| c != [0; 32]));
}

#[test]
fn content_survives_a_restart_and_needs_the_same_master_key() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    let World {
        dir, store, space, ..
    } = w;
    drop(store);
    let store = open_store(&dir);
    let same = ContentStore::open(&blobs(&dir), SecretKey::from_bytes(MASTER)).unwrap();
    let read = store.read(|tx| same.materialize(tx, space, id)).unwrap();
    assert_eq!(read.bytes(), TEXT);
    let wrong = ContentStore::open(&blobs(&dir), SecretKey::from_bytes([8; KEY_BYTES])).unwrap();
    let err = store
        .read(|tx| wrong.materialize(tx, space, id))
        .unwrap_err();
    assert!(matches!(err, ContentError::WrongMasterKey), "{err}");
    assert!(err.store_failure().is_some());
}

#[test]
fn content_over_the_limit_is_refused_before_anything_is_stored() {
    assert_eq!(MAX_CONTENT_BYTES, 67_108_864, "64 MiB, as ADR 0020 says");
    let mut w = world();
    let master = SecretKey::from_bytes(MASTER);
    w.content = ContentStore::open_with(&blobs(&w.dir), master, Box::new(SizeOnly)).unwrap();
    let big = vec![0u8; MAX_CONTENT_BYTES + 1];
    let r = w.try_put(&w.new_in(w.unit()), &big);
    assert!(matches!(r, Err(ContentError::TooLarge { size, max })
        if size == MAX_CONTENT_BYTES + 1 && max == MAX_CONTENT_BYTES));
    is_refusal(&r);
    assert!(w.orphans().is_empty());
    let id = w.put(w.unit(), &big[..MAX_CONTENT_BYTES]);
    assert_eq!(w.get(id).unwrap().len(), MAX_CONTENT_BYTES);
}

#[test]
fn another_space_cannot_read_add_to_or_forget_a_unit() {
    let w = world();
    let unit = w.unit();
    let id = w.put(unit, TEXT);
    let other = SpaceId::generate(&w.ids).unwrap();
    let missing = ContentId::generate(&w.ids).unwrap();
    let read = |s, i| w.store.read(|tx| w.content.materialize(tx, s, i));
    let theirs = read(other, id);
    is_refusal(&theirs);
    assert_eq!(
        theirs.unwrap_err().to_string(),
        read(w.space, missing).unwrap_err().to_string()
    );
    let add = w.try_put(
        &NewContent {
            space_id: other,
            ..w.new_in(unit)
        },
        TEXT,
    );
    assert!(matches!(add, Err(ContentError::NotFound { .. })));
    let forget = w
        .store
        .write(|tx| w.content.forget(tx, T0_TIME, other, unit));
    assert!(matches!(forget, Err(ContentError::NotFound { .. })));
    assert_eq!(w.get(id).unwrap(), TEXT);
}

// ---- damage ----

#[test]
fn a_damaged_swapped_or_missing_file_is_refused() {
    let w = world();
    let unit = w.unit();
    let (a, b) = (w.put(unit, TEXT), w.put(unit, TEXT));
    let good = std::fs::read(w.blob(a)).unwrap();
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 0x80;
        std::fs::write(w.blob(a), &bad).unwrap();
        is_corrupt(w.get(a), "recorded hash");
    }
    std::fs::write(w.blob(a), &good[..good.len() - 1]).unwrap();
    is_corrupt(w.get(a), "recorded hash");
    std::fs::copy(w.blob(b), w.blob(a)).unwrap();
    is_corrupt(w.get(a), "recorded hash");
    std::fs::File::create(w.blob(a))
        .unwrap()
        .set_len((MAX_CONTENT_BYTES + TAG_BYTES + 1) as u64)
        .unwrap();
    is_corrupt(w.get(a), "missing or too large");
    std::fs::remove_file(w.blob(a)).unwrap();
    is_corrupt(w.get(a), "missing or too large");
    std::fs::write(w.blob(a), &good).unwrap();
    assert_eq!(w.get(a).unwrap(), TEXT);
}

#[test]
fn a_swapped_file_is_refused_even_with_its_row_edited_to_match() {
    let w = world();
    let unit = w.unit();
    let (a, b) = (w.put(unit, TEXT), w.put(unit, b"something else"));
    std::fs::copy(w.blob(b), w.blob(a)).unwrap();
    w.tamper(&format!(
        "UPDATE content_item SET (nonce, ciphertext_hash) =
             (SELECT nonce, ciphertext_hash FROM content_item WHERE content_id = '{b}')
         WHERE content_id = '{a}'"
    ));
    is_corrupt(w.get(a), "does not decrypt");
}

#[test]
fn editing_any_label_makes_content_unreadable_not_relabelled() {
    let w = world();
    let (unit, sibling) = (w.unit(), w.unit());
    let id = w.put(unit, TEXT);
    w.put(sibling, TEXT);
    let author = ActorId::generate(&w.ids).unwrap();
    w.tamper("");
    let set = |column: &str, value: &str| {
        w.sql(&format!(
            "UPDATE content_item SET {column} = '{value}' WHERE content_id = '{id}'"
        ))
        .unwrap();
    };
    set("privacy_class", "normal");
    is_corrupt(w.get(id), "does not decrypt");
    set("privacy_class", "local_only");
    set("created_by", &author.to_string());
    is_corrupt(w.get(id), "does not decrypt");
    set("created_by", "someone");
    is_corrupt(w.get(id), "author ID");
    set("created_by", &w.actor.to_string());
    set("deletion_unit_id", &sibling.to_string());
    is_corrupt(w.get(id), "does not decrypt");
    set("deletion_unit_id", &unit.to_string());
    assert_eq!(w.get(id).unwrap(), TEXT);
}

/// Verifier round 1: an edited space read as "not found", with green health.
#[test]
fn an_edited_space_is_damage_whoever_asks() {
    let w = world();
    let (unit, other_unit) = (w.unit(), w.unit());
    let id = w.put(unit, TEXT);
    let other = SpaceId::generate(&w.ids).unwrap();
    let theirs = NewContent {
        space_id: other,
        ..w.new_in(other_unit)
    };
    w.try_put(&theirs, TEXT).unwrap();
    w.tamper("");
    let damaged = |space: SpaceId, what: &str| {
        let read = w.store.read(|tx| w.content.materialize(tx, space, id));
        assert!(
            matches!(read, Err(ContentError::Corrupt { .. })),
            "{what}: {read:?}"
        );
        assert!(read.unwrap_err().store_failure().is_some());
    };
    let set = |table: &str, space: SpaceId| {
        w.sql(&format!(
            "UPDATE {table} SET space_id = '{space}' WHERE deletion_unit_id = '{unit}'"
        ))
        .unwrap();
    };
    set("content_item", other);
    damaged(w.space, "item, owner");
    damaged(other, "item, other");
    set("content_unit", other);
    damaged(w.space, "both, owner");
    damaged(other, "both, other");
    for space in [w.space, other] {
        let add = w.try_put(
            &NewContent {
                space_id: space,
                ..w.new_in(unit)
            },
            TEXT,
        );
        assert!(matches!(add, Err(ContentError::Corrupt { .. })), "{add:?}");
    }
    let forget = w
        .store
        .write(|tx| w.content.forget(tx, T0_TIME, w.space, unit));
    assert!(
        matches!(forget, Err(ContentError::Corrupt { .. })),
        "{forget:?}"
    );
    set("content_item", w.space);
    damaged(w.space, "unit, owner");
    damaged(other, "unit, other");
    set("content_unit", w.space);
    assert_eq!(w.get(id).unwrap(), TEXT);
}

#[test]
fn a_unit_key_moved_to_another_unit_or_space_does_not_unwrap() {
    let w = world();
    let (a, b) = (w.unit(), w.unit());
    let id = w.put(a, TEXT);
    w.put(b, TEXT);
    w.tamper(&format!(
        "UPDATE content_unit_key SET sealed = (SELECT sealed FROM content_unit_key
             WHERE slot = (SELECT key_slot FROM content_unit WHERE deletion_unit_id = '{b}'))
         WHERE slot = (SELECT key_slot FROM content_unit WHERE deletion_unit_id = '{a}')"
    ));
    is_corrupt(w.get(id), "does not unwrap");
}

#[test]
fn a_space_key_moved_to_another_space_does_not_unwrap() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    let other = SpaceId::generate(&w.ids).unwrap();
    let theirs = NewContent {
        space_id: other,
        ..w.new_in(w.unit())
    };
    w.try_put(&theirs, TEXT).unwrap();
    w.tamper(&format!(
        "UPDATE content_space_key SET (nonce, wrapped_key) =
             (SELECT nonce, wrapped_key FROM content_space_key WHERE space_id = '{other}')
         WHERE space_id = '{}'",
        w.space
    ));
    match w.get(id) {
        Err(ContentError::Corrupt { what, .. }) => assert_eq!(what, w.space.to_string()),
        r => panic!("expected the space's key to be refused, got {r:?}"),
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_opened_is_a_disk_failure_not_a_missing_file() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    std::fs::remove_file(w.blob(id)).unwrap();
    // a link to itself cannot be opened, even by root
    std::os::unix::fs::symlink(w.blob(id), w.blob(id)).unwrap();
    let r = w.get(id);
    assert!(matches!(r, Err(ContentError::Io { .. })), "{r:?}");
}

#[test]
fn a_damaged_or_missing_space_key_is_damage() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    w.tamper("UPDATE content_space_key SET wrapped_key = zeroblob(48)");
    is_corrupt(w.get(id), "does not unwrap");
    w.sql("DROP TRIGGER content_space_key_no_delete; DELETE FROM content_space_key")
        .unwrap();
    is_corrupt(w.get(id), "space's key is missing");
}

#[test]
fn content_erased_under_an_active_unit_is_damage() {
    let w = world();
    let id = w.put(w.unit(), TEXT);
    w.tamper("UPDATE content_item SET format = NULL, nonce = NULL, ciphertext_hash = NULL");
    is_corrupt(w.get(id), "erased although");
}

// ---- failures while storing ----

#[test]
fn a_failed_cipher_or_random_source_stores_nothing() {
    for (random, seal) in [(true, false), (false, true)] {
        let w = world();
        let failing = ContentStore::open_with(
            &blobs(&w.dir),
            SecretKey::from_bytes(MASTER),
            Box::new(Failing { random, seal }),
        )
        .unwrap();
        // an existing unit, so only the item's own nonce or encryption fails
        let unit = w.unit();
        w.put(unit, TEXT);
        for u in [unit, w.unit()] {
            let r = w
                .store
                .write(|tx| failing.put(tx, &w.ids, T0_TIME, &w.new_in(u), TEXT));
            assert!(matches!(r, Err(ContentError::Cipher(_))), "{r:?}");
            assert!(r.unwrap_err().store_failure().is_some());
        }
        assert_eq!(std::fs::read_dir(blobs(&w.dir)).unwrap().count(), 1);
    }
}

#[test]
fn a_rolled_back_put_leaves_only_an_unreadable_orphan_that_is_listed_not_deleted() {
    let w = world();
    let unit = w.unit();
    let kept = w.put(unit, TEXT);
    let mut lost = None;
    let r: Result<(), ContentError> = w.store.write(|tx| {
        lost = Some(
            w.content
                .put(tx, &w.ids, T0_TIME, &w.new_in(unit), TEXT)?
                .content_id,
        );
        Err(ContentError::NotFound { kind: "test" })
    });
    assert!(r.is_err());
    let lost = lost.unwrap();
    assert!(matches!(w.get(lost), Err(ContentError::NotFound { .. })));
    std::fs::write(blobs(&w.dir).join("notes.txt"), "not ours").unwrap();
    assert_eq!(w.orphans(), [format!("{lost}.blob"), "notes.txt".into()]);
    w.content.purge(&w.store).unwrap();
    assert!(w.blob(lost).exists(), "orphans are never deleted");
    assert_eq!(w.get(kept).unwrap(), TEXT);
}

#[test]
fn an_existing_file_is_never_overwritten() {
    let w = world();
    let unit = w.unit();
    // the ID the fixture issues next: a space, an actor and a unit came first
    let again = FixtureIds::sequential(T0);
    let clash = (0..4)
        .map(|_| ContentId::generate(&again).unwrap())
        .last()
        .unwrap();
    std::fs::write(w.blob(clash), "already here").unwrap();
    let r = w.try_put(&w.new_in(unit), TEXT);
    assert!(matches!(r, Err(ContentError::Io { .. })), "{r:?}");
    assert!(r.unwrap_err().store_failure().is_some());
    assert_eq!(std::fs::read(w.blob(clash)).unwrap(), b"already here");
}

#[cfg(unix)]
#[test]
fn the_directory_and_files_are_owner_only_and_a_shared_directory_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let w = world();
    let id = w.put(w.unit(), TEXT);
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&blobs(&w.dir)), 0o700);
    assert_eq!(mode(&w.blob(id)), 0o600);
    for shared in [0o710, 0o701, 0o704] {
        std::fs::set_permissions(blobs(&w.dir), std::fs::Permissions::from_mode(shared)).unwrap();
        let r = ContentStore::open(&blobs(&w.dir), SecretKey::from_bytes(MASTER));
        assert!(matches!(r, Err(ContentError::Io { .. })), "{shared:o}");
    }
}

// ---- forgetting ----

#[test]
fn a_forgotten_unit_cannot_be_read_or_added_to_and_others_are_untouched() {
    let w = world();
    let (gone, kept) = (w.unit(), w.unit());
    let (a, b, c) = (w.put(gone, TEXT), w.put(gone, b"two"), w.put(kept, TEXT));
    let f = w.forget(gone);
    assert_eq!((f.at, f.items, f.newly), (T0_TIME, 2, true));
    for id in [a, b] {
        let r = w.get(id);
        assert!(matches!(r, Err(ContentError::Forgotten { unit }) if unit == gone));
        is_refusal(&r);
    }
    let r = w.try_put(&w.new_in(gone), TEXT);
    assert!(matches!(r, Err(ContentError::Forgotten { unit }) if unit == gone));
    assert_eq!(w.get(c).unwrap(), TEXT);
    let again = w.forget(gone);
    assert_eq!((again.at, again.items, again.newly), (T0_TIME, 2, false));
}

#[test]
fn a_unit_that_never_held_content_can_be_forgotten_for_good() {
    let w = world();
    let unit = w.unit();
    let f = w.forget(unit);
    assert_eq!((f.items, f.newly), (0, true));
    assert!(matches!(
        w.try_put(&w.new_in(unit), TEXT),
        Err(ContentError::Forgotten { .. })
    ));
    assert_eq!(w.content.purge(&w.store).unwrap().units, [unit]);
}

/// Such a unit was a row of the caller's, whose words were in the database
/// itself: the purge writes that anew, whatever SQLite left in unused space.
/// A second connection that does not zero what it deletes leaves some here.
#[test]
fn the_purge_of_a_unit_without_content_leaves_no_word_in_the_database() {
    let w = world();
    let words = b"THE-CALLERS-WORDS";
    w.store
        .write(|tx| -> Result<_, ContentError> {
            Ok(tx.execute_batch(
                "CREATE TABLE mine (k INTEGER PRIMARY KEY, v TEXT);
                 INSERT INTO mine VALUES (1, 'THE-CALLERS-WORDS')",
            )?)
        })
        .unwrap();
    let leave = || {
        let other =
            rikuri_storage::rusqlite::Connection::open(w.dir.path().join("state/rikuri.db"))
                .unwrap();
        other
            .execute_batch("PRAGMA secure_delete = OFF; DELETE FROM mine;")
            .unwrap();
    };
    leave();
    // one with content whose file cannot be deleted does not stop it
    let (bare, stuck, kept) = (w.unit(), w.unit(), w.unit());
    let (file, other) = (w.put(stuck, TEXT), w.put(kept, TEXT));
    std::fs::remove_file(w.blob(file)).unwrap();
    std::fs::create_dir(w.blob(file)).unwrap();
    w.forget(stuck);
    let done = w.content.purge(&w.store).unwrap();
    assert_eq!((done.units.len(), done.failed.len()), (0, 1));
    assert!(w.database_holds(words), "nothing was left to rewrite");
    w.forget(bare);
    let done = w.content.purge(&w.store).unwrap();
    assert_eq!((done.units, done.failed.len()), (vec![bare], 1));
    assert!(!w.database_holds(words));
    assert_eq!(w.pending(), [stuck]);
    assert_eq!(w.get(other).unwrap(), TEXT);
}

#[test]
fn a_rolled_back_forget_forgets_nothing() {
    let w = world();
    let unit = w.unit();
    let id = w.put(unit, TEXT);
    let r: Result<(), ContentError> = w.store.write(|tx| {
        w.content.forget(tx, T0_TIME, w.space, unit)?;
        Err(ContentError::NotFound { kind: "test" })
    });
    assert!(r.is_err());
    assert!(w.content.purge(&w.store).unwrap().units.is_empty());
    assert_eq!(w.get(id).unwrap(), TEXT);
}

/// The key must be gone from the bytes on disk, not only from the table:
/// SQLite keeps deleted data in free space and in its log unless told not to.
#[test]
fn after_a_purge_neither_the_database_nor_its_log_holds_the_key() {
    let w = world();
    // enough neighbours that rows share, fill and split pages
    let units: Vec<_> = (0..120).map(|_| w.unit()).collect();
    let ids: Vec<_> = units.iter().map(|u| w.put(*u, TEXT)).collect();
    let keys: Vec<_> = units.iter().map(|u| w.wrapped_key(*u)).collect();
    w.store.clear_log().unwrap();
    let gone: Vec<usize> = (0..120).step_by(3).collect();
    for &i in &gone {
        assert!(w.database_holds(&keys[i]), "the check can see a stored key");
        w.forget(units[i]);
    }
    let done = w.content.purge(&w.store).unwrap();
    assert_eq!((done.units.len(), done.failed.len()), (gone.len(), 0));
    for i in 0..120 {
        let forgotten = gone.contains(&i);
        assert_eq!(w.database_holds(&keys[i]), !forgotten, "unit {i}");
        assert_eq!(w.blob(ids[i]).exists(), !forgotten, "unit {i}");
        assert_eq!(w.get(ids[i]).is_ok(), !forgotten, "unit {i}");
    }
    assert!(w.pending().is_empty());
}

/// Verifier round 1: with puts and forgets mixed, SQLite's page balancing left
/// second copies of a key in unused page space, which no later erase reached.
/// So a key must never have a second copy, even while it is live. The first
/// two runs (seed, puts in six operations, operations per purge) are known to
/// have failed then; the row sizes, and so the page layout, repeat exactly.
#[test]
fn mixed_puts_and_forgets_never_leave_a_second_copy_of_a_key() {
    std::thread::scope(|threads| {
        for (seed, puts, batch) in [(9u64, 4, 100), (45, 3, 50), (1, 4, 50), (2, 5, 10)] {
            threads.spawn(move || {
                let w = world();
                let mut state = seed;
                let mut roll = |n: usize| {
                    state = state
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    usize::try_from(state >> 33).unwrap() % n
                };
                let mut live: Vec<(DeletionUnitId, Vec<u8>)> = Vec::new();
                let mut gone: Vec<Vec<u8>> = Vec::new();
                for round in 0..500 / batch {
                    for _ in 0..batch {
                        if live.is_empty() || roll(6) < puts {
                            let unit = w.unit();
                            w.put(unit, b"x");
                            live.push((unit, w.wrapped_key(unit)));
                        } else {
                            let (unit, key) = live.swap_remove(roll(live.len()));
                            w.forget(unit);
                            gone.push(key);
                        }
                    }
                    assert!(w.content.purge(&w.store).unwrap().failed.is_empty());
                    w.store.clear_log().unwrap();
                    let bytes = w.database_bytes();
                    let mut seen = std::collections::HashMap::new();
                    for at in bytes.windows(48) {
                        *seen.entry(at).or_insert(0) += 1;
                    }
                    let copies = |k: &Vec<u8>| seen.get(k.as_slice()).copied().unwrap_or(0);
                    for (unit, key) in &live {
                        assert_eq!(copies(key), 1, "seed {seed} round {round}: live {unit}");
                    }
                    for key in &gone {
                        assert_eq!(copies(key), 0, "seed {seed} round {round}: a purged key");
                    }
                }
            });
        }
    });
}

#[test]
fn a_purge_interrupted_after_the_forget_finishes_after_a_restart() {
    let w = world();
    let unit = w.unit();
    let id = w.put(unit, TEXT);
    let key = w.wrapped_key(unit);
    w.forget(unit);
    assert_eq!(w.pending(), [unit]);
    assert!(w.blob(id).exists(), "the file goes with the purge");
    let World {
        dir,
        store,
        content,
        ids,
        space,
        actor,
    } = w;
    drop(store);
    let w = World {
        store: open_store(&dir),
        dir,
        content,
        ids,
        space,
        actor,
    };
    assert_eq!(w.pending(), [unit]);
    assert_eq!(w.content.purge(&w.store).unwrap().units, [unit]);
    assert!(!w.blob(id).exists() && !w.database_holds(&key));
    assert!(w.pending().is_empty());
}

#[test]
fn a_file_that_cannot_be_deleted_keeps_its_unit_pending_and_does_not_block_others() {
    let w = world();
    let (stuck, fine) = (w.unit(), w.unit());
    let (a, b) = (w.put(stuck, TEXT), w.put(fine, TEXT));
    w.forget(stuck);
    w.forget(fine);
    // a directory in the file's place cannot be removed as a file, even by root
    std::fs::remove_file(w.blob(a)).unwrap();
    std::fs::create_dir(w.blob(a)).unwrap();
    let done = w.content.purge(&w.store).unwrap();
    assert_eq!(done.units, [fine]);
    assert_eq!(done.failed.len(), 1);
    assert_eq!(done.failed[0].0, stuck);
    assert!(matches!(done.failed[0].1, ContentError::Io { .. }));
    assert_eq!(w.pending(), [stuck]);
    assert!(!w.blob(b).exists());
    std::fs::remove_dir(w.blob(a)).unwrap();
    assert_eq!(w.content.purge(&w.store).unwrap().units, [stuck]);
    assert!(w.pending().is_empty());
}

// ---- the schema's own guards, against raw SQL ----

#[test]
fn raw_sql_cannot_revive_replace_or_delete_a_unit_key_or_item() {
    let w = world();
    let (gone, active) = (w.unit(), w.unit());
    let (old, live) = (w.put(gone, TEXT), w.put(active, TEXT));
    w.forget(gone);
    let erase = "format = NULL, nonce = NULL, ciphertext_hash = NULL";
    let hash = "0".repeat(64);
    let (space, actor) = (w.space, w.actor);
    let fresh = ContentId::generate(&w.ids).unwrap();
    let spare = w.unit();
    let item = |id: ContentId, unit: DeletionUnitId, space: SpaceId, rest: &str| {
        format!(
            "INSERT OR REPLACE INTO content_item VALUES ('{id}', '{unit}', '{space}', '{actor}', 'normal', 1, {rest})"
        )
    };
    let full = format!("1, zeroblob(24), '{hash}'");
    let other = SpaceId::generate(&w.ids).unwrap();
    w.sql("INSERT INTO content_unit_key (sealed) VALUES (zeroblob(72))")
        .unwrap();
    // slots: 1 the forgotten unit's, 2 the active one's, 3 free
    let unit = |id: DeletionUnitId, rest: &str| {
        format!("INSERT OR REPLACE INTO content_unit VALUES ('{id}', '{space}', 1, {rest})")
    };
    let set = |id: DeletionUnitId, change: &str| {
        format!("UPDATE content_unit SET {change} WHERE deletion_unit_id = '{id}'")
    };
    let refused = [
        set(gone, "forgotten_at_ms = NULL"),
        set(gone, "forgotten_at_ms = 5"),
        set(gone, "forgotten_at_ms = 5, purged_at_ms = 5"),
        set(gone, "key_slot = 3, purged_at_ms = 5"),
        set(gone, "key_slot = NULL, format = NULL, purged_at_ms = 5"),
        set(gone, "format = NULL, purged_at_ms = 5"),
        set(active, "key_slot = 3"),
        set(
            active,
            "key_slot = NULL, format = NULL, forgotten_at_ms = 5",
        ),
        set(active, "purged_at_ms = 5"),
        set(active, "forgotten_at_ms = 5, purged_at_ms = 5"),
        set(
            gone,
            &format!("deletion_unit_id = '{spare}', purged_at_ms = 5"),
        ),
        set(gone, &format!("space_id = '{other}', purged_at_ms = 5")),
        set(gone, "created_at_ms = 5, purged_at_ms = 5"),
        format!("DELETE FROM content_unit WHERE deletion_unit_id = '{gone}'"),
        unit(gone, "1, 3, NULL, NULL"),
        unit(spare, "NULL, NULL, NULL, NULL"),
        unit(spare, "1, NULL, NULL, NULL"),
        unit(spare, "1, NULL, 5, NULL"),
        unit(spare, "NULL, 3, NULL, NULL"),
        unit(spare, "1, 3, NULL, 5"),
        unit(spare, "2, 3, NULL, NULL"),
        unit(spare, "1, 2, NULL, NULL"),
        unit(spare, "1, 4, NULL, NULL"),
        "UPDATE content_unit_key SET sealed = zeroblob(72) WHERE slot = 2".into(),
        "UPDATE content_unit_key SET sealed = randomblob(72) WHERE slot = 1".into(),
        "UPDATE content_unit_key SET slot = 9, sealed = zeroblob(72) WHERE slot = 1".into(),
        "DELETE FROM content_unit_key WHERE slot = 1".into(),
        "INSERT OR REPLACE INTO content_unit_key VALUES (2, randomblob(72))".into(),
        "INSERT INTO content_unit_key VALUES (0, randomblob(72))".into(),
        "INSERT INTO content_unit_key VALUES (-1, randomblob(72))".into(),
        "INSERT INTO content_unit_key VALUES (-9, randomblob(72))".into(),
        "INSERT INTO content_unit_key (sealed) VALUES (zeroblob(71))".into(),
        format!("UPDATE content_item SET {erase} WHERE content_id = '{live}'"),
        format!(
            "UPDATE content_item SET format = 1, nonce = zeroblob(24), ciphertext_hash = '{hash}' WHERE content_id = '{old}'"
        ),
        format!("UPDATE content_item SET content_id = '{fresh}' WHERE content_id = '{old}'"),
        format!("UPDATE content_item SET deletion_unit_id = '{active}' WHERE content_id = '{old}'"),
        format!("UPDATE content_item SET space_id = '{other}' WHERE content_id = '{old}'"),
        format!("UPDATE content_item SET created_by = 'x' WHERE content_id = '{old}'"),
        format!("UPDATE content_item SET privacy_class = 'normal' WHERE content_id = '{old}'"),
        format!("UPDATE content_item SET created_at_ms = 5 WHERE content_id = '{old}'"),
        format!("DELETE FROM content_item WHERE content_id = '{live}'"),
        item(live, active, space, &full),
        item(fresh, gone, space, &full),
        item(fresh, spare, space, &full),
        item(fresh, active, other, &full),
        item(fresh, active, space, "NULL, NULL, NULL"),
        item(fresh, active, space, &format!("1, NULL, '{hash}'")),
        item(fresh, active, space, "1, zeroblob(24), NULL"),
        item(fresh, active, space, &format!("2, zeroblob(24), '{hash}'")),
        item(fresh, active, space, &format!("1, zeroblob(12), '{hash}'")),
        item(fresh, active, space, "1, zeroblob(24), 'short'"),
        item(fresh, active, space, &full).replace("'normal'", "'public'"),
        "DELETE FROM content_space_key".into(),
        "UPDATE content_space_key SET created_at_ms = 5".into(),
        format!(
            "INSERT OR REPLACE INTO content_space_key VALUES ('{space}', 1, '{}', zeroblob(24), zeroblob(48), 1)",
            "a".repeat(32)
        ),
        format!(
            "INSERT INTO content_space_key VALUES ('{other}', 2, '{}', zeroblob(24), zeroblob(48), 1)",
            "a".repeat(32)
        ),
        format!(
            "INSERT INTO content_space_key VALUES ('{other}', 1, 'short', zeroblob(24), zeroblob(48), 1)"
        ),
        format!(
            "INSERT INTO content_space_key VALUES ('{other}', 1, '{}', zeroblob(23), zeroblob(48), 1)",
            "a".repeat(32)
        ),
        format!(
            "INSERT INTO content_space_key VALUES ('{other}', 1, '{}', zeroblob(24), zeroblob(47), 1)",
            "a".repeat(32)
        ),
    ];
    for sql in &refused {
        assert!(w.sql(sql).is_err(), "accepted: {sql}");
    }
    // controls: the well-formed neighbours of the refused rows are accepted
    w.sql(&format!(
        "INSERT INTO content_space_key VALUES ('{other}', 1, '{}', zeroblob(24), zeroblob(48), 1)",
        "a".repeat(32)
    ))
    .unwrap();
    w.sql(&unit(spare, "1, 3, NULL, NULL")).unwrap();
    w.sql(&item(fresh, active, space, &full)).unwrap();
    assert_eq!(w.get(live).unwrap(), TEXT);
}

#[test]
fn a_purged_unit_stays_as_it_is_and_an_empty_tombstone_cannot_be_deleted() {
    let w = world();
    let unit = w.unit();
    w.forget(unit);
    let delete = format!("DELETE FROM content_unit WHERE deletion_unit_id = '{unit}'");
    assert!(w.sql(&delete).is_err());
    let rename = format!(
        "UPDATE content_unit SET deletion_unit_id = '{}', purged_at_ms = 5",
        w.unit()
    );
    assert!(w.sql(&rename).is_err());
    w.content.purge(&w.store).unwrap();
    assert!(w.sql(&delete).is_err());
    for at in ["5", "NULL"] {
        let sql = format!("UPDATE content_unit SET purged_at_ms = {at}");
        assert!(w.sql(&sql).is_err(), "accepted: {sql}");
    }
}

#[test]
fn a_unit_whose_key_is_still_there_cannot_be_marked_purged() {
    let w = world();
    let unit = w.unit();
    w.put(unit, TEXT);
    w.sql("UPDATE content_unit SET forgotten_at_ms = 5")
        .unwrap();
    let done = w.content.purge(&w.store).unwrap();
    assert!(done.units.is_empty());
    assert_eq!(done.failed.len(), 1);
    assert_eq!(w.pending(), [unit]);
    w.sql("UPDATE content_unit_key SET sealed = zeroblob(72)")
        .unwrap();
    assert_eq!(w.content.purge(&w.store).unwrap().units, [unit]);
}

/// On a connection without `recursive_triggers`, REPLACE removes a row
/// without firing its DELETE trigger, so the insert guards must hold alone.
#[test]
fn replace_is_refused_on_any_connection() {
    let w = world();
    let (gone, active) = (w.unit(), w.unit());
    w.forget(gone);
    let id = w.put(active, TEXT);
    let raw =
        rikuri_storage::rusqlite::Connection::open(w.dir.path().join("state/rikuri.db")).unwrap();
    let (space, actor) = (w.space, w.actor);
    for sql in [
        format!(
            "INSERT OR REPLACE INTO content_unit VALUES ('{gone}', '{space}', 1, NULL, NULL, 5, NULL)"
        ),
        "INSERT OR REPLACE INTO content_unit_key VALUES (1, randomblob(72))".into(),
        format!(
            "INSERT OR REPLACE INTO content_space_key VALUES ('{space}', 1, '{}', zeroblob(24), zeroblob(48), 1)",
            "a".repeat(32)
        ),
        format!(
            "INSERT OR REPLACE INTO content_item VALUES ('{id}', '{active}', '{space}', '{actor}', 'normal', 1, 1, zeroblob(24), '{}')",
            "0".repeat(64)
        ),
    ] {
        let e = raw.execute_batch(&sql).unwrap_err().to_string();
        assert!(
            e.contains("never replaced")
                || e.contains("only appended")
                || e.contains("new content needs"),
            "{e}"
        );
    }
    assert_eq!(w.get(id).unwrap(), TEXT);
}

/// The same property for a key table large enough to have three levels of
/// pages, where splitting works differently. The rows are written directly:
/// 30,000 real units would take minutes.
#[test]
fn a_large_key_table_never_holds_a_second_copy_either() {
    let w = world();
    let key = |i: u64| {
        let half = blake3::hash(&i.to_le_bytes());
        [half.as_bytes(), half.as_bytes(), &half.as_bytes()[..8]].concat()
    };
    let (rows, step) = (30_000u64, 2_500);
    for from in (0..rows).step_by(step) {
        w.store
            .write(|tx| -> Result<(), ContentError> {
                for i in from..from + step as u64 {
                    tx.execute(
                        "INSERT INTO content_unit_key (sealed) VALUES (?1)",
                        params![key(i)],
                    )?;
                }
                // every third of all so far, some of them for the first time
                tx.execute(
                    "UPDATE content_unit_key SET sealed = zeroblob(72) WHERE slot % 3 = 0",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
    }
    w.store.clear_log().unwrap();
    let bytes = w.database_bytes();
    let mut seen = std::collections::HashMap::new();
    for at in bytes.windows(8) {
        *seen.entry(at).or_insert(0u32) += 1;
    }
    for i in 0..rows {
        // a key's first 8 bytes occur three times in it
        let expected = if (i + 1) % 3 == 0 { 0 } else { 3 };
        let found = seen.get(&key(i)[..8]).copied().unwrap_or(0);
        assert_eq!(found, expected, "key {i}");
    }
}

/// ADR 0021: a mark recognises the same bytes in the same space, and only
/// with the key.
#[test]
fn a_mark_depends_on_the_bytes_the_space_and_the_key() {
    let w = world();
    let mark = |content: &ContentStore, space, what: &[u8]| {
        w.store.read(|tx| content.mark(tx, space, what)).unwrap()
    };
    assert_eq!(mark(&w.content, w.space, b"id"), None, "no key yet");
    let first = w.unit();
    w.put(first, b"text");
    let id = mark(&w.content, w.space, b"id").unwrap();
    assert_eq!(mark(&w.content, w.space, b"id"), Some(id));
    assert_ne!(mark(&w.content, w.space, b"ie"), Some(id));
    assert_ne!(id, *blake3::hash(b"id").as_bytes());

    // the same after a forget and after a restart
    w.forget(first);
    let same = ContentStore::open(&blobs(&w.dir), SecretKey::from_bytes([7; 32])).unwrap();
    assert_eq!(mark(&same, w.space, b"id"), Some(id));

    // another space, and another key
    let other = SpaceId::generate(&w.ids).unwrap();
    assert_eq!(mark(&w.content, other, b"id"), None);
    let mut new = w.new_in(w.unit());
    new.space_id = other;
    w.try_put(&new, b"text").unwrap();
    let elsewhere = mark(&w.content, other, b"id").unwrap();
    assert_ne!(elsewhere, id);
    let wrong = ContentStore::open(&blobs(&w.dir), SecretKey::from_bytes([8; 32])).unwrap();
    let e = w.store.read(|tx| wrong.mark(tx, w.space, b"id"));
    assert!(matches!(e, Err(ContentError::WrongMasterKey)), "{e:?}");
}

/// S01.10: a backup made today must open with the spare key in any later
/// version, so what the key is made of is fixed here.
#[test]
fn the_backup_key_never_changes() {
    let w = world();
    let key = w.content.backup_key();
    assert_eq!(key.id(), "36871eeddff228f9a9a4866d771f9382");
    let sealed: Vec<u8> = "9d4d114217e54088a4a837e73383d008463b4b02f253dd3000fb0ed47bdc90f1bdd567f6ea26c6f39890b08ab576"
        .as_bytes()
        .chunks(2)
        .map(|h| u8::from_str_radix(std::str::from_utf8(h).unwrap(), 16).unwrap())
        .collect();
    assert_eq!(key.open("test", &sealed).unwrap().as_slice(), b"golden");
    assert!(key.open("other", &sealed).is_none());
    assert!(key.open("test", &sealed[1..]).is_none());
    assert!(key.open("test", &sealed[..10]).is_none());
    let again = key.seal("test", b"golden").unwrap();
    assert_ne!(again, sealed);
    assert_eq!(key.open("test", &again).unwrap().as_slice(), b"golden");
    assert!(!format!("{key:?}").contains("[7"), "{key:?}");
}

/// S01.10: an item's file goes into a backup and comes back only if it is
/// what was stored.
#[test]
fn a_sealed_file_leaves_and_returns_only_as_it_was_stored() {
    let w = world();
    let (a, b) = (w.unit(), w.unit());
    let (id, other) = (w.put(a, TEXT), w.put(b, b"other"));
    let sealed_file = |id| w.store.read(|tx| w.content.sealed_file(tx, id));
    let put_back = |id, bytes: &[u8]| w.store.read(|tx| w.content.put_back(tx, id, bytes));
    let live = || w.store.read(|tx| w.content.live(tx)).unwrap();
    let forgotten = || w.store.read(|tx| w.content.forgotten(tx)).unwrap();
    assert_eq!((live(), forgotten()), (vec![id, other], vec![]));

    let sealed = sealed_file(id).unwrap();
    assert_eq!(sealed, std::fs::read(w.blob(id)).unwrap());
    std::fs::remove_file(w.blob(id)).unwrap();
    assert!(matches!(sealed_file(id), Err(ContentError::Corrupt { .. })));
    for wrong in [&sealed[1..], &sealed_file(other).unwrap()] {
        assert!(matches!(
            put_back(id, wrong),
            Err(ContentError::Corrupt { .. })
        ));
        assert!(!w.blob(id).exists());
    }
    put_back(id, &sealed).unwrap();
    assert_eq!(w.get(id).unwrap(), TEXT);

    std::fs::write(w.blob(id), &sealed[1..]).unwrap();
    assert!(matches!(sealed_file(id), Err(ContentError::Corrupt { .. })));
    // forgotten, it cannot come back
    std::fs::write(w.blob(id), &sealed).unwrap();
    w.forget(a);
    assert_eq!((live(), forgotten()), (vec![other], vec![a]));
    assert!(sealed_file(id).is_err() && put_back(id, &sealed).is_err());
}
