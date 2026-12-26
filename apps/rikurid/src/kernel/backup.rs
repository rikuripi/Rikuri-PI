//! Backups in the kernel (Stage Plan S01.10, ADR 0014): telling every known
//! backup folder what was forgotten, making a backup, and health.
//!
//! No command of the socket names a folder: the owner does, with `rikurid
//! backup` (`crate::backups`), and the daemon then writes only the record
//! there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rikuri_api::{Request, command};
use rikuri_backup::{
    Backup, BackupError, BackupFolder, Forgotten, KnownFolder, NewBackup, Origin, OtherFolder,
    PART_BYTES, Step,
};
use rikuri_content::{BackupKey, ContentError, ContentStore};
use rikuri_domain::{BackupFolderId, BackupId, ContentId, DeletionUnitId, Timestamp};
use rikuri_storage::Tx;
use serde_json::{Value, json};

use super::{Fail, Kernel, migrations};
use crate::health::{ComponentHealth, HealthState};

const DAY_CHARS: usize = "2026-12-25".len();

/// Why a connected folder is not told.
const NOT_RECOGNISED: &str = "it may be connected there, or only a copy of it: it was copied or \
    changed, or not used since a restore. If it is the one, stop rikurid and run rikurid backup \
    --same FOLDER";
const ANOTHER: &str = "another backup folder is connected there";

/// What the owner says a folder is that this home does not recognise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Nothing,
    /// The folder whose name its record has.
    Same,
    /// A copy, to be a folder of its own.
    Copy,
}

/// Why the folders could not be told, from the last time it was tried.
pub(super) struct Service {
    failed: Mutex<Vec<(BackupFolderId, String)>>,
    health: Mutex<ComponentHealth>,
}

impl Default for Service {
    fn default() -> Service {
        Service {
            failed: Mutex::new(vec![]),
            health: Mutex::new(ComponentHealth::new("backup")),
        }
    }
}

/// What the store says about backups.
pub(super) struct Checked {
    folders: Vec<KnownFolder>,
    behind: Vec<KnownFolder>,
    origin: Option<Origin>,
    still_here: usize,
}

/// A finished backup.
pub(crate) struct Saved {
    pub(crate) dir: PathBuf,
    pub(crate) texts: usize,
    /// Where the folder's damaged record was moved.
    pub(crate) damaged_record: Option<PathBuf>,
    /// The folder had backups and no usable record.
    pub(crate) begun_again: bool,
    /// It is a new folder without a list to know it by, where these were.
    pub(crate) used_there: Vec<KnownFolder>,
}

/// What this home knows of what was forgotten, and what it cannot know.
struct Knowledge {
    folders: Vec<KnownFolder>,
    units: BTreeSet<DeletionUnitId>,
    gap: Option<BackupId>,
    unheard: BTreeSet<(Timestamp, Timestamp)>,
}

impl Knowledge {
    fn read(tx: &Tx<'_>, content: &ContentStore) -> Result<Knowledge, BackupError> {
        Ok(Knowledge {
            folders: rikuri_backup::folders(tx)?,
            units: known(tx, content)?,
            gap: rikuri_backup::origin(tx)?.and_then(|o| o.gap),
            unheard: rikuri_backup::unheard(tx)?,
        })
    }

    /// The record of the folder `id`, with all of it.
    fn record(&self, id: BackupFolderId, as_of: Timestamp) -> Forgotten {
        // told as they were before: one that is told now says so next time
        let other = |f: &KnownFolder| OtherFolder {
            id: f.id,
            path: f.path.clone(),
            told: f.told,
        };
        let others = self.folders.iter().filter(|f| f.id != id);
        Forgotten {
            folder: id,
            as_of,
            units: self.units.clone(),
            gap: self.gap,
            unheard: self.unheard.clone(),
            others: others.map(other).collect(),
        }
    }
}

