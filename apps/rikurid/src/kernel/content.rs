//! Encrypted content in the kernel (Stage Plan S01.01, ADR 0020): the
//! commands over `rikuri-content`, the master key's file, erasing what was
//! forgotten, and content's health.
//!
//! A write takes the same one-transaction path as every other command. Its
//! event, answer and idempotency record never hold the text or a hash of it:
//! a hash that outlived a forget would confirm a guess (ADR 0020 §2).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode};
use rikuri_content::{ContentError, ContentStore, NewContent};
use rikuri_domain::{DeletionUnitId, PrivacyClass, Timestamp};
use rikuri_ledger::{IdempotencyKey, IdempotencyRecord};
use rikuri_storage::{Store, Tx};
use serde_json::{Value, json};

use super::knowledge::{about, owner_scope, personal_space};
use super::projection::{self, Rest};
use super::{Fail, Kernel, Planned, id_failure, invalid, storage_error};
use crate::health::{ComponentHealth, HealthState};

/// The master key's file inside a Rikuri home directory, apart from the
/// database and the content (ADR 0020 §7).
pub fn master_key_path(home: &Path) -> PathBuf {
    home.join("keys").join("master.key")
}

/// The encrypted files inside a Rikuri home directory (Architecture §21).
pub fn blob_dir(home: &Path) -> PathBuf {
    home.join("content").join("encrypted-blobs")
}

/// A content write, parsed from its request. The plan and the candidate spec
/// both start from this, so neither has to trust the other.
#[derive(Clone, PartialEq)]
pub(crate) enum Write {
    Put { text: String, privacy: PrivacyClass },
    Forget { unit: DeletionUnitId },
}

pub(super) fn put(p: api::ContentPut) -> Result<Write, Fail> {
    if p.text.is_empty() {
        return Err(invalid("text must not be empty".into()).into());
    }
    Ok(Write::Put {
        text: p.text,
        privacy: p.privacy_class.unwrap_or(PrivacyClass::UNCLASSIFIED),
    })
}

pub(super) fn forget(p: api::ContentForget) -> Result<Write, Fail> {
    Ok(Write::Forget {
        unit: p.deletion_unit_id,
    })
}

/// The words of a request that its idempotency record must not remember.
pub(super) const WORDS: &[&str] = &["text"];

/// The request as its idempotency record may remember it: without its `words`.
/// [`same_text`] and `sources::same_words` compare a retry's words instead.
pub(super) fn without(words: &[&str], params: &Value) -> Value {
    let mut kept = serde_json::Map::new();
    for (name, value) in params.as_object().into_iter().flatten() {
        if !words.contains(&name.as_str()) {
            kept.insert(name.clone(), value.clone());
        }
    }
    Value::Object(kept)
}

/// Whether a retry of a `content.put` or `idea.capture` carries the text its first run stored.
/// Once that is forgotten nothing is left to compare, and the answer is yes.
pub(super) fn same_text(
    tx: &Tx<'_>,
    content: &ContentStore,
    record: &IdempotencyRecord,
    text: &str,
) -> Result<bool, Fail> {
    let id = serde_json::from_value(record.response["content_id"].clone())
        .map_err(|_| ApiError::new(ErrorCode::Internal, "the stored answer names no content"))?;
    let space = personal_space(&owner_scope(tx)?.1)?;
    match content.materialize(tx, space, id) {
        Ok(stored) => Ok(stored.bytes() == text.as_bytes()),
        Err(ContentError::Forgotten { .. }) => Ok(true),
        Err(e) => Err(e.into()),
    }
}

/// When the words of an object were forgotten, if they were.
pub(crate) fn forgotten_at(
    tx: &Tx<'_>,
    unit: DeletionUnitId,
) -> Result<Option<Timestamp>, ContentError> {
    match rikuri_content::unit(tx, unit)? {
        Some(unit) => Ok(unit.forgotten_at),
        None => Err(ContentError::NotFound {
            kind: "deletion unit of an object",
        }),
    }
}

impl From<ContentError> for Fail {
    fn from(e: ContentError) -> Fail {
        let code = match e {
            ContentError::Storage(s) => return Fail::Api(storage_error(s)),
            ContentError::Ids(i) => return id_failure(i),
            ContentError::TooLarge { .. } | ContentError::SpareKey { .. } => {
                ErrorCode::InvalidRequest
            }
            ContentError::NotFound { .. } => ErrorCode::NotFound,
            ContentError::Forgotten { .. } => ErrorCode::InvalidState,
            ContentError::Io { .. }
            | ContentError::Cipher(_)
            | ContentError::WrongMasterKey
            | ContentError::MasterKeyMissing { .. }
            | ContentError::MasterKeyFile { .. }
            | ContentError::Corrupt { .. } => ErrorCode::StorageFailure,
        };
        Fail::Api(ApiError::new(code, e.to_string()))
    }
}

/// The daemon's encrypted content, or why it cannot be used. A key problem
/// stops content, not the rest of Rikuri.
pub(super) struct Service {
    store: Result<ContentStore, String>,
    key_file: PathBuf,
    health: Mutex<ComponentHealth>,
    /// Why the last purge left something behind.
    purge_error: Mutex<Option<String>>,
}

