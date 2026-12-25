//! The Markdown projection in the kernel (Stage Plan S01.08): writing the
//! pages, keeping the owner's edits of them, and the projection's health.
//!
//! The pages and how they are replaced are `rikuri-projection`'s. This module
//! gives it canonical knowledge, and keeps each edit it finds: a transaction
//! of its own through the path every write takes, read back before the page
//! may be replaced. The daemon writes in its own home only (ADR 0021 §5).

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode, Request};
use rikuri_content::{ContentError, ContentStore, NewContent};
use rikuri_domain::{AnyId, DeletionUnitId, PrivacyClass, ProjectionEditId, Timestamp};
use rikuri_ledger::IdempotencyKey;
use rikuri_projection::{Base, Blocked, Edit, Folder, ProjectionError, Rendered, Report, render};
use rikuri_storage::{Repository, SqliteRepository, Tx, Versioned};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::knowledge::{MAX_LISTED, about, listed, not_found, owner_scope, page, personal_space};
use super::{
    Applied, Asked, Fail, Kernel, Planned, id_failure, no_client_key, params, quarantine, read_only,
};
use crate::crash::Crashed;
use crate::entities::ProjectionEdit;
use crate::health::{ComponentHealth, HealthState};

impl From<ProjectionError> for Fail {
    fn from(e: ProjectionError) -> Fail {
        match e {
            ProjectionError::Knowledge(e) => e.into(),
            ProjectionError::Io { .. } => {
                ApiError::new(ErrorCode::StorageFailure, e.to_string()).into()
            }
        }
    }
}

/// One edit to keep. The plan and the candidate spec both start from this.
#[derive(Clone, PartialEq)]
pub(crate) struct Keep {
    pub(crate) id: ProjectionEditId,
    /// What the page is about.
    pub(crate) page: Option<AnyId>,
    pub(crate) text: String,
    /// A [`KeptBase`] as JSON.
    pub(crate) base: String,
    pub(crate) privacy: PrivacyClass,
}

/// How health begins after a forget that did not reach everything.
const STILL_THERE: &str = "the folder may still hold a forgotten edit";

/// A kept edit that is to be forgotten.
pub(super) struct Kept {
    /// What its page is about.
    page: Option<AnyId>,
    /// Its path and text, if it can still be read.
    place: Option<(String, String)>,
}

/// Where an edit was, and what it was made on.
#[derive(Serialize, Deserialize)]
struct KeptBase {
    path: String,
    base: Base,
}

pub(super) struct Service {
    folder: Folder,
    /// One build, comparison or clearing at a time.
    busy: Mutex<()>,
    health: Mutex<ComponentHealth>,
}

impl Service {
    pub(super) fn new(home: &Path) -> Service {
        // Not built is not a failure: nothing was asked of it yet.
        let mut health = ComponentHealth::new("projection");
        health.state = HealthState::Healthy;
        health.detail = "not used since the start".into();
        Service {
            folder: Folder::new(home),
            busy: Mutex::new(()),
            health: Mutex::new(health),
        }
    }

    fn work(&self) -> MutexGuard<'_, ()> {
        // it guards files, which a panic leaves as a crash would
        self.busy.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Clears the pages moved aside, which may hold a kept edit.
    pub(super) fn clear(&self, at: Timestamp) {
        let _work = self.work();
        if let Err(e) = self.folder.clear() {
            let why = format!(
                "pages moved aside, which may hold a kept edit, could not be cleared: {}",
                cause(&e)
            );
            self.record(at, HealthState::Degraded, why, 0);
        }
    }

    /// Removes the page of an edit about to be forgotten, if it still is that
    /// edit. Nothing is lost if the forget then fails: the edit is kept.
    fn forget_page(&self, kept: &Kept) -> Result<(), ProjectionError> {
        match &kept.place {
            Some((path, text)) => self.folder.forget(path, text, &mut |_, _| Ok(())),
            None => Ok(()),
        }
    }