/// Whether what is connected where `f` belongs, with this record, is `f` as
/// this home left it. If the home cannot tell, it is not: asking once too
/// often is better than a folder that is never told.
fn is_it(f: &KnownFolder, record: &Forgotten, there: &BackupFolder<'_>) -> bool {
    record.folder == f.id && f.mark.is_some() && f.mark == there.mark().ok()
}

/// Every unit this home knows to be forgotten.
fn known(tx: &Tx<'_>, content: &ContentStore) -> Result<BTreeSet<DeletionUnitId>, BackupError> {
    let mut all = rikuri_backup::forgotten_elsewhere(tx)?;
    all.extend(content.forgotten(tx)?);
    Ok(all)
}

/// The folders whose record may not list all that is known.
fn behind(tx: &Tx<'_>, content: &ContentStore) -> Result<Vec<KnownFolder>, BackupError> {
    let mut folders = rikuri_backup::folders(tx)?;
    if folders.is_empty() {
        return Ok(folders);
    }
    let known = known(tx, content)?.len() as u64;
    folders.retain(|f| f.told < known);
    Ok(folders)
}

/// What is known to be forgotten elsewhere, and was not here.
struct StillHere {
    texts: Vec<DeletionUnitId>,
    /// The units of concepts, claims and relations.
    rows: BTreeSet<DeletionUnitId>,
}

fn still_here(tx: &Tx<'_>) -> Result<StillHere, BackupError> {
    let mut texts = vec![];
    let mut unknown = BTreeSet::new();
    for unit in rikuri_backup::forgotten_elsewhere(tx)? {
        match rikuri_content::unit(tx, unit)? {
            Some(u) if u.forgotten_at.is_none() => texts.push(unit),
            Some(_) => {}
            None => {
                unknown.insert(unit);
            }
        }
    }
    let rows = match crate::candidate::scope(tx)? {
        // it reads every row, so not without need
        Some(scope) if !unknown.is_empty() => rikuri_knowledge::units_here(tx, &scope, &unknown)
            .map_err(crate::candidate::knowledge_failure)?,
        _ => BTreeSet::new(),
    };
    Ok(StillHere { texts, rows })
}

impl Kernel {
    /// Writes what was forgotten to the record of every known backup folder
    /// that can be reached. Runs after each forget and at each start, so a
    /// folder that was not connected is told later; until then health and
    /// the forget's answer name it. What a folder knows to be forgotten and
    /// this home still has (it was restored without a record, or another home
    /// with its key forgot it) is forgotten here too. Does nothing under
    /// quarantine.
    pub(super) fn tell_backups(&self) {
        let Ok(content) = self.content.get() else {
            return;
        };
        if self.quarantined().is_some() {
            return;
        }
        let failed = self
            .tell(content, &content.backup_key(), &|| Ok(()))
            .unwrap_or_else(|e| {
                let why = e.to_string();
                let all = self.store.read(rikuri_backup::folders).unwrap_or_default();
                all.into_iter().map(|f| (f.id, why.clone())).collect()
            });
        // health counts what could not be forgotten
        let _ = self.forget_again(&|| Ok(()));
        if let Ok(mut last) = self.backup.failed.lock() {
            *last = failed;
        }
    }

