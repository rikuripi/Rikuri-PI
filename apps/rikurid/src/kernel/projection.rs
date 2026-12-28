//! The Markdown projection in the kernel (Stage Plan S01.08): writing the
//! pages, keeping the owner's edits of them, taking what is forgotten out of
//! the folder, and the projection's health.
//!
//! The pages and how they are replaced are `rikuri-projection`'s. This module
//! gives it canonical records, and keeps each edit it finds: a transaction
//! of its own through the path every write takes, read back before the page
//! may be replaced. The daemon writes in its own home only (ADR 0021 §5).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode, Request};
use rikuri_content::{ContentError, ContentStore, NewContent};
use rikuri_domain::{
    AnyId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, ProjectionEditId, SourceId, Timestamp,
};
use rikuri_knowledge::{self as knowledge, SpaceScope};
use rikuri_ledger::IdempotencyKey;
use rikuri_projection::{Base, Blocked, Edit, Folder, ProjectionError, Rendered, Report, render};
use rikuri_sources::{self as sources, Reader};
use rikuri_storage::{Repository, SqliteRepository, Tx, Versioned};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::knowledge::{MAX_LISTED, about, listed, not_found, owner_scope, page, personal_space};
use super::{
    Applied, Asked, Fail, Kernel, Planned, id_failure, no_client_key, owner, params, quarantine,
    read_only,
};
use crate::crash::Crashed;
use crate::entities::ProjectionEdit;
use crate::health::{ComponentHealth, HealthState};