    /// Takes a forgotten edit out of the folder. Whether somebody's words
    /// about the same page may still be there: what was changed since is not
    /// what was forgotten, and stays.
    fn forget(&self, at: Timestamp, kept: &Kept) -> bool {
        let _work = self.work();
        let done = self
            .forget_page(kept)
            .and_then(|()| self.folder.clear())
            .and_then(|()| {
                let place = kept.place.as_ref();
                let place = place.map(|(path, text)| (path.as_str(), text.as_str()));
                self.folder.may_hold(kept.page, place)
            });
        let why = match done {
            Ok(false) => {
                // what an earlier try said is over
                if self.health().detail.starts_with(STILL_THERE) {
                    self.record(
                        at,
                        HealthState::Healthy,
                        "a forgotten edit is gone".into(),
                        0,
                    );
                }
                return false;
            }
            Ok(true) => "a file there was changed since, or is not Rikuri's; look at it, then \
                         forget the edit again"
                .to_owned(),
            Err(e) => format!("{}; forget it again to try again", cause(&e)),
        };
        let why = format!("{STILL_THERE}: {why}");
        self.record(at, HealthState::Degraded, why, 0);
        true
    }

    pub(super) fn health(&self) -> ComponentHealth {
        self.health
            .lock()
            .map(|h| h.clone())
            .unwrap_or_else(|_| ComponentHealth::new("projection"))
    }

    fn record(&self, at: Timestamp, state: HealthState, detail: String, pages: usize) {
        if let Ok(mut h) = self.health.lock() {
            h.record_state(at, state, detail, pages);
        }
    }

    /// Records how a build went. The pages can be written again, so nothing
    /// about them is ever critical.
    fn record_build(&self, at: Timestamp, done: &Result<(Report, usize), Fail>) {
        let (state, detail, pages) = match done {
            Err(Fail::Api(e))
                if matches!(e.code, ErrorCode::StorageFailure | ErrorCode::Internal) =>
            {
                // the reason can name a page, and so what it is about
                let why = "the last build failed; its answer said why, and building again will";
                (HealthState::Degraded, why.to_owned(), 0)
            }
            // a refused request says nothing about the pages
            Err(_) => return,
            Ok((r, _)) => {
                let pages = r.written + r.unchanged;
                match r.blocked.len() {
                    0 => (HealthState::Healthy, format!("{pages} page(s)"), pages),
                    n => (
                        HealthState::Degraded,
                        format!("{n} place(s) left as they were, {pages} page(s) up to date"),
                        pages,
                    ),
                }
            }
        };
        self.record(at, state, detail, pages);
    }
}

/// What failed, without the path: a page's name is what it is about.
fn cause(e: &ProjectionError) -> String {
    match e {
        ProjectionError::Io { source, .. } => source.to_string(),
        ProjectionError::Knowledge(e) => e.to_string(),
    }
}

/// Up to [`MAX_LISTED`] of `all`, and how many there are.
fn some<T: Serialize>(all: &[T]) -> Value {
    let limit = usize::try_from(MAX_LISTED).unwrap_or(usize::MAX);
    json!({"count": all.len(), "first": &all[..all.len().min(limit)]})
}

fn blocked(all: &[Blocked]) -> Value {
    some(all)
}

fn edits(tx: &Tx<'_>) -> Result<Vec<Versioned<ProjectionEdit>>, Fail> {
    Ok(SqliteRepository::new().list(tx, u32::MAX)?)
}

/// The two texts of an edit, or none once it is forgotten.
fn texts(
    tx: &Tx<'_>,
    content: &ContentStore,
    edit: &ProjectionEdit,
) -> Result<Option<(String, KeptBase)>, Fail> {
    let read = |id| -> Result<Option<String>, Fail> {
        let stored = match content.materialize(tx, edit.space_id, id) {
            Err(ContentError::Forgotten { .. }) => return Ok(None),
            other => other?,
        };
        let text = std::str::from_utf8(stored.bytes()).map_err(|_| damaged(edit))?;
        Ok(Some(text.to_owned()))
    };
    let (Some(text), Some(base)) = (read(edit.edited)?, read(edit.base)?) else {
        return Ok(None);
    };
    let base = serde_json::from_str(&base).map_err(|_| damaged(edit))?;
    Ok(Some((text, base)))
}

fn damaged(edit: &ProjectionEdit) -> ApiError {
    ApiError::new(
        ErrorCode::StorageFailure,
        format!("{} is damaged: its texts are not what was kept", edit.id),
    )
}

fn shown(edit: &Versioned<ProjectionEdit>, base: Option<&KeptBase>) -> Value {
    let e = &edit.value;
    json!({"projection_edit_id": e.id, "path": base.map(|b| &b.path), "page": e.page,
           "kept_at": edit.created_at, "privacy_class": e.privacy_class,
           "deletion_unit_id": e.deletion_unit_id, "forgotten": base.is_none()})
}

