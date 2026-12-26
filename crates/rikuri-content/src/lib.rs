//! Encrypted content and forgetting (Stage Plan S01.01, ADR 0020).
//!
//! Every piece of sensitive content is one ciphertext file. Its key belongs
//! to its deletion unit, that key is stored only wrapped by its space's key,
//! and the space's key only wrapped by the master key, which the caller
//! supplies, usually from its own file ([`master_key`]). Forgetting a unit erases its key in
//! one transaction; [`ContentStore::purge`] then removes what is left on disk.
//!
//! Writes and reads take the caller's [`Tx`], so content commits together
//! with the state and event that refer to it.

mod backup;
mod cipher;
mod error;
mod files;
mod key_file;
mod rows;
mod schema;
mod spare;

pub use backup::BackupKey;
pub use cipher::{Cipher, KEY_BYTES, NONCE_BYTES, SecretKey, TAG_BYTES, XChaCha};
pub use error::ContentError;
pub use key_file::master_key;
pub use rows::{AuditRow, ItemRow, UnitRow, audit, has_space_key, item, items, unit};
pub use schema::MIGRATIONS;
pub use spare::{Restored, check_spare, place_spare, restore_spare, save_spare, spare_was_saved};

use std::collections::BTreeSet;
use std::path::Path;

use rikuri_domain::{
    ActorId, ContentId, ContentRef, DeletionUnitId, IdSource, PrivacyClass, SpaceId, Timestamp,
};
use rikuri_storage::rusqlite::{OptionalExtension, params};
use rikuri_storage::{Store, Tx};

use zeroize::Zeroizing;

use files::BlobDir;

/// The largest content one item may hold. Encryption is in one piece in
/// memory (ADR 0020, Consequences).
pub const MAX_CONTENT_BYTES: usize = 64 * 1024 * 1024;
/// The same, encrypted.
const MAX_SEALED_BYTES: usize = MAX_CONTENT_BYTES + TAG_BYTES;

/// The length of a [`ContentStore::mark`].
pub const MARK_BYTES: usize = 32;

/// The stored format this build writes: XChaCha20-Poly1305, whole item.
const FORMAT: i64 = 1;

/// Whose content is being stored, and how restricted it is. All of it is
/// authenticated with the ciphertext.
#[derive(Debug, Clone, Copy)]
pub struct NewContent {
    pub space_id: SpaceId,
    pub deletion_unit_id: DeletionUnitId,
    pub created_by: ActorId,
    pub privacy_class: PrivacyClass,
}

/// Decrypted content, wiped from memory when dropped. `Debug` never shows it.
pub struct Plaintext {
    bytes: Zeroizing<Vec<u8>>,
    pub created_by: ActorId,
    pub privacy_class: PrivacyClass,
}

impl Plaintext {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl std::fmt::Debug for Plaintext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plaintext")
            .field("len", &self.bytes.len())
            .field("privacy_class", &self.privacy_class)
            .finish_non_exhaustive()
    }
}

/// What a forget did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forgotten {
    /// When the unit was first forgotten.
    pub at: Timestamp,
    /// How many content items the unit held.
    pub items: u64,
    /// False if the unit had been forgotten before this call.
    pub newly: bool,
}

/// What a purge finished and what it could not.
#[derive(Debug, Default)]
pub struct Purged {
    pub units: Vec<DeletionUnitId>,
    /// Units whose files could not all be removed; the next purge retries.
    pub failed: Vec<(DeletionUnitId, ContentError)>,
}

/// The encrypted content directory, with the master key that opens it.
pub struct ContentStore {
    files: BlobDir,
    master: SecretKey,
    master_id: String,
    cipher: Box<dyn Cipher>,
}

impl std::fmt::Debug for ContentStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentStore")
            .field("files", &self.files)
            .finish_non_exhaustive()
    }
}