impl Service {
    pub(super) fn open(home: &Path, store: &Store) -> Service {
        let key_file = master_key_path(home);
        let opened = rikuri_content::master_key(&key_file, store)
            .and_then(|key| ContentStore::open(&blob_dir(home), key))
            .and_then(|content| {
                store.read(|tx| content.check_keys(tx))?;
                Ok(content)
            });
        Service {
            store: opened.map_err(|e| e.to_string()),
            key_file,
            health: Mutex::new(ComponentHealth::new("content")),
            purge_error: Mutex::new(None),
        }
    }

    pub(super) fn problem(&self) -> Option<&str> {
        self.store.as_ref().err().map(String::as_str)
    }

    /// The content store, or a refusal that says why there is none.
    pub(super) fn get(&self) -> Result<&ContentStore, Fail> {
        self.store.as_ref().map_err(|why| {
            ApiError::new(
                ErrorCode::StorageFailure,
                format!("stored content is unavailable: {why}"),
            )
            .into()
        })
    }

    /// The content store for a write. New content also needs the key's file as it
    /// was at the start: this process holds the key, but without the file
    /// whatever it stored would be lost when it stops.
    pub(super) fn for_write(&self, stores_new: bool) -> Result<&ContentStore, Fail> {
        let content = self.get()?;
        if stores_new {
            content.check_files(&self.key_file).map_err(|e| {
                ApiError::new(
                    ErrorCode::StorageFailure,
                    format!("nothing new is stored: {e}"),
                )
            })?;
        }
        Ok(content)
    }

    /// Erases from disk what committed forgets left. What it cannot finish
    /// stays pending, is reported by health, and is tried again at the next
    /// forget and the next start.
    pub(super) fn purge(&self, store: &Store) {
        let Ok(content) = &self.store else {
            return;
        };
        let error = match content.purge(store) {
            Ok(done) => done.failed.first().map(|(_, e)| e.to_string()),
            Err(e) => Some(e.to_string()),
        };
        if let Ok(mut last) = self.purge_error.lock() {
            *last = error;
        }
    }

    /// Checks content on evidence: the key opens every space and is still
    /// safe in its file, every readable item has a file, and no forget waits
    /// for its purge. A file's bytes are checked only when it is read. Runs in
    /// the consistency replay's own read: a read of its own would succeed
    /// where the replay failed, and hide that from the store's health.
    pub(super) fn check(&self, tx: &Tx<'_>) -> Checked {
        let content = match &self.store {
            Ok(c) => c,
            Err(why) => return Checked::critical(format!("unavailable: {why}"), 0),
        };
        let look = || -> Result<_, ContentError> {
            content.check_keys(tx)?;
            Ok((
                content.missing(tx)?,
                content.pending_purge(tx)?.len(),
                content.orphans(tx)?.len(),
            ))
        };
        let ((items, missing), pending, orphans) = match look() {
            Ok(f) => f,
            Err(e) => return Checked::critical(e.to_string(), 0),
        };
        if let Err(e) = content.check_files(&self.key_file) {
            return Checked::critical(
                format!(
                    "{e}. Nothing new is stored until this is put right. \
                     What is stored can still be read while rikurid keeps running"
                ),
                items,
            );
        }
        if let Some(first) = missing.first() {
            let n = missing.len();
            return Checked::critical(
                format!("the files of {n} stored item(s) are missing, first {first}"),
                items,
            );
        }
        if pending > 0 {
            let why = self.purge_error.lock().ok().and_then(|e| e.clone());
            return Checked {
                state: HealthState::Degraded,
                detail: format!(
                    "{pending} forgotten unit(s) unreadable but not yet erased from disk ({}); \
                     restart rikurid to try again",
                    why.as_deref().unwrap_or("not tried yet")
                ),
                items,
            };
        }
        let spare = match self.needs_spare(items) {
            true => "; no spare key was ever saved (rikurid key save FILE)",
            false => "",
        };
        Checked {
            state: HealthState::Healthy,
            detail: format!("{items} stored item(s); {orphans} unreferenced file(s){spare}"),
            items,
        }
    }

    /// Whether losing the key file would lose stored content for all that is
    /// known: there is content, and no spare of its key was ever saved.
    fn needs_spare(&self, items: usize) -> bool {
        items > 0 && self.store.is_ok() && !self.spare_seen()
    }

    /// Whether a spare of the key in use was ever saved, checked or used.
    pub(super) fn spare_seen(&self) -> bool {
        self.store
            .as_ref()
            .is_ok_and(|c| rikuri_content::spare_was_saved(&self.key_file, c))
    }

    pub(super) fn record(&self, at: Timestamp, c: Checked) {
        if let Ok(mut h) = self.health.lock() {
            h.record_state(at, c.state, c.detail, c.items);
        }
    }

    pub(super) fn health(&self) -> ComponentHealth {
        self.health
            .lock()
            .map(|h| h.clone())
            .unwrap_or_else(|_| ComponentHealth::new("content"))
    }
}