/// The kept edits, newest first, without their texts.
pub(super) fn list(tx: &Tx<'_>, content: &ContentStore, p: &api::ListLimit) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    owner_scope(tx)?;
    let mut rows = vec![];
    for edit in edits(tx)?.iter().rev() {
        if rows.len() > usize::try_from(limit).unwrap_or(usize::MAX) {
            break;
        }
        let texts = texts(tx, content, &edit.value)?;
        rows.push(shown(edit, texts.as_ref().map(|(_, base)| base)));
    }
    Ok(page("edits", rows, limit))
}

/// One kept edit: the page as the owner left it, and as it was before.
pub(super) fn show(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::ProjectionEditRef,
) -> Result<Value, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let edit = SqliteRepository::<ProjectionEdit>::new()
        .get(tx, p.projection_edit_id)?
        .filter(|e| scope.contains(e.value.space_id))
        .ok_or_else(|| not_found("projection edit"))?;
    let texts = texts(tx, content, &edit.value)?;
    let mut answer = shown(&edit, texts.as_ref().map(|(_, base)| base));
    if let Some((text, KeptBase { base, .. })) = texts {
        answer["text"] = json!(text);
        answer["base"] = json!({"text": base.text, "generator": base.generator,
                                "sources": base.sources});
    }
    Ok(answer)
}

impl Kernel {
    /// Every page there should be, from one look at the store.
    fn pages(&self) -> Result<Rendered, Fail> {
        self.store.read(|tx| {
            let (_, scope) = owner_scope(tx)?;
            let space = personal_space(&scope)?;
            Ok(render(tx, &scope, space)?)
        })
    }