/// A one-way fingerprint of a master key, so the wrong key is told apart
/// from damage.
fn master_key_id(key: &SecretKey) -> String {
    let id = blake3::derive_key("rikuri-content 2026-12-23 master key id v1", key.as_bytes());
    blake3::Hash::from_bytes(id).to_hex()[..32].to_owned()
}

/// What a space key is bound to.
fn space_binding(space: SpaceId) -> Vec<u8> {
    format!("rikuri-content/1/space-key\n{space}").into_bytes()
}

/// What a deletion unit's key is bound to.
fn unit_binding(space: SpaceId, unit: DeletionUnitId) -> Vec<u8> {
    format!("rikuri-content/1/unit-key\n{space}\n{unit}").into_bytes()
}

/// What a content item is bound to.
fn item_binding(id: ContentId, n: &NewContent) -> Vec<u8> {
    format!(
        "rikuri-content/1/item\n{id}\n{}\n{}\n{}\n{}",
        n.space_id, n.deletion_unit_id, n.created_by, n.privacy_class
    )
    .into_bytes()
}

/// A wrapped deletion-unit key as stored: its nonce, then the ciphertext.
const SEALED_KEY_BYTES: usize = NONCE_BYTES + KEY_BYTES + TAG_BYTES;

/// A deletion unit's row.
enum Unit {
    Active {
        slot: i64,
        sealed: [u8; SEALED_KEY_BYTES],
    },
    Forgotten {
        at: Timestamp,
    },
}

impl ContentStore {
    /// Opens the content directory, creating it owner-only. A directory that
    /// group or others can access is refused.
    pub fn open(dir: &Path, master: SecretKey) -> Result<ContentStore, ContentError> {
        ContentStore::open_with(dir, master, Box::new(XChaCha))
    }

    /// For checking `master` against the stored keys, without the content.
    pub(crate) fn without_files(master: SecretKey) -> ContentStore {
        ContentStore {
            files: BlobDir::none(),
            master_id: master_key_id(&master),
            master,
            cipher: Box::new(XChaCha),
        }
    }

    /// [`ContentStore::open`] with another cipher. For tests that make
    /// encryption or randomness fail.
    pub fn open_with(
        dir: &Path,
        master: SecretKey,
        cipher: Box<dyn Cipher>,
    ) -> Result<ContentStore, ContentError> {
        Ok(ContentStore {
            files: BlobDir::open(dir)?,
            master_id: master_key_id(&master),
            master,
            cipher,
        })
    }