    /// Joins the records of all reachable folders with what this home knows,
    /// and writes the result to each. The folders that failed, with why.
    fn tell(
        &self,
        content: &ContentStore,
        key: &BackupKey,
        step: Step<'_>,
    ) -> Result<Vec<(BackupFolderId, String)>, BackupError> {
        let folders = self.store.read(rikuri_backup::folders)?;
        let (mut reached, mut failed, mut heard) = (vec![], vec![], vec![]);
        for f in folders {
            // without its record it is not the folder, only a place where it
            // is usually connected
            let there = BackupFolder::new(Path::new(&f.path), key, step);
            match there.record() {
                Ok(record) => {
                    if is_it(&f, &record, &there) {
                        reached.push(f);
                    } else {
                        let same = record.folder == f.id;
                        let why = if same { NOT_RECOGNISED } else { ANOTHER };
                        failed.push((f.id, why.into()));
                    }
                    // whichever it is, what it lists was forgotten
                    heard.push(record);
                }
                Err(e) => failed.push((f.id, e.to_string())),
            }
        }
        let known = self.store.write(|tx| {
            for record in &heard {
                rikuri_backup::remember_forgotten(tx, &record.units)?;
                rikuri_backup::remember_unheard(tx, &record.unheard)?;
            }
            Knowledge::read(tx, content)
        })?;
        let told = known.units.len() as u64;
        for f in reached {
            let there = BackupFolder::new(Path::new(&f.path), key, step);
            let write = || {
                there.write_record(&known.record(f.id, self.store.now()))?;
                let mark = there.mark()?;
                // stopped here, the home does not know the folder again and asks
                step().map_err(|source| BackupError::Io {
                    path: f.path.clone(),
                    source,
                })?;
                self.store
                    .write(|tx| rikuri_backup::set_told(tx, f.id, told, mark))
            };
            if let Err(e) = write() {
                failed.push((f.id, e.to_string()));
            }
        }
        Ok(failed)
    }

    /// Adds to a forget's answer the folders whose backups can still bring it
    /// back, because their record could not be written.
    pub(super) fn with_backups_behind(&self, mut result: Value) -> Value {
        let Ok(content) = self.content.get() else {
            return result;
        };
        match self.store.read(|tx| behind(tx, content)) {
            Ok(folders) if folders.is_empty() => {}
            Ok(folders) => {
                result["backups_behind"] = folders.into_iter().map(|f| f.path).collect();
            }
            Err(_) => result["backups_behind"] = json!("not known"),
        }
        result
    }