    /// `projection.build`. It takes no key: doing it again is harmless, and
    /// an edit already kept is not kept twice.
    pub(super) fn build_projection(&self, req: &Request) -> Result<Applied, Fail> {
        let _: api::NoParams = params(req)?;
        no_client_key(req, "can always be repeated")?;
        // pages of a state that is in doubt would look like the truth
        if let Some(reason) = self.quarantined() {
            return Err(quarantine(&reason));
        }
        let _work = self.projection.work();
        let mut crashed: Option<Crashed> = None;
        let done = self.pages().and_then(|rendered| {
            let mut keep = |edit: &Edit<'_>| match self.keep_edit(edit) {
                Ok(()) => Ok(()),
                Err(Fail::Api(e)) => Err(e.message),
                Err(Fail::Crashed(c)) => {
                    crashed = Some(c);
                    Err("stopped while keeping it".into())
                }
            };
            let report =
                self.projection
                    .folder
                    .build(&rendered.pages, &mut keep, &mut |_, _| Ok(()))?;
            Ok((report, rendered.withheld))
        });
        if let Some(c) = crashed {
            return Err(c.into());
        }
        self.projection.record_build(self.store.now(), &done);
        let (r, withheld) = done?;
        Ok(read_only(json!({
            "folder": self.projection.folder.pages(),
            "written": r.written, "unchanged": r.unchanged, "removed": r.removed,
            "edits_kept": r.kept, "blocked": blocked(&r.blocked), "unknown": some(&r.unknown),
            "history_lost": r.history_lost, "withheld_as_secret": withheld,
        })))
    }

    /// `projection.status`: what a build would find.
    pub(super) fn projection_status(&self, req: &Request) -> Result<Applied, Fail> {
        let _: api::NoParams = params(req)?;
        no_client_key(req, "changes nothing")?;
        let _work = self.projection.work();
        let rendered = self.pages()?;
        let s = self.projection.folder.status(&rendered.pages)?;
        let kept = self.store.read(edits)?.len();
        Ok(read_only(json!({
            "folder": self.projection.folder.pages(), "built": s.built,
            "current": s.current, "outdated": s.outdated, "edited": some(&s.edited),
            "blocked": blocked(&s.blocked), "unknown": some(&s.unknown),
            "history_lost": s.history_lost, "withheld_as_secret": rendered.withheld,
            "kept_edits": kept,
        })))
    }

    /// The edit of a page that `unit` holds, if it does.
    pub(super) fn kept_in(
        &self,
        unit: DeletionUnitId,
        content: &ContentStore,
    ) -> Result<Option<Kept>, Fail> {
        self.store.read(|tx| {
            let all = edits(tx)?;
            let Some(edit) = all.iter().find(|e| e.value.deletion_unit_id == unit) else {
                return Ok(None);
            };
            // one that cannot be read can still be forgotten
            let texts = texts(tx, content, &edit.value).unwrap_or_default();
            Ok(Some(Kept {
                page: edit.value.page,
                place: texts.map(|(text, kept)| (kept.path, text)),
            }))
        })
    }

    /// Before a forget, so that one that is cut short leaves no page behind
    /// that nobody can recognize any more.
    pub(super) fn forget_page_first(&self, kept: &Kept) {
        if self.quarantined().is_none() {
            let _work = self.projection.work();
            // a failure is found again, and told, after the forget
            let _ = self.projection.forget_page(kept);
        }
    }

    /// After a forget: takes the edit's words out of the generated pages.
    /// Whether they may still be there.
    pub(super) fn forget_page(&self, kept: &Kept) -> bool {
        // under quarantine nothing is touched, and nothing is promised
        self.quarantined().is_some() || self.projection.forget(self.store.now(), kept)
    }

    /// Keeps an edit of a page and reads it back, unless the same edit is
    /// kept already: a build that was stopped after keeping it finds the page
    /// as it was.
    fn keep_edit(&self, edit: &Edit<'_>) -> Result<(), Fail> {
        let content = self.content.for_write(true)?;
        let is_it = |text: &str, kept: &KeptBase| {
            text == edit.text && kept.path == edit.path && kept.base == *edit.base
        };
        let known = self.store.read(|tx| {
            for e in edits(tx)? {
                if e.value.page != edit.base.record {
                    continue;
                }
                if let Some((text, base)) = texts(tx, content, &e.value)?
                    && is_it(&text, &base)
                {
                    return Ok::<_, Fail>(true);
                }
            }
            Ok(false)
        })?;
        if known {
            return Ok(());
        }
        let base = KeptBase {
            path: edit.path.into(),
            base: edit.base.clone(),
        };
        let keep = Keep {
            id: ProjectionEditId::generate(self.ids.as_ref()).map_err(id_failure)?,
            page: edit.base.record,
            text: edit.text.into(),
            base: serde_json::to_string(&base)
                .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?,
            // nobody has classified what the owner wrote
            privacy: edit.base.privacy_class.combine(PrivacyClass::UNCLASSIFIED),
        };
        let key = super::key(&format!("projection-{}", keep.id))?;
        let request = Request::new(
            api::PROJECTION_BUILD,
            json!({"projection_edit_id": keep.id}),
        );
        self.consequential(
            &request,
            &key,
            Asked::Projection(content, &keep),
            |tx, now| self.plan_keep(tx, now, &key, content, &keep),
        )?;
        let read_back = self.store.read(|tx| {
            let kept = SqliteRepository::<ProjectionEdit>::new().get(tx, keep.id)?;
            match kept {
                Some(kept) => texts(tx, content, &kept.value),
                None => Ok(None),
            }
        })?;
        match read_back {
            Some((text, base)) if is_it(&text, &base) => Ok(()),
            _ => Err(ApiError::new(
                ErrorCode::StorageFailure,
                "it does not read back as it was kept",
            )
            .into()),
        }
    }

    fn plan_keep(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        content: &ContentStore,
        w: &Keep,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let w = &super::plant::changed_projection(w);
        let (owner, scope) = owner_scope(tx)?;
        let ids = self.ids.as_ref();
        let new = NewContent {
            space_id: personal_space(&scope)?,
            deletion_unit_id: DeletionUnitId::generate(ids).map_err(id_failure)?,
            created_by: owner,
            privacy_class: w.privacy,
        };
        let edited = content.put(tx, ids, now, &new, w.text.as_bytes())?;
        let base = content.put(tx, ids, now, &new, w.base.as_bytes())?;
        let edit = ProjectionEdit {
            id: w.id,
            space_id: new.space_id,
            page: w.page,
            edited: edited.content_id,
            base: base.content_id,
            privacy_class: w.privacy,
            deletion_unit_id: new.deletion_unit_id,
        };
        SqliteRepository::new().insert(tx, &edit, now)?;
        let mut e = self.new_event("projection.edit_kept", owner, key)?;
        about(
            &mut e,
            vec![edit.id.into(), edit.deletion_unit_id.into()],
            edit.page.into_iter().collect(),
            vec![edit.id.into(), edit.edited.into(), edit.base.into()],
        );
        e.metadata.insert("space_id".into(), json!(edit.space_id));
        e.metadata
            .insert("privacy_class".into(), json!(edit.privacy_class));
        Ok(Planned {
            result: json!({"projection_edit_id": edit.id,
                           "deletion_unit_id": edit.deletion_unit_id, "event_id": e.event_id}),
            events: vec![e],
        })
    }
}
