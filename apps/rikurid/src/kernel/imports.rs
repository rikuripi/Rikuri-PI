//! Imports in the kernel (Stage Plan S01.03, ADR 0021): the export's files
//! arrive as the request's payload, an importer reads them, and
//! `rikuri-sources` stores what it found in the command's one transaction.
//!
//! The import has one event of its own, and causes one for each source,
//! version, external ID and message it stores. None of them, nor the answer
//! kept for a retry, holds anything the export says.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode, payload};
use rikuri_content::ContentStore;
use rikuri_domain::{PrivacyClass, SourceId, SourceVersionId, SpaceId, Timestamp, bounded};
use rikuri_import::{Checked, ImportError, Importer, SnapshotFile};
use rikuri_ledger::{IdempotencyKey, IdempotencyRecord, NewEvent};
use rikuri_sources::{
    self as sources, ImportOutcome, ImportRequest, Opened, Reader, SourceError, SourceIdentity,
    Writer,
};
use rikuri_storage::Tx;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::knowledge::{about, owner_scope, personal_space};
use super::sources::{about_captured, about_message, about_updated};
use super::{Applied, Asked, Fail, Kernel, Planned, client_key, invalid, params};
use rikuri_api::Request;

/// An import, read and checked. The plan and the candidate spec both start
/// from this, so neither has to trust the other.
pub(crate) struct Run<'a> {
    pub(crate) checked: Checked<'a>,
    pub(crate) privacy: PrivacyClass,
    /// Now, when not given.
    pub(crate) captured_at: Option<Timestamp>,
    pub(crate) bring_back: BTreeSet<SourceId>,
}

/// What an import did, in numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Counts {
    pub(crate) created: u64,
    pub(crate) updated: u64,
    pub(crate) unchanged: u64,
    pub(crate) older: u64,
    pub(crate) skipped: u64,
    pub(crate) messages: u64,
}

/// Adds the numbers to what an event or an answer says.
pub(crate) fn counted(mut said: Value, counts: &Counts) -> Value {
    for (name, n) in [
        ("created", counts.created),
        ("updated", counts.updated),
        ("unchanged", counts.unchanged),
        ("older", counts.older),
        ("skipped", counts.skipped),
        ("messages", counts.messages),
    ] {
        said[name] = json!(n);
    }
    said
}

/// What `import.completed` says, besides the space and what was brought back.
pub(crate) fn said(run: &Run<'_>, space: SpaceId, at: Timestamp, counts: &Counts) -> Value {
    counted(
        json!({"space_id": space, "privacy_class": run.privacy, "kind": run.checked.kind(),
               "importer": run.checked.tag(), "captured_at": run.captured_at.unwrap_or(at)}),
        counts,
    )
}

/// A refused export: its stable code, and never anything from the file.
fn refused(importer: &dyn Importer, e: ImportError) -> Fail {
    Fail::Api(
        ApiError::new(ErrorCode::InvalidRequest, format!("not imported: {e}"))
            .with_details(json!({"importer": importer.tag(), "import": e.code, "item": e.item})),
    )
}