    /// Makes a backup in `folder`, which the home knows from then on.
    pub(crate) fn save_backup(
        &self,
        folder: &Path,
        said: Said,
        step: Step<'_>,
    ) -> Result<Saved, BackupError> {
        let path = folder.to_str().ok_or_else(|| BackupError::Name {
            path: folder.display().to_string(),
        })?;
        let content = self.content.get().map_err(|_| self.no_content())?;
        let key = content.backup_key();
        let at = self.store.now();
        let backups = BackupFolder::new(folder, &key, step);
        // what the backups and the record there know, this home must know too
        let mut heard = backups.heard()?;
        let found = match backups.record() {
            Ok(record) => Some(record),
            Err(BackupError::Missing { .. } | BackupError::Damaged { .. }) => None,
            Err(e) => return Err(e),
        };
        let knows = self.store.write(|tx| {
            if let Some(record) = &found {
                heard.units.extend(&record.units);
                rikuri_backup::remember_unheard(tx, &record.unheard)?;
            }
            rikuri_backup::remember_forgotten(tx, &heard.units)?;
            Knowledge::read(tx, content)
        })?;
        // It is a folder this home knows only where, and as, this home left
        // it. Anything else may be a copy, and then the other one has still
        // to be told: only the owner can say.
        let before = |id| knows.folders.iter().find(|f| f.id == id);
        let id = match (&found, said) {
            (None, Said::Same) => {
                return Err(BackupError::Missing {
                    path: format!("the list in {path}, which would say which folder it is,"),
                });
            }
            (None, _) | (Some(_), Said::Copy) => None,
            (Some(record), _) => {
                if let Some(f) = before(record.folder)
                    && (f.path != path || !is_it(f, record, &backups))
                {
                    self.same_folder(f, &knows.folders, (path, record), said, &backups)?;
                }
                Some(record.folder)
            }
        };
        let used_there = if found.is_none() {
            let there = knows.folders.iter().filter(|f| f.path == path);
            there.cloned().collect()
        } else {
            vec![]
        };
        let begun_again = found.is_none() && !backups.backups()?.is_empty();
        let mut damaged_record = None;
        let id = match id {
            Some(id) => id,
            None => {
                let new =
                    BackupFolderId::generate(self.ids.as_ref()).map_err(ContentError::from)?;
                damaged_record = backups.begin_record(&knows.record(new, at))?;
                new
            }
        };
        // before the backup: a forget must reach the folder also if this is
        // cut short
        if before(id).is_none() {
            let new = KnownFolder {
                id,
                path: path.to_owned(),
                told: 0,
                saved_at: None,
                mark: Some(backups.mark()?),
            };
            self.store
                .write(|tx| rikuri_backup::know_folder(tx, &new))?;
        }
        self.tell(content, &key, step)?;
        self.forget_again(step)
            .map_err(|_| BackupError::StillHere { path: path.into() })?;
        let units = self.store.read(|tx| known(tx, content))?;
        if backups.record()?.units != units {
            return Err(BackupError::Damaged {
                path: path.to_owned(),
                reason: "its record of what was forgotten could not be brought up to date",
            });
        }
        // a restore reads everything too, and refuses what it cannot read
        self.read_everything()?;
        let (live, schema) = self.store.read(|tx| {
            let mut schema = BTreeMap::new();
            let names = migrations().iter().map(|m| m.component);
            for name in std::iter::once("storage").chain(names) {
                schema.insert(name.to_owned(), tx.schema_version(name)?.unwrap_or(0));
            }
            Ok::<_, BackupError>((content.live(tx)?, schema))
        })?;
        let database = self.store.snapshot()?;
        let mut read = |id: ContentId| {
            self.store
                .read(|tx| content.sealed_file(tx, id))
                .map_err(BackupError::from)
        };
        let dir = backups.save(&mut NewBackup {
            id: BackupId::generate(self.ids.as_ref()).map_err(ContentError::from)?,
            at,
            day: &rikuri_projection::time(at)[..DAY_CHARS],
            schema,
            database: &database,
            content: &live,
            part_bytes: PART_BYTES,
            read: &mut read,
        })?;
        self.store
            .write(|tx| rikuri_backup::set_saved(tx, id, at))?;
        Ok(Saved {
            dir,
            texts: live.len(),
            damaged_record,
            begun_again,
            used_there,
        })
    }

    /// Takes what is connected at `path`, with this record, for the folder
    /// `f`, if the owner says that it is and `f` is at no place where one of
    /// the `known` folders was.
    fn same_folder(
        &self,
        f: &KnownFolder,
        known: &[KnownFolder],
        (path, record): (&str, &Forgotten),
        said: Said,
        here: &BackupFolder<'_>,
    ) -> Result<(), BackupError> {
        let mark = here.mark()?;
        let mut unread = None;
        for k in known {
            let there = here.at(Path::new(&k.path));
            if there.is(here) {
                continue;
            }
            match there.record() {
                // which of two is the copy may not be known, but that one of
                // them is
                Ok(r) if r.folder == f.id => {
                    return Err(BackupError::Twice {
                        other: k.path.clone(),
                    });
                }
                Ok(_) | Err(BackupError::Missing { .. }) => {}
                // something is there, and it may be `f`
                Err(e) => unread = Some((k.path.clone(), e.to_string())),
            }
        }
        if let Some((other, why)) = unread {
            return Err(BackupError::MaybeTwice { other, why });
        }
        if said != Said::Same {
            return Err(BackupError::NotRecognised {
                last: f.path.clone(),
            });
        }
        // its list may be an older one than this home last wrote
        let told = record.units.len() as u64;
        self.store
            .write(|tx| rikuri_backup::found_at(tx, f.id, path, told, mark))
    }