impl From<ProjectionError> for Fail {
    fn from(e: ProjectionError) -> Fail {
        match e {
            ProjectionError::Knowledge(e) => e.into(),
            ProjectionError::Sources(e) => e.into(),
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

/// Why the folder may still hold something forgotten.
const CHANGED: &str = "a page was changed before what it was about was forgotten, or was copied; \
                       building the pages names it, to delete or to move away";

/// How health begins after a forget that did not reach everything.
const STILL_THERE: &str = "the folder may still hold something forgotten";

/// What a deletion unit about to be forgotten has in the folder.
pub(super) struct Held {
    /// What goes with its page: the chat or note it is, or a concept, a claim
    /// and all that is forgotten with it.
    gone: BTreeSet<AnyId>,
    /// The kept edit it is, or those of the pages that go.
    edits: Vec<Kept>,
}

impl Held {
    pub(super) fn units(&self) -> impl Iterator<Item = DeletionUnitId> {
        self.edits.iter().map(|kept| kept.unit)
    }
}

/// What the folder may still hold after a forget.
#[derive(Default)]
pub(super) struct Rest {
    pub(super) may_hold: bool,
    /// The files, where that is known.
    pub(super) files: Vec<String>,
}

/// A kept edit that is to be forgotten.
struct Kept {
    unit: DeletionUnitId,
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

    /// At a start: finishes taking out what was forgotten, and clears the
    /// pages moved aside, which may hold a kept edit.
    fn clear(&self, at: Timestamp, gone: Result<BTreeSet<AnyId>, Fail>) {
        let _work = self.work();
        match gone {
            Ok(gone) => {
                self.take_out(at, &gone);
            }
            Err(_) => {
                let why = format!("{STILL_THERE}: what was forgotten could not be read");
                self.record(at, HealthState::Degraded, why, 0);
            }
        }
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
        let done = self
            .forget_page(kept)
            .and_then(|()| self.folder.clear())
            .and_then(|()| {
                let place = kept.place.as_ref();
                let place = place.map(|(path, text)| (path.as_str(), text.as_str()));
                self.folder.may_hold(kept.page, place)
            });
        let why = "a file there was changed since, or is not Rikuri's; look at it, then forget \
                   the edit again";
        self.record_forget(at, done.as_ref().copied(), why);
        done.unwrap_or(true)
    }

    /// Takes the pages of forgotten chats and notes out of the folder. What
    /// the owner changed stays there.
    fn take_out(&self, at: Timestamp, gone: &BTreeSet<AnyId>) -> Rest {
        let done = self.folder.forget_records(gone, &mut |_, _| Ok(()));
        let held = done.as_ref().map(|files| !files.is_empty());
        self.record_forget(at, held, CHANGED);
        Rest {
            may_hold: !matches!(held, Ok(false)),
            files: done.unwrap_or_default(),
        }
    }

    /// Says how a forget went: whether the folder may still hold the words,
    /// and `why`.
    fn record_forget(&self, at: Timestamp, held: Result<bool, &ProjectionError>, why: &str) {
        let why = match held {
            Ok(false) => {
                // what an earlier try said is over
                if self.health().detail.starts_with(STILL_THERE) {
                    let done = "what was forgotten is gone from the folder";
                    self.record(at, HealthState::Healthy, done.into(), 0);
                }
                return;
            }
            Ok(true) => why.to_owned(),
            Err(e) => format!("{}; forget it again to try again", cause(e)),
        };
        self.record(
            at,
            HealthState::Degraded,
            format!("{STILL_THERE}: {why}"),
            0,
        );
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
        ProjectionError::Sources(e) => e.to_string(),
    }
}

/// Up to [`MAX_LISTED`] of `all`, and how many there are.
pub(super) fn some<T: Serialize>(all: &[T]) -> Value {
    let limit = usize::try_from(MAX_LISTED).unwrap_or(usize::MAX);
    json!({"count": all.len(), "first": &all[..all.len().min(limit)]})
}

/// Moves the files that may hold something forgotten from the unknown ones to
/// those that need the owner.
fn name_forgotten(mut left: Vec<String>, unknown: &mut Vec<String>, blocked: &mut Vec<Blocked>) {
    left.sort();
    left.dedup();
    left.retain(|path| blocked.iter().all(|b| b.path != *path));
    // a folder of the owner's is unknown as a whole
    unknown.retain(|path| !left.contains(path));
    blocked.extend(left.into_iter().map(|path| Blocked {
        path,
        reason: FORGOTTEN.into(),
    }));
}

fn blocked(all: &[Blocked]) -> Value {
    some(all)
}

/// The owner's kept edits. The registry they are in holds everybody's.
fn edits(tx: &Tx<'_>) -> Result<Vec<Versioned<ProjectionEdit>>, Fail> {
    let (_, scope) = owner_scope(tx)?;
    let mut all = SqliteRepository::<ProjectionEdit>::new().list(tx, u32::MAX)?;
    all.retain(|e| scope.contains(e.value.space_id));
    Ok(all)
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

/// The kept edits, not forgotten yet, of the page of the chat or note that
/// `unit` holds.
pub(super) fn edits_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    unit: DeletionUnitId,
) -> Result<Vec<DeletionUnitId>, Fail> {
    match sources::source_of_unit(tx, scope, unit)? {
        Some(source) => edits_about(tx, &BTreeSet::from([source.id.into()])),
        None => Ok(vec![]),
    }
}

/// The kept edits, not forgotten yet, of the pages about these records.
pub(super) fn edits_about(
    tx: &Tx<'_>,
    records: &BTreeSet<AnyId>,
) -> Result<Vec<DeletionUnitId>, Fail> {
    let mut units = vec![];
    for edit in edits(tx)? {
        let its = edit.value.deletion_unit_id;
        if edit.value.page.is_some_and(|p| records.contains(&p)) && is_live(tx, its)? {
            units.push(its);
        }
    }
    Ok(units)
}

fn is_live(tx: &Tx<'_>, unit: DeletionUnitId) -> Result<bool, Fail> {
    Ok(rikuri_content::unit(tx, unit)?.is_some_and(|u| u.forgotten_at.is_none()))
}

/// The kept edits of other pages that had words of these records on them, as
/// a list shows them. They are the owner's words about something else too, so
/// they stay until the owner forgets them.
pub(super) fn edits_naming(
    tx: &Tx<'_>,
    content: &ContentStore,
    records: &BTreeSet<AnyId>,
) -> Result<Vec<Value>, Fail> {
    let mut found = vec![];
    for edit in edits(tx)? {
        // one that cannot be read shows nothing
        let texts = texts(tx, content, &edit.value).unwrap_or_default();
        if let Some((_, kept)) = texts
            && kept.base.sources.iter().any(|s| records.contains(s))
        {
            found.push(shown(&edit, Some(&kept)));
        }
    }
    Ok(found)
}

/// The pages of `gone`, with every kept edit of them and the one that `unit`
/// is.
fn held(
    tx: &Tx<'_>,
    content: &ContentStore,
    gone: BTreeSet<AnyId>,
    unit: Option<DeletionUnitId>,
) -> Result<Held, Fail> {
    let mut held = vec![];
    for edit in edits(tx)? {
        let edit = edit.value;
        let page_goes = edit.page.is_some_and(|p| gone.contains(&p));
        if Some(edit.deletion_unit_id) != unit && !page_goes {
            continue;
        }
        // one that cannot be read can still be forgotten
        let texts = texts(tx, content, &edit).unwrap_or_default();
        held.push(Kept {
            unit: edit.deletion_unit_id,
            page: edit.page,
            place: texts.map(|(text, kept)| (kept.path, text)),
        });
    }
    Ok(Held { gone, edits: held })
}

/// The chats and notes of the scope that were forgotten, and every concept and
/// claim that was: an ID that is not the owner's is in none of their pages.
fn forgotten(tx: &Tx<'_>, scope: &SpaceScope) -> Result<BTreeSet<AnyId>, Fail> {
    let all = sources::list_sources(tx, scope, None, u32::MAX)?;
    let gone = all.iter().filter(|s| s.forgotten_at.is_some());
    let mut gone: BTreeSet<AnyId> = gone.map(|s| s.id.into()).collect();
    for e in rikuri_ledger::of_types(tx, &super::forget::EVENTS)? {
        gone.extend(e.subject_ids);
    }
    Ok(gone)
}

const FORGOTTEN: &str = "it was changed or copied before what it was about was forgotten, and may \
                         still have the words; delete it or move it away";

impl Kernel {
    /// Every page there should be, and the records whose pages should not,
    /// from one look at the store.
    fn pages(&self) -> Result<(Rendered, BTreeSet<AnyId>), Fail> {
        let content = self.content.get()?;
        self.store.read(|tx| {
            let (_, scope) = owner_scope(tx)?;
            let space = personal_space(&scope)?;
            let reader = Reader {
                tx,
                scope: &scope,
                content,
            };
            Ok((render(&reader, space)?, forgotten(tx, &scope)?))
        })
    }

    /// At a start: leaves nothing forgotten, and no kept edit, in the folder.
    pub(super) fn clear_projection(&self) {
        if self.quarantined().is_some() {
            return;
        }
        let gone = self.store.read(|tx| match owner(tx)? {
            Some(_) => forgotten(tx, &owner_scope(tx)?.1),
            None => Ok(BTreeSet::new()),
        });
        let gone_now = gone.as_ref().map(BTreeSet::clone).unwrap_or_default();
        self.projection.clear(self.store.now(), gone);
        // a page beside a forgotten one still names it, if a stop came
        // before the pages were written again
        let showing = self.projection.folder.showing(&gone_now);
        if !showing.is_ok_and(|files| files.is_empty()) {
            // what failed is in the projection's health
            let _ = self.rewrite_pages(&gone_now);
        }
    }

    /// After a forget of concepts and claims: takes their pages out of the
    /// folder, and writes those anew that named them. What the owner changed
    /// on such a page is kept as at any build. What may still be there.
    pub(super) fn rewrite_pages(&self, gone: &BTreeSet<AnyId>) -> Result<Rest, Crashed> {
        if self.quarantined().is_some() {
            return Ok(Rest {
                may_hold: true,
                files: vec![],
            });
        }
        let _work = self.projection.work();
        let (at, folder) = (self.store.now(), &self.projection.folder);
        // first: afterwards nothing says which pages these were
        let built = match folder.showing(gone) {
            Ok(files) if files.is_empty() => Ok(()),
            Ok(_) => {
                let done = self.write_pages()?;
                self.projection.record_build(at, &done);
                done.map(|_| ())
            }
            Err(e) => Err(e.into()),
        };
        // whether or not that worked
        let left = folder
            .forget_records(gone, &mut |_, _| Ok(()))
            .and_then(|mut left| {
                folder.clear()?;
                left.extend(folder.showing(gone)?);
                left.sort();
                left.dedup();
                Ok(left)
            });
        let held = left.as_ref().map(|files| !files.is_empty());
        self.projection.record_forget(at, held, CHANGED);
        Ok(Rest {
            may_hold: built.is_err() || !matches!(held, Ok(false)),
            files: left.unwrap_or_default(),
        })
    }

    /// Writes the pages as they should be. The caller holds the folder.
    fn write_pages(&self) -> Result<Result<(Report, usize), Fail>, Crashed> {
        let mut crashed: Option<Crashed> = None;
        let done = self.pages().and_then(|(rendered, gone)| {
            let folder = &self.projection.folder;
            // first, so that nothing forgotten is taken for an edit to keep
            let mut left = folder.forget_records(&gone, &mut |_, _| Ok(()))?;
            let mut keep = |edit: &Edit<'_>| match self.keep_edit(edit) {
                Ok(()) => Ok(()),
                Err(Fail::Api(e)) => Err(e.message),
                Err(Fail::Crashed(c)) => {
                    crashed = Some(c);
                    Err("stopped while keeping it".into())
                }
            };
            let mut report = folder.build(&rendered.pages, &mut keep, &mut |_, _| Ok(()))?;
            // the page moved aside for one that no longer names what is gone
            if !folder.showing(&gone)?.is_empty() {
                folder.clear()?;
            }
            left.retain(|path| report.unknown.contains(path));
            left.extend(folder.left(&gone)?);
            name_forgotten(left, &mut report.unknown, &mut report.blocked);
            Ok((report, rendered.withheld))
        });
        match crashed {
            Some(c) => Err(c),
            None => Ok(done),
        }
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
        let done = self.write_pages()?;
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
        let (rendered, gone) = self.pages()?;
        let mut s = self.projection.folder.status(&rendered.pages)?;
        let left = self.projection.folder.left(&gone)?;
        name_forgotten(left, &mut s.unknown, &mut s.blocked);
        let kept = self.store.read(edits)?.len();
        Ok(read_only(json!({
            "folder": self.projection.folder.pages(), "built": s.built,
            "current": s.current, "outdated": s.outdated, "edited": some(&s.edited),
            "blocked": blocked(&s.blocked), "unknown": some(&s.unknown),
            "history_lost": s.history_lost, "withheld_as_secret": rendered.withheld,
            "kept_edits": kept,
        })))
    }

    /// What `unit` has in the folder.
    pub(super) fn held_in(
        &self,
        unit: DeletionUnitId,
        content: &ContentStore,
    ) -> Result<Held, Fail> {
        self.store.read(|tx| {
            let source = match owner(tx)? {
                Some(_) => sources::source_of_unit(tx, &owner_scope(tx)?.1, unit)?,
                None => None,
            };
            let gone = source.into_iter().map(|s| s.id.into()).collect();
            held(tx, content, gone, Some(unit))
        })
    }

    /// What these records have in the folder.
    pub(super) fn held_about(
        &self,
        gone: BTreeSet<AnyId>,
        content: &ContentStore,
    ) -> Result<Held, Fail> {
        self.store.read(|tx| held(tx, content, gone, None))
    }

    /// Before a forget, so that one that is cut short leaves no page behind
    /// that nobody can recognize any more.
    pub(super) fn forget_pages_first(&self, held: &Held) {
        if self.quarantined().is_none() && !held.edits.is_empty() {
            let _work = self.projection.work();
            for kept in &held.edits {
                // a failure is found again, and told, after the forget
                let _ = self.projection.forget_page(kept);
            }
        }
    }

    /// After a forget: takes the words out of the generated pages. What may
    /// still be there.
    pub(super) fn forget_pages(&self, held: &Held) -> Rest {
        // under quarantine nothing is touched, and nothing is promised
        if self.quarantined().is_some() {
            return Rest {
                may_hold: true,
                files: vec![],
            };
        }
        let _work = self.projection.work();
        let at = self.store.now();
        match held.gone.is_empty() {
            false => self.projection.take_out(at, &held.gone),
            true => {
                let mut rest = Rest::default();
                for kept in &held.edits {
                    rest.may_hold |= self.projection.forget(at, kept);
                }
                rest
            }
        }
    }

    /// Keeps an edit of a page and reads it back, unless the same edit is
    /// kept already: a build that was stopped after keeping it finds the page
    /// as it was.
    pub(super) fn keep_edit(&self, edit: &Edit<'_>) -> Result<(), Fail> {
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
        // the forget may have come after the build looked
        let is_gone = match w.page {
            None => false,
            Some(page) => {
                if let Ok(id) = page.downcast::<SourceId>() {
                    sources::get_source(tx, &scope, id)?.forgotten_at.is_some()
                } else if let Ok(id) = page.downcast::<ConceptId>() {
                    knowledge::get_concept(tx, &scope, id)?.is_none()
                } else if let Ok(id) = page.downcast::<ClaimId>() {
                    knowledge::get_claim(tx, &scope, id)?.is_none()
                } else {
                    false
                }
            }
        };
        if is_gone {
            return Err(ApiError::new(
                ErrorCode::InvalidState,
                "what the page was about was forgotten",
            )
            .into());
        }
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