    /// Encrypts and stores `plaintext` under its deletion unit's key, making
    /// the unit's key (and the space's) on first use. The file is durable
    /// before the row exists; if the transaction then rolls back, the file is
    /// an orphan ([`ContentStore::orphans`]).
    pub fn put(
        &self,
        tx: &Tx<'_>,
        ids: &dyn IdSource,
        now: Timestamp,
        new: &NewContent,
        plaintext: &[u8],
    ) -> Result<ContentRef, ContentError> {
        if plaintext.len() > MAX_CONTENT_BYTES {
            return Err(ContentError::TooLarge {
                size: plaintext.len(),
                max: MAX_CONTENT_BYTES,
            });
        }
        let key = match self.unit(tx, new.space_id, new.deletion_unit_id)? {
            Some(Unit::Active { sealed, .. }) => {
                self.unwrap_unit_key(tx, new.space_id, new.deletion_unit_id, &sealed)?
            }
            Some(Unit::Forgotten { .. }) => {
                return Err(ContentError::Forgotten {
                    unit: new.deletion_unit_id,
                });
            }
            None => self.create_unit_key(tx, now, new.space_id, new.deletion_unit_id)?,
        };
        let id = ContentId::generate(ids)?;
        let nonce = self.nonce()?;
        let ciphertext = self
            .cipher
            .seal(&key, &nonce, &item_binding(id, new), plaintext)?;
        self.files.write(id, &ciphertext)?;
        tx.execute(
            "INSERT INTO content_item (content_id, deletion_unit_id, space_id, created_by,
                 privacy_class, created_at_ms, format, nonce, ciphertext_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id.to_string(),
                new.deletion_unit_id.to_string(),
                new.space_id.to_string(),
                new.created_by.to_string(),
                new.privacy_class.as_str(),
                now.millis(),
                FORMAT,
                nonce,
                blake3::hash(&ciphertext).to_hex().as_str(),
            ],
        )?;
        Ok(ContentRef {
            content_id: id,
            deletion_unit_id: new.deletion_unit_id,
        })
    }

    /// Decrypts one item of `space`. Refuses a forgotten one, and one whose
    /// key, row or file is not exactly what was stored.
    pub fn materialize(
        &self,
        tx: &Tx<'_>,
        space: SpaceId,
        id: ContentId,
    ) -> Result<Plaintext, ContentError> {
        let row = tx
            .query_row(
                "SELECT deletion_unit_id, created_by, privacy_class, nonce, ciphertext_hash,
                     space_id
                 FROM content_item WHERE content_id = ?1",
                params![id.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<[u8; NONCE_BYTES]>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()?
            .ok_or(ContentError::NotFound { kind: "content" })?;
        let bad = |reason| ContentError::corrupt_content(id, reason);
        let new = NewContent {
            space_id: space,
            deletion_unit_id: row.0.parse().map_err(|_| bad("deletion unit ID"))?,
            created_by: row.1.parse().map_err(|_| bad("author ID"))?,
            privacy_class: row.2.parse().map_err(|_| bad("privacy class"))?,
        };
        let unit = match self.unit(tx, space, new.deletion_unit_id) {
            // an intact unit of another space; the item must agree
            Err(ContentError::NotFound { .. }) if row.5 != space.to_string() => {
                return Err(ContentError::NotFound { kind: "content" });
            }
            Err(ContentError::NotFound { .. }) => {
                return Err(bad("its space is not its deletion unit's"));
            }
            other => other?,
        };
        if row.5 != space.to_string() {
            return Err(bad("its space is not its deletion unit's"));
        }
        let key = match unit {
            Some(Unit::Active { sealed, .. }) => {
                self.unwrap_unit_key(tx, space, new.deletion_unit_id, &sealed)?
            }
            Some(Unit::Forgotten { .. }) => {
                return Err(ContentError::Forgotten {
                    unit: new.deletion_unit_id,
                });
            }
            None => return Err(bad("its deletion unit has no row")),
        };
        let (Some(nonce), Some(hash)) = (row.3, row.4) else {
            return Err(bad("erased although its deletion unit is active"));
        };
        let ciphertext = self
            .files
            .read(id, MAX_SEALED_BYTES)?
            .ok_or_else(|| bad("its file is missing or too large"))?;
        if blake3::hash(&ciphertext).to_hex().as_str() != hash {
            return Err(bad("its file does not match its recorded hash"));
        }
        let bytes = self
            .cipher
            .open(&key, &nonce, &item_binding(id, &new), &ciphertext)
            .ok_or_else(|| bad("it does not decrypt with its key and labels"))?;
        Ok(Plaintext {
            bytes,
            created_by: new.created_by,
            privacy_class: new.privacy_class,
        })
    }

    /// Forgets a deletion unit: erases its key and its items' nonces and
    /// hashes, and keeps the row as the tombstone. After the commit nothing
    /// in the unit can be read or added. A unit that never held content gets
    /// a tombstone too, so content cannot arrive in it later; whether the ID
    /// is one the caller knows is the caller's check. Repeating it changes
    /// nothing. Call [`ContentStore::purge`] after the commit.
    pub fn forget(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        space: SpaceId,
        unit: DeletionUnitId,
    ) -> Result<Forgotten, ContentError> {
        let id = unit.to_string();
        let items = tx.query_row(
            "SELECT count(*) FROM content_item WHERE deletion_unit_id = ?1",
            params![id],
            |r| r.get::<_, i64>(0),
        )?;
        let items = u64::try_from(items).unwrap_or_default();
        match self.unit(tx, space, unit)? {
            Some(Unit::Forgotten { at }) => {
                return Ok(Forgotten {
                    at,
                    items,
                    newly: false,
                });
            }
            Some(Unit::Active { slot, .. }) => {
                tx.execute(
                    "UPDATE content_unit SET forgotten_at_ms = ?2 WHERE deletion_unit_id = ?1",
                    params![id, now.millis()],
                )?;
                // same length, so SQLite overwrites the key where it is
                tx.execute(
                    "UPDATE content_unit_key SET sealed = zeroblob(72) WHERE slot = ?1",
                    params![slot],
                )?;
                tx.execute(
                    "UPDATE content_item SET format = NULL, nonce = NULL, ciphertext_hash = NULL
                     WHERE deletion_unit_id = ?1",
                    params![id],
                )?;
            }
            None => {
                tx.execute(
                    "INSERT INTO content_unit
                         (deletion_unit_id, space_id, created_at_ms, forgotten_at_ms)
                     VALUES (?1, ?2, ?3, ?3)",
                    params![id, space.to_string(), now.millis()],
                )?;
            }
        }
        Ok(Forgotten {
            at: now,
            items,
            newly: true,
        })
    }

    /// Finishes every committed forget: clears old copies of the erased keys
    /// from the database's log, deletes the ciphertext files, then marks the
    /// unit purged. A unit that never had a key was one of the caller's own
    /// rows, whose words were in the database itself; for those it is written
    /// anew. Safe to repeat and to run at start; a unit it could not finish
    /// stays pending.
    pub fn purge(&self, store: &Store) -> Result<Purged, ContentError> {
        let (pending, bare) = store.read(|tx| -> Result<_, ContentError> {
            Ok((self.pending_purge(tx)?, pending_without_key(tx)?))
        })?;
        let mut done = Purged::default();
        if pending.is_empty() {
            return Ok(done);
        }
        if bare.is_empty() {
            store.clear_log()?;
        } else {
            store.rewrite()?;
            // at once: there can be thousands, and none has a file
            store.write(|tx| purged(tx, &bare, store.now()))?;
            done.units.extend(&bare);
        }
        for unit in pending.into_iter().filter(|u| !bare.contains(u)) {
            match self.purge_unit(store, unit) {
                Ok(()) => done.units.push(unit),
                Err(e) => done.failed.push((unit, e)),
            }
        }
        Ok(done)
    }

    fn purge_unit(&self, store: &Store, unit: DeletionUnitId) -> Result<(), ContentError> {
        let items: Vec<ContentId> = store.read(|tx| {
            parse_ids(
                tx,
                "SELECT content_id FROM content_item WHERE deletion_unit_id = ?1",
                params![unit.to_string()],
            )
        })?;
        self.files.remove(&items)?;
        store.write(|tx| purged(tx, &[unit], store.now()))
    }

    /// Units that are forgotten but not yet purged. Not empty for long is a
    /// health problem: something could not be deleted.
    pub fn pending_purge(&self, tx: &Tx<'_>) -> Result<Vec<DeletionUnitId>, ContentError> {
        parse_ids(
            tx,
            "SELECT deletion_unit_id FROM content_unit
             WHERE forgotten_at_ms IS NOT NULL AND purged_at_ms IS NULL
             ORDER BY deletion_unit_id",
            [],
        )
    }

    /// Files in the content directory that no row names: left by a
    /// transaction that rolled back, or not Rikuri's. Listed, never deleted
    /// (ADR 0020 §2).
    pub fn orphans(&self, tx: &Tx<'_>) -> Result<Vec<String>, ContentError> {
        let mut found = Vec::new();
        for name in self.files.list()? {
            let known = match files::content_id_of(&name) {
                Some(id) => tx
                    .query_row(
                        "SELECT 1 FROM content_item WHERE content_id = ?1",
                        params![id.to_string()],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some(),
                None => false,
            };
            if !known {
                found.push(name);
            }
        }
        Ok(found)
    }

    /// How many items should be readable, and which of them have no file.
    pub fn missing(&self, tx: &Tx<'_>) -> Result<(usize, Vec<ContentId>), ContentError> {
        let files: BTreeSet<ContentId> = self
            .files
            .list()?
            .iter()
            .filter_map(|n| files::content_id_of(n))
            .collect();
        let mut live = self.live(tx)?;
        let items = live.len();
        live.retain(|id| !files.contains(id));
        Ok((items, live))
    }

    /// The key for backups of what this store protects.
    pub fn backup_key(&self) -> BackupKey {
        BackupKey::of(&self.master)
    }

    /// Every deletion unit that was forgotten.
    pub fn forgotten(&self, tx: &Tx<'_>) -> Result<Vec<DeletionUnitId>, ContentError> {
        parse_ids(
            tx,
            "SELECT deletion_unit_id FROM content_unit WHERE forgotten_at_ms IS NOT NULL
             ORDER BY deletion_unit_id",
            [],
        )
    }

    /// Every item that should be readable.
    pub fn live(&self, tx: &Tx<'_>) -> Result<Vec<ContentId>, ContentError> {
        parse_ids(
            tx,
            "SELECT content_id FROM content_item WHERE format IS NOT NULL ORDER BY content_id",
            [],
        )
    }

    /// An item's file as it is on the disk, still encrypted, if it is exactly
    /// what was stored.
    pub fn sealed_file(&self, tx: &Tx<'_>, id: ContentId) -> Result<Vec<u8>, ContentError> {
        let sealed = self
            .files
            .read(id, MAX_SEALED_BYTES)?
            .ok_or_else(|| ContentError::corrupt_content(id, "its file is missing or too large"))?;
        self.check_sealed(tx, id, &sealed)?;
        Ok(sealed)
    }

    /// Puts back the file of a stored item that has none, as
    /// [`ContentStore::sealed_file`] gave it.
    pub fn put_back(&self, tx: &Tx<'_>, id: ContentId, sealed: &[u8]) -> Result<(), ContentError> {
        self.check_sealed(tx, id, sealed)?;
        self.files.write(id, sealed)
    }

    fn check_sealed(&self, tx: &Tx<'_>, id: ContentId, sealed: &[u8]) -> Result<(), ContentError> {
        let hash: Option<Option<String>> = tx
            .query_row(
                "SELECT ciphertext_hash FROM content_item WHERE content_id = ?1",
                params![id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        if hash.flatten().as_deref() != Some(blake3::hash(sealed).to_hex().as_str()) {
            return Err(ContentError::corrupt_content(
                id,
                "its file does not match its recorded hash",
            ));
        }
        Ok(())
    }

    /// Checks that this master key opens every space's key, so the wrong key
    /// or a damaged one is found before content is asked for.
    pub fn check_keys(&self, tx: &Tx<'_>) -> Result<(), ContentError> {
        for space in parse_ids(tx, "SELECT space_id FROM content_space_key", [])? {
            self.space_key(tx, space)?;
        }
        Ok(())
    }

    /// Checks that `key_file` still holds this master key and that it and the
    /// content directory are still the owner's alone. Without that file, what
    /// is stored from now on is lost when this process ends, so call this
    /// before each `put`, not only at start.
    pub fn check_files(&self, key_file: &Path) -> Result<(), ContentError> {
        key_file::check(key_file, &self.master)?;
        self.files.check()
    }

    /// A keyed fingerprint of `what` in `space`: the same bytes give the same
    /// mark, and without the space's key a mark can be neither made nor
    /// matched to a guess. It outlives a forget, so mark only what may be
    /// recognised afterwards (ADR 0021). `None` while the space has no key,
    /// so nothing in it was ever marked.
    pub fn mark(
        &self,
        tx: &Tx<'_>,
        space: SpaceId,
        what: &[u8],
    ) -> Result<Option<[u8; MARK_BYTES]>, ContentError> {
        Ok(self.space_key(tx, space)?.map(|space_key| {
            let key = SecretKey(blake3::derive_key(
                "rikuri-content 2026-12-23 space mark v1",
                space_key.as_bytes(),
            ));
            *blake3::keyed_hash(key.as_bytes(), what).as_bytes()
        }))
    }

    /// The unit's row. An intact unit of another space answers as not found.
    /// The key proves which space that is, so an edited space is reported as
    /// damage; a forgotten unit has no key left to prove it.
    fn unit(
        &self,
        tx: &Tx<'_>,
        space: SpaceId,
        unit: DeletionUnitId,
    ) -> Result<Option<Unit>, ContentError> {
        let Some((owner, forgotten, slot, sealed)) = tx
            .query_row(
                "SELECT space_id, forgotten_at_ms, slot, sealed
                 FROM content_unit LEFT JOIN content_unit_key ON slot = key_slot
                 WHERE deletion_unit_id = ?1",
                params![unit.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, Option<i64>>(2)?,
                        r.get::<_, Option<[u8; SEALED_KEY_BYTES]>>(3)?,
                    ))
                },
            )
            .optional()?
        else {
            return Ok(None);
        };
        let bad = |reason| ContentError::Corrupt {
            what: unit.to_string(),
            reason,
        };
        let found = match (forgotten, slot, sealed) {
            (Some(at), _, _) => Unit::Forgotten { at: Timestamp(at) },
            (None, Some(slot), Some(sealed)) => Unit::Active { slot, sealed },
            (None, _, _) => return Err(bad("neither a key nor a tombstone")),
        };
        if owner != space.to_string() {
            let owner = owner.parse().map_err(|_| bad("space ID"))?;
            if let Unit::Active { sealed, .. } = &found {
                self.unwrap_unit_key(tx, owner, unit, sealed)?;
            }
            return Err(ContentError::NotFound {
                kind: "deletion unit",
            });
        }
        Ok(Some(found))
    }

    fn create_unit_key(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        space: SpaceId,
        unit: DeletionUnitId,
    ) -> Result<SecretKey, ContentError> {
        let space_key = match self.space_key(tx, space)? {
            Some(k) => k,
            None => self.create_space_key(tx, now, space)?,
        };
        let key = self.new_key()?;
        let nonce = self.nonce()?;
        let wrapped = self.cipher.seal(
            &space_key,
            &nonce,
            &unit_binding(space, unit),
            key.as_bytes(),
        )?;
        tx.execute(
            "INSERT INTO content_unit_key (sealed) VALUES (?1)",
            params![[&nonce[..], &wrapped].concat()],
        )?;
        tx.execute(
            "INSERT INTO content_unit
                 (deletion_unit_id, space_id, created_at_ms, format, key_slot)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                unit.to_string(),
                space.to_string(),
                now.millis(),
                FORMAT,
                tx.last_insert_rowid(),
            ],
        )?;
        Ok(key)
    }

    fn unwrap_unit_key(
        &self,
        tx: &Tx<'_>,
        space: SpaceId,
        unit: DeletionUnitId,
        sealed: &[u8; SEALED_KEY_BYTES],
    ) -> Result<SecretKey, ContentError> {
        let space_key = self
            .space_key(tx, space)?
            .ok_or_else(|| ContentError::Corrupt {
                what: space.to_string(),
                reason: "the space's key is missing",
            })?;
        let mut nonce = [0u8; NONCE_BYTES];
        let (head, wrapped) = sealed.split_at(NONCE_BYTES);
        nonce.copy_from_slice(head);
        self.unwrap_key(
            &space_key,
            &nonce,
            &unit_binding(space, unit),
            wrapped,
            unit.to_string(),
        )
    }

    fn create_space_key(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        space: SpaceId,
    ) -> Result<SecretKey, ContentError> {
        let key = self.new_key()?;
        let nonce = self.nonce()?;
        let wrapped =
            self.cipher
                .seal(&self.master, &nonce, &space_binding(space), key.as_bytes())?;
        tx.execute(
            "INSERT INTO content_space_key
                 (space_id, format, master_key_id, nonce, wrapped_key, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                space.to_string(),
                FORMAT,
                self.master_id,
                nonce,
                wrapped,
                now.millis()
            ],
        )?;
        Ok(key)
    }

    fn space_key(&self, tx: &Tx<'_>, space: SpaceId) -> Result<Option<SecretKey>, ContentError> {
        let Some((master_id, nonce, wrapped)) = tx
            .query_row(
                "SELECT master_key_id, nonce, wrapped_key
                 FROM content_space_key WHERE space_id = ?1",
                params![space.to_string()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, [u8; NONCE_BYTES]>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                    ))
                },
            )
            .optional()?
        else {
            return Ok(None);
        };
        if master_id != self.master_id {
            return Err(ContentError::WrongMasterKey);
        }
        self.unwrap_key(
            &self.master,
            &nonce,
            &space_binding(space),
            &wrapped,
            space.to_string(),
        )
        .map(Some)
    }

    fn unwrap_key(
        &self,
        by: &SecretKey,
        nonce: &[u8; NONCE_BYTES],
        bound: &[u8],
        wrapped: &[u8],
        what: String,
    ) -> Result<SecretKey, ContentError> {
        self.cipher
            .open(by, nonce, bound, wrapped)
            .and_then(|k| <[u8; KEY_BYTES]>::try_from(k.as_slice()).ok())
            .map(SecretKey::from_bytes)
            .ok_or(ContentError::Corrupt {
                what,
                reason: "its stored key does not unwrap",
            })
    }

    fn new_key(&self) -> Result<SecretKey, ContentError> {
        let mut key = SecretKey([0u8; KEY_BYTES]);
        self.cipher.random(&mut key.0)?;
        Ok(key)
    }

    fn nonce(&self) -> Result<[u8; NONCE_BYTES], ContentError> {
        let mut nonce = [0u8; NONCE_BYTES];
        self.cipher.random(&mut nonce)?;
        Ok(nonce)
    }
}