    /// Stops telling the folder with this ID, or the one last used at one of
    /// `paths`: one that is not connected there now, before one that is. If
    /// there are several, none; those it could be.
    pub(crate) fn drop_backups(
        &self,
        id: Option<BackupFolderId>,
        paths: &[&Path],
    ) -> Result<Vec<KnownFolder>, BackupError> {
        let content = self.content.get().map_err(|_| self.no_content())?;
        let key = content.backup_key();
        let mut found = self.store.read(rikuri_backup::folders)?;
        found.retain(|f| Some(f.id) == id || paths.contains(&Path::new(&f.path)));
        let away = |f: &KnownFolder| {
            let there = BackupFolder::new(Path::new(&f.path), &key, &|| Ok(()));
            there.record().map_or(true, |r| !is_it(f, &r, &there))
        };
        if found.iter().any(away) {
            found.retain(away);
        }
        if let [one] = found.as_slice() {
            self.store
                .write(|tx| rikuri_backup::drop_folder(tx, one.id))?;
        }
        Ok(found)
    }

    /// Whether a spare of the key was ever seen.
    pub(crate) fn has_spare_key(&self) -> bool {
        self.content.spare_seen()
    }

    /// Forgets everything known to be forgotten elsewhere that this home still
    /// holds, each by the same command as the owner's. How many there were.
    pub(crate) fn forget_again(&self, step: Step<'_>) -> Result<usize, String> {
        let content = self
            .content
            .get()
            .map_err(|_| self.no_content().to_string())?;
        let mut done = 0;
        let here = self.store.read(still_here).map_err(|e| e.to_string())?;
        for unit in here.texts {
            // asked again: forgetting a chat also forgets edits of its page
            let row = self
                .store
                .read(|tx| rikuri_content::unit(tx, unit))
                .map_err(|e| e.to_string())?;
            if row.is_none_or(|u| u.forgotten_at.is_some()) {
                continue;
            }
            step().map_err(|e| e.to_string())?;
            let forget = Request::new(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}))
                .with_idempotency_key(&format!("elsewhere-{unit}"));
            if let Some(e) = self.handle(&forget).error {
                return Err(e.message);
            }
            done += 1;
        }
        if !here.rows.is_empty() {
            step().map_err(|e| e.to_string())?;
            let rows = here.rows.len();
            self.forget_units(here.rows).map_err(|e| match e {
                Fail::Api(e) => e.message,
                Fail::Crashed(c) => format!("stopped at {}", c.point),
            })?;
            done += rows;
        }
        let waiting = self
            .store
            .read(|tx| content.pending_purge(tx))
            .map_err(|e| e.to_string())?;
        match waiting.first() {
            Some(unit) => Err(format!("{unit} could not be erased")),
            None => Ok(done),
        }
    }

    /// Puts the encrypted files of everything that should be readable in
    /// their place. How many there were.
    pub(crate) fn take_content(
        &self,
        backup: &Backup<'_>,
        step: Step<'_>,
    ) -> Result<usize, BackupError> {
        let content = self.content.get().map_err(|_| self.no_content())?;
        let mut wanted: BTreeSet<ContentId> = self
            .store
            .read(|tx| content.live(tx))?
            .into_iter()
            .collect();
        let items = wanted.len();
        backup.content(&mut |id, sealed| {
            if wanted.remove(&id) {
                step().map_err(|source| BackupError::Io {
                    path: id.to_string(),
                    source,
                })?;
                self.store.read(|tx| content.put_back(tx, id, sealed))?;
            }
            Ok(())
        })?;
        match wanted.first() {
            Some(id) => Err(BackupError::NotInBackup { id: *id }),
            None => Ok(items),
        }
    }

    /// Decrypts everything that should be readable, one after the other.
    pub(crate) fn read_everything(&self) -> Result<(), BackupError> {
        let content = self.content.get().map_err(|_| self.no_content())?;
        for id in self.store.read(|tx| content.live(tx))? {
            self.store.read(|tx| {
                let row = rikuri_content::item(tx, id)?
                    .ok_or(ContentError::NotFound { kind: "content" })?;
                let unreadable = |e: ContentError| BackupError::Unreadable {
                    id,
                    unit: row.deletion_unit_id,
                    why: e.to_string(),
                };
                content
                    .materialize(tx, row.space_id, id)
                    .map_err(unreadable)
            })?;
        }
        Ok(())
    }

    fn no_content(&self) -> BackupError {
        BackupError::Damaged {
            path: "stored content".into(),
            reason: "it is unavailable; `rikuri health` says why",
        }
    }

    /// What health needs to know, or why it cannot. Read in the consistency
    /// check's transaction: one of its own would succeed while others fail,
    /// and so hide a failing store.
    pub(super) fn check_backups(&self, tx: &Tx<'_>) -> Result<Checked, String> {
        let content = self
            .content
            .get()
            .map_err(|_| "stored content is unavailable, so no backup can be made".to_owned())?;
        let look = || {
            Ok::<_, BackupError>(Checked {
                folders: rikuri_backup::folders(tx)?,
                behind: behind(tx, content)?,
                origin: rikuri_backup::origin(tx)?,
                still_here: {
                    let here = still_here(tx)?;
                    here.texts.len() + here.rows.len()
                },
            })
        };
        look().map_err(|e| e.to_string())
    }

    /// The backup component's health: whether something forgotten can still
    /// come back from a backup, and when the last one was made.
    pub(super) fn record_backups(&self, at: Timestamp, checked: Result<Checked, String>) {
        let (state, detail, folders) = match checked {
            Err(why) => (HealthState::Degraded, why, 0),
            Ok(Checked {
                folders,
                behind,
                origin,
                still_here,
            }) => {
                let mut detail = match folders.iter().filter_map(|f| f.saved_at).max() {
                    Some(last) => format!("last backup {}", rikuri_projection::time(last)),
                    None => "no backup was ever made (rikurid backup FOLDER)".into(),
                };
                if let Some(o) = origin {
                    let from = rikuri_projection::time(o.restored_at);
                    detail.push_str(&format!("; restored from a backup on {from}"));
                    if o.gap.is_some() {
                        detail.push_str(
                            "; that restore, or one before it, had no trustworthy record of \
                             what was forgotten: something forgotten before it may be back",
                        );
                    }
                }
                let mut state = HealthState::Healthy;
                if let Some(first) = behind.first() {
                    state = HealthState::Degraded;
                    detail = format!(
                        "something forgotten could still come back from the backups in {} \
                         folder(s), first {} (last backup there: {}): {}. If it is not connected, connect it and restart rikurid. If it is \
                         gone for good, stop rikurid and run rikurid backup --drop {}; {detail}",
                        behind.len(),
                        first.path,
                        first
                            .saved_at
                            .map_or("not known".into(), rikuri_projection::time),
                        self.why_behind(first.id),
                        first.id
                    );
                }
                if still_here > 0 {
                    state = HealthState::Degraded;
                    detail = format!(
                        "{still_here} thing(s) a backup folder lists as forgotten are still \
                         here; restart rikurid to forget them; {detail}"
                    );
                }
                (state, detail, folders.len())
            }
        };
        if let Ok(mut h) = self.backup.health.lock() {
            h.record_state(at, state, detail, folders);
        }
    }

    pub(super) fn backup_health(&self) -> ComponentHealth {
        let health = self.backup.health.lock();
        health.map_or_else(|_| ComponentHealth::new("backup"), |h| h.clone())
    }

    fn why_behind(&self, id: BackupFolderId) -> String {
        let failed = self.backup.failed.lock().ok();
        failed
            .and_then(|f| f.iter().find(|(f, _)| *f == id).map(|(_, why)| why.clone()))
            .unwrap_or_else(|| "it was not tried since the start".into())
    }
}

/// The time as people read it.
pub(crate) fn shown(t: Timestamp) -> String {
    let t = rikuri_projection::time(t);
    format!(
        "{} {} UTC",
        &t[..DAY_CHARS],
        &t[DAY_CHARS + 1..DAY_CHARS + 6]
    )
}