/// Runs an importer over untrusted bytes. One that panics, against its
/// contract, loses the import and not the daemon.
fn read<'a>(importer: &'a dyn Importer, files: &[SnapshotFile<'a>]) -> Result<Checked<'a>, Fail> {
    match catch_unwind(AssertUnwindSafe(|| rikuri_import::read(importer, files))) {
        Ok(checked) => checked.map_err(|e| refused(importer, e)),
        Err(_) => Err(ApiError::new(
            ErrorCode::Internal,
            "not imported: the importer failed on this export",
        )
        .with_details(json!({"importer": importer.tag(), "import": "panicked"}))
        .into()),
    }
}

/// Whether a retry of `run` carries the export its first run stored: as many
/// chats or notes, each stored as it is there, or forgotten since. As many as
/// the first run left alone for being older may be that instead, whatever they
/// say: their words were not stored (ADR 0021 §6).
pub(super) fn same_export(
    tx: &Tx<'_>,
    content: &ContentStore,
    record: &IdempotencyRecord,
    run: &Run<'_>,
) -> Result<bool, Fail> {
    let count = |field: &str| record.response[field].as_u64().unwrap_or(0);
    let stored = ["created", "updated", "unchanged", "older", "skipped"].map(count);
    let candidates = run.checked.candidates();
    if u64::try_from(candidates.len()) != Ok(stored.iter().sum()) {
        return Ok(false);
    }
    let scope = owner_scope(tx)?.1;
    let space = personal_space(&scope)?;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let mut older = count("older");
    for candidate in candidates {
        let id = &candidate.external_id;
        let Some(source) = reader.find_import(space, run.checked.kind(), id)? else {
            return Ok(false);
        };
        if source.forgotten_at.is_some() {
            continue;
        }
        let mut found = false;
        for version in sources::versions(tx, &scope, source.id)?.iter().rev() {
            let title = candidate.title.as_deref();
            if holds(&reader, version.id, &candidate.original, title)? {
                found = true;
                break;
            }
        }
        if !found {
            if older == 0 || !reader.is_older(source.id, &run.checked, candidate)? {
                return Ok(false);
            }
            older -= 1;
        }
    }
    Ok(true)
}

/// Whether a version has exactly this original and title.
pub(crate) fn holds(
    reader: &Reader<'_, '_>,
    version: SourceVersionId,
    original: &[u8],
    title: Option<&str>,
) -> Result<bool, SourceError> {
    let stored = reader.read_title(version)?;
    Ok(
        stored.as_ref().map(Opened::bytes) == title.map(str::as_bytes)
            && reader.read_original(version)?.bytes() == original,
    )
}

/// What `source.identified` says of an imported source.
fn about_identity(e: &mut NewEvent, identity: &SourceIdentity) {
    let results = vec![identity.external_content_id.into()];
    about(e, vec![identity.source_id.into()], vec![], results);
}

impl Kernel {
    /// The importers that `import.run` can name, instead of those it has.
    #[must_use]
    pub fn with_importers(mut self, importers: Vec<Box<dyn Importer>>) -> Kernel {
        self.importers = importers;
        self
    }

    /// `import.run`: reads the export before the transaction, so that a
    /// refused one never reaches the store.
    pub(super) fn import(&self, req: &Request, bytes: &[u8]) -> Result<Applied, Fail> {
        let p: api::ImportRun = params(req)?;
        let key = client_key(req)?;
        let named = |i: &&dyn Importer| i.tag().split('/').next() == Some(&p.importer);
        let mut importers = self.importers.iter().map(AsRef::as_ref);
        let importer = importers.find(named).ok_or_else(|| {
            let known: Vec<&str> = self.importers.iter().map(|i| i.tag()).collect();
            invalid(format!(
                "there is no importer \"{}\"; this daemon has: {}",
                bounded(&p.importer),
                if known.is_empty() {
                    "none yet".to_owned()
                } else {
                    known.join(", ")
                }
            ))
        })?;
        let content = self.content.for_write(true)?;
        let files = payload::split(bytes)?;
        let snapshot: Vec<SnapshotFile<'_>> = files
            .iter()
            .map(|f| SnapshotFile {
                path: &f.path,
                bytes: f.bytes,
            })
            .collect();
        let run = Run {
            checked: read(importer, &snapshot)?,
            privacy: p.privacy_class.unwrap_or(PrivacyClass::UNCLASSIFIED),
            captured_at: p.captured_at,
            bring_back: p.bring_back,
        };
        let mut applied =
            self.consequential(req, &key, Asked::Import(content, &run), |tx, now| {
                self.plan_import(tx, now, &key, content, &run)
            })?;
        // not recorded: the titles are the export's
        applied.result["forgotten"] = self
            .store
            .read(|tx| still_forgotten(tx, content, &run))
            .unwrap_or(Value::Null);
        // from the export alone, so a retry says the same
        applied.result["left_out"] = json!(run.checked.left_out());
        Ok(applied)
    }

    /// Stores `run` in the command's transaction and says what it did.
    fn plan_import(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        content: &ContentStore,
        run: &Run<'_>,
    ) -> Result<Planned, Fail> {
        let (owner, scope) = owner_scope(tx)?;
        let request = ImportRequest {
            space_id: personal_space(&scope)?,
            privacy_class: run.privacy,
            created_by: owner,
            captured_at: run.captured_at.unwrap_or(now),
            bring_back: run.bring_back.clone(),
        };
        #[cfg(test)]
        let request = super::plant::changed_import(request);
        let writer = Writer {
            tx,
            scope: &scope,
            content,
            ids: self.ids.as_ref(),
            now,
        };
        let imported = writer.import(&request, &run.checked)?;
        let mut whole = self.new_event("import.completed", owner, key)?;
        let part = |event_type: &str| -> Result<NewEvent, Fail> {
            Ok(NewEvent {
                caused_by: Some(whole.event_id),
                ..self.new_event(event_type, owner, key)?
            })
        };
        let mut counts = Counts::default();
        let mut parts = vec![];
        for one in &imported {
            let (id, version) = match one.outcome {
                ImportOutcome::Unchanged => {
                    counts.unchanged += 1;
                    continue;
                }
                ImportOutcome::Older => {
                    counts.older += 1;
                    continue;
                }
                ImportOutcome::SkippedForgotten => {
                    counts.skipped += 1;
                    continue;
                }
                ImportOutcome::Created {
                    source_version_id, ..
                }
                | ImportOutcome::Updated {
                    source_version_id, ..
                } => (one.source_id, source_version_id),
            };
            let source = sources::get_source(tx, &scope, id)?;
            let version = sources::get_version(tx, &scope, version)?;
            let conversation = match source.kind.is_conversation() {
                true => Some(sources::conversation_of(tx, &scope, id)?.id),
                false => None,
            };
            if let ImportOutcome::Created { .. } = one.outcome {
                counts.created += 1;
                let mut e = part("source.captured")?;
                about_captured(&mut e, &source, &version, conversation);
                parts.push(e);
                let identity = sources::identity(tx, &scope, id)?
                    .ok_or_else(|| SourceError::Corrupt(format!("{id} has no external ID")))?;
                let mut e = part("source.identified")?;
                about_identity(&mut e, &identity);
                parts.push(e);
            } else {
                counts.updated += 1;
                let mut e = part("source.updated")?;
                about_updated(&mut e, &version);
                parts.push(e);
            }
            let Some(conversation) = conversation else {
                continue;
            };
            for m in sources::list_messages(tx, &scope, conversation, 0, u32::MAX)? {
                if m.source_version_id == version.id {
                    counts.messages += 1;
                    let mut e = part("message.added")?;
                    about_message(&mut e, &m);
                    parts.push(e);
                }
            }
        }
        let back = run.bring_back.iter().map(|s| (*s).into()).collect();
        about(&mut whole, vec![request.space_id.into()], back, vec![]);
        whole.metadata = match said(run, request.space_id, now, &counts) {
            Value::Object(said) => said,
            _ => Map::new(),
        };
        let result = json!({"importer": run.checked.tag(), "event_id": whole.event_id});
        parts.insert(0, whole);
        Ok(Planned {
            result: counted(result, &counts),
            events: parts,
        })
    }
}

/// The export's chats or notes that are forgotten now, with the titles it
/// gives them: without those, nobody could tell which one to bring back.
fn still_forgotten(tx: &Tx<'_>, content: &ContentStore, run: &Run<'_>) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let space = personal_space(&scope)?;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let mut forgotten = vec![];
    for c in run.checked.candidates() {
        if let Some(source) = reader.find_import(space, run.checked.kind(), &c.external_id)?
            && source.forgotten_at.is_some()
        {
            forgotten.push(json!({"source_id": source.id, "title": c.title}));
        }
    }
    Ok(json!(forgotten))
}
