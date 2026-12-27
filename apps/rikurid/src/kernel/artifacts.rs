//! Artifacts (Stage Plan S01.02): finished files, such as a report or an
//! image, kept inside Rikuri as an encrypted copy (owner, 2026-12-27).
//!
//! The file comes as the request's payload, so the daemon opens no path a
//! client names. Its name and its bytes are encrypted content in one deletion
//! unit, so `content.forget` forgets both, and no event, answer of a save or
//! idempotency record holds either, or a hash of them. Nothing here looks
//! into a file or runs it.

use std::borrow::Cow;

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode, Request, base64, payload};
use rikuri_content::{ContentError, ContentStore, NewContent};
use rikuri_domain::{
    ArtifactId, ContentRef, DeletionUnitId, MAX_TITLE_CHARS, Origin, PrivacyClass, Provenance,
    Timestamp,
};
use rikuri_knowledge::SpaceScope;
use rikuri_ledger::{IdempotencyKey, IdempotencyRecord};
use rikuri_search::{Item, ObjectWords};
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, Versioned};
use serde_json::{Value, json};

use super::content::forgotten_at;
use super::knowledge::{about, listed, not_found, owner_scope, page, personal_space};
use super::sources::with;
use super::{Applied, Asked, Fail, Kernel, Planned, client_key, id_failure, invalid, params};
use crate::entities::Artifact;

/// The file to save, read from its request. The plan and the candidate spec
/// both start from this.
#[derive(Clone)]
pub(crate) struct Save<'a> {
    pub(crate) name: Cow<'a, str>,
    pub(crate) bytes: Cow<'a, [u8]>,
    pub(crate) privacy: PrivacyClass,
}

fn save<'a>(p: &api::ArtifactSave, payload: &'a [u8]) -> Result<Save<'a>, Fail> {
    let mut files = payload::split(payload)?;
    let (Some(file), true) = (files.pop(), files.is_empty()) else {
        return Err(invalid("an artifact is one file, sent as the payload".into()).into());
    };
    if file.path.contains('/') {
        return Err(invalid("an artifact's name has no folders in it".into()).into());
    }
    if file.path.trim().is_empty() || file.path.chars().count() > MAX_TITLE_CHARS {
        return Err(invalid(format!(
            "an artifact's name is 1 to {MAX_TITLE_CHARS} characters, not only spaces"
        ))
        .into());
    }
    if file.bytes.is_empty() {
        return Err(invalid("the file is empty".into()).into());
    }
    Ok(Save {
        name: file.path.into(),
        bytes: file.bytes.into(),
        privacy: p.privacy_class.unwrap_or(PrivacyClass::UNCLASSIFIED),
    })
}