/// What one look at the content found.
pub(super) struct Checked {
    state: HealthState,
    detail: String,
    /// Items that should be readable.
    items: usize,
}

impl Checked {
    pub(super) fn critical(detail: String, items: usize) -> Checked {
        Checked {
            state: HealthState::Critical,
            detail,
            items,
        }
    }
}

/// `content.show`: the text, and what is recorded about it.
pub(super) fn show(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::ContentShow,
) -> Result<Value, Fail> {
    let space = personal_space(&owner_scope(tx)?.1)?;
    let stored = content.materialize(tx, space, p.content_id)?;
    let text = std::str::from_utf8(stored.bytes()).map_err(|_| {
        ApiError::new(
            ErrorCode::InvalidState,
            format!("{} is not text", p.content_id),
        )
    })?;
    let row = rikuri_content::item(tx, p.content_id)?
        .ok_or(ContentError::NotFound { kind: "content" })?;
    Ok(json!({
        "content_id": row.id, "deletion_unit_id": row.deletion_unit_id,
        "created_by": stored.created_by, "created_at": row.created_at,
        "privacy_class": stored.privacy_class, "text": text
    }))
}

impl Kernel {
    /// Carries out `w` in the command's transaction and says what it did.
    pub(super) fn plan_content(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        content: &ContentStore,
        w: &Write,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped_content();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        let (owner, scope) = owner_scope(tx)?;
        let space_id = personal_space(&scope)?;
        let ids = self.ids.as_ref();
        match w {
            Write::Put { text, privacy } => {
                let unit = DeletionUnitId::generate(ids).map_err(id_failure)?;
                let new = NewContent {
                    space_id,
                    deletion_unit_id: unit,
                    created_by: owner,
                    privacy_class: *privacy,
                };
                let id = content.put(tx, ids, now, &new, text.as_bytes())?.content_id;
                let mut e = self.new_event("content.stored", owner, key)?;
                about(
                    &mut e,
                    vec![id.into(), unit.into()],
                    vec![],
                    vec![id.into()],
                );
                e.metadata.insert("space_id".into(), json!(space_id));
                e.metadata.insert("privacy_class".into(), json!(privacy));
                Ok(Planned {
                    result: json!({"content_id": id, "deletion_unit_id": unit,
                                   "privacy_class": privacy, "event_id": e.event_id}),
                    events: vec![e],
                })
            }
            Write::Forget { unit } => {
                // `ContentStore::forget` makes a tombstone for a unit it does
                // not know, so one that holds no content is refused here, and
                // in the same words one that is in another space
                let known = rikuri_content::unit(tx, *unit)?;
                if known.is_none_or(|u| u.space_id != space_id) {
                    return Err(ContentError::NotFound {
                        kind: "deletion unit with content",
                    }
                    .into());
                }
                let done = content.forget(tx, now, space_id, *unit)?;
                if !done.newly {
                    return Err(ApiError::new(
                        ErrorCode::InvalidState,
                        format!("{unit} was already forgotten"),
                    )
                    .into());
                }
                // what the owner changed on its page holds its words too
                let edits = projection::edits_of(tx, &scope, *unit)?;
                let mut items = done.items;
                for edit in &edits {
                    items += content.forget(tx, now, space_id, *edit)?.items;
                }
                let mut e = self.new_event("content.forgotten", owner, key)?;
                let units = std::iter::once(unit).chain(&edits);
                about(&mut e, units.map(|u| (*u).into()).collect(), vec![], vec![]);
                e.metadata.insert("items".into(), json!(items));
                Ok(Planned {
                    result: json!({"deletion_unit_id": unit, "forgotten_at": done.at,
                                   "items": items, "edits_forgotten": edits.len(),
                                   "event_id": e.event_id}),
                    events: vec![e],
                })
            }
        }
    }

    /// Adds to a forget's answer whether the units are erased from disk by
    /// now, and what the generated pages may still hold. The recorded answer
    /// says neither: it was written before.
    pub(super) fn with_erased(
        &self,
        units: Vec<DeletionUnitId>,
        rest: &Rest,
        mut result: Value,
    ) -> Value {
        let is_purged = |tx: &Tx<'_>, unit| -> Result<bool, ContentError> {
            Ok(rikuri_content::unit(tx, unit)?.is_some_and(|u| u.purged_at.is_some()))
        };
        let erased = self.store.read(|tx| {
            let purged: Result<Vec<bool>, _> =
                units.into_iter().map(|u| is_purged(tx, u)).collect();
            Ok::<_, ContentError>(purged?.into_iter().all(|p| p))
        });
        result["erased"] = json!(erased.unwrap_or(false) && !rest.may_hold);
        if !rest.files.is_empty() {
            result["still_in"] = projection::some(&rest.files);
        }
        result
    }

    /// Whether content is stored and no spare of its key was ever saved.
    pub fn needs_spare_key(&self) -> bool {
        let items = self.content.health().work_completed;
        self.content
            .needs_spare(usize::try_from(items).unwrap_or(usize::MAX))
    }

    /// Why stored content cannot be used, if it cannot.
    pub fn content_problem(&self) -> Option<String> {
        self.content.problem().map(str::to_owned)
    }
}