fn pending_without_key(tx: &Tx<'_>) -> Result<BTreeSet<DeletionUnitId>, ContentError> {
    let units = parse_ids(
        tx,
        "SELECT deletion_unit_id FROM content_unit
         WHERE forgotten_at_ms IS NOT NULL AND purged_at_ms IS NULL AND key_slot IS NULL",
        [],
    )?;
    Ok(units.into_iter().collect())
}

fn purged<'a>(
    tx: &Tx<'_>,
    units: impl IntoIterator<Item = &'a DeletionUnitId>,
    now: Timestamp,
) -> Result<(), ContentError> {
    for unit in units {
        tx.execute(
            "UPDATE content_unit SET purged_at_ms = ?2 WHERE deletion_unit_id = ?1",
            params![unit.to_string(), now.millis()],
        )?;
    }
    Ok(())
}

/// Runs `sql`, whose one column is an ID.
fn parse_ids<T: std::str::FromStr>(
    tx: &Tx<'_>,
    sql: &str,
    params: impl rikuri_storage::rusqlite::Params,
) -> Result<Vec<T>, ContentError> {
    let mut stmt = tx.prepare(sql)?;
    let rows = stmt.query_map(params, |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for raw in rows {
        let raw = raw?;
        out.push(raw.parse().map_err(|_| ContentError::Corrupt {
            what: rikuri_domain::bounded(&raw),
            reason: "not a valid ID",
        })?);
    }
    Ok(out)
}