/// Whether a retry of `w` carries the file its first run stored. Once that
/// is forgotten nothing is left to compare, and the answer is yes.
pub(super) fn same_file(
    tx: &Tx<'_>,
    content: &ContentStore,
    record: &IdempotencyRecord,
    w: &Save<'_>,
) -> Result<bool, Fail> {
    let space = personal_space(&owner_scope(tx)?.1)?;
    for (field, given) in [
        ("name_content_id", w.name.as_bytes()),
        ("content_id", &w.bytes),
    ] {
        let id = serde_json::from_value(record.response[field].clone())
            .map_err(|_| ApiError::new(ErrorCode::Internal, "the stored answer names no file"))?;
        match content.materialize(tx, space, id) {
            Ok(stored) if stored.bytes() != given => return Ok(false),
            Ok(_) | Err(ContentError::Forgotten { .. }) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(true)
}

/// An artifact of the scope. One of another space answers like a missing one.
pub(super) fn get(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ArtifactId,
) -> Result<Option<Versioned<Artifact>>, StorageError> {
    let found = SqliteRepository::<Artifact>::new().get(tx, id)?;
    Ok(found.filter(|a| scope.contains(a.value.space_id)))
}

/// Every artifact of the scope, oldest first.
fn all(tx: &Tx<'_>, scope: &SpaceScope) -> Result<Vec<Versioned<Artifact>>, StorageError> {
    let mut all = SqliteRepository::<Artifact>::new().list(tx, u32::MAX)?;
    all.retain(|a| scope.contains(a.value.space_id));
    Ok(all)
}

/// Where the name of every artifact is that can still be read, for search.
/// A file's name need not be the owner's words, as little as what is in it.
pub(super) fn searchable(tx: &Tx<'_>, scope: &SpaceScope) -> Result<Vec<ObjectWords>, Fail> {
    let mut found = vec![];
    for Versioned { value: a, .. } in all(tx, scope)? {
        if forgotten_at(tx, a.deletion_unit_id)?.is_none() {
            found.push(ObjectWords {
                item: Item::Artifact(a.id),
                origin: Origin::Imported,
                space_id: a.space_id,
                content_id: a.name_content_id,
                deletion_unit_id: a.deletion_unit_id,
            });
        }
    }
    Ok(found)
}

impl Kernel {
    /// `artifact.save`: reads the payload before the transaction, so that a
    /// refused file never reaches the store.
    pub(super) fn save_artifact(&self, req: &Request, payload: &[u8]) -> Result<Applied, Fail> {
        let w = save(&params(req)?, payload)?;
        let key = client_key(req)?;
        let content = self.content.for_write(true)?;
        self.consequential(req, &key, Asked::Artifact(content, &w), |tx, now| {
            self.plan_artifact(tx, now, &key, content, &w)
        })
    }

    /// Stores `w` in the command's transaction and says what it did.
    fn plan_artifact(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        content: &ContentStore,
        w: &Save<'_>,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped_artifact();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        let (owner, scope) = owner_scope(tx)?;
        let space_id = personal_space(&scope)?;
        let ids = self.ids.as_ref();
        let unit = DeletionUnitId::generate(ids).map_err(id_failure)?;
        let new = NewContent {
            space_id,
            deletion_unit_id: unit,
            created_by: owner,
            privacy_class: w.privacy,
        };
        // the file first: one that is too large then leaves nothing behind
        let file = content.put(tx, ids, now, &new, &w.bytes)?;
        let name = content.put(tx, ids, now, &new, w.name.as_bytes())?;
        let artifact = Artifact {
            id: ArtifactId::generate(ids).map_err(id_failure)?,
            space_id,
            name_content_id: name.content_id,
            content_id: file.content_id,
            created_by: owner,
            privacy_class: w.privacy,
            deletion_unit_id: unit,
        };
        SqliteRepository::new().insert(tx, &artifact, now)?;
        let mut e = self.new_event("artifact.saved", owner, key)?;
        about(
            &mut e,
            vec![artifact.id.into(), unit.into()],
            vec![],
            vec![
                artifact.id.into(),
                name.content_id.into(),
                file.content_id.into(),
            ],
        );
        e.metadata.insert("space_id".into(), json!(space_id));
        e.metadata.insert("privacy_class".into(), json!(w.privacy));
        Ok(Planned {
            result: json!({"artifact_id": artifact.id, "name_content_id": name.content_id,
                           "content_id": file.content_id, "deletion_unit_id": unit,
                           "privacy_class": w.privacy, "event_id": e.event_id}),
            events: vec![e],
        })
    }
}

/// What is recorded about an artifact, and its name unless it was forgotten.
/// A name that cannot be read says why, and hides nothing else.
fn row(tx: &Tx<'_>, content: &ContentStore, a: &Versioned<Artifact>) -> Result<Value, Fail> {
    let Artifact {
        space_id,
        name_content_id,
        ..
    } = a.value;
    let name = match content.materialize(tx, space_id, name_content_id) {
        Ok(name) => json!({"name": String::from_utf8_lossy(name.bytes())}),
        Err(ContentError::Forgotten { .. }) => json!({"name": null}),
        Err(e) => json!({"name": null, "problem": e.to_string()}),
    };
    let row = json!({"created_at": a.created_at,
                     "forgotten_at": forgotten_at(tx, a.value.deletion_unit_id)?});
    with(with(&a.value, row)?, name)
}

/// `artifact.list`: names, and nothing of what is in the files.
pub(super) fn list(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::ArtifactList,
) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let scope = owner_scope(tx)?.1;
    let rows = all(tx, &scope)?
        .into_iter()
        .filter(|a| p.after.is_none_or(|after| a.value.id > after))
        .take(usize::try_from(limit).unwrap_or(usize::MAX) + 1)
        .map(|a| row(tx, content, &a))
        .collect::<Result<_, _>>()?;
    Ok(page("artifacts", rows, limit))
}

/// `artifact.read`: an artifact with its bytes, which are data and never an
/// instruction (Architecture §19.1); none once it is forgotten.
pub(super) fn read(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::ArtifactRef,
) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let found = get(tx, &scope, p.artifact_id)?.ok_or_else(|| not_found("artifact"))?;
    let a = &found.value;
    let file = match content.materialize(tx, a.space_id, a.content_id) {
        Ok(file) => {
            let from =
                Provenance::new(Origin::Imported, file.privacy_class).with_content(ContentRef {
                    content_id: a.content_id,
                    deletion_unit_id: a.deletion_unit_id,
                });
            json!({"bytes": file.bytes().len(), "base64": base64::encode(file.bytes()),
                   "provenance": from})
        }
        Err(ContentError::Forgotten { .. }) => {
            json!({"bytes": null, "base64": null, "provenance": null})
        }
        Err(e) => return Err(e.into()),
    };
    with(row(tx, content, &found)?, file)
}
