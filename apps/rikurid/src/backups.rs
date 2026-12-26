//! `rikurid backup FOLDER` and `rikurid restore BACKUP SPARE` (Stage Plan
//! S01.10, S01.11; ADR 0014). Like the spare key's commands they are not
//! commands of the daemon: whatever can reach its socket could write to, or
//! read from, any folder. They need the daemon stopped.
//!
//! A restore builds the home beside its place, under another name, forgets
//! there what was forgotten since the backup, reads every text, and only then
//! gives it its name. So there is either no home or a whole one.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use rikuri_api::{Request, command};
use rikuri_backup::{
    Backup, BackupError, BackupFolder, Forgotten, KnownFolder, Origin, OtherFolder, RECORD,
};
use rikuri_content::{BackupKey, ContentError, place_spare};
use rikuri_domain::{
    BackupFolderId, BackupId, DeletionUnitId, SystemClock, SystemIdSource, Timestamp,
};
use rikuri_storage::{StorageError, Store};
use serde_json::json;

use crate::crash::NoCrash;
pub use crate::kernel::backup::Said;
use crate::kernel::backup::shown;
use crate::kernel::{
    Idempotency, Kernel, KernelConfig, database_path, master_key_path, migrations,
};
use crate::keys;

/// Marks a directory as one a restore is building, and is locked while it
/// does. Such a directory may be removed by the next restore.
const BUILDING: &str = ".restore";

/// What to do about backups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupCommand {
    Save {
        folder: PathBuf,
        said: Said,
    },
    /// Stop telling a folder what was forgotten: it is gone for good.
    Drop {
        folder: PathBuf,
    },
    Restore(Restore),
}

/// A restore, as asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restore {
    pub backup: PathBuf,
    pub spare: PathBuf,
    /// Do everything but keep the result.
    pub verify: bool,
    /// Go on although nothing says what was forgotten since.
    pub record_lost: bool,
}

/// Carries out `command` for the Rikuri home `home` and says what happened.
/// Neither the answer nor an error holds a key or anything stored.
pub fn run(command: &BackupCommand, home: &Path) -> Result<String, String> {
    match command {
        BackupCommand::Save { folder, said } => save(home, folder, *said),
        BackupCommand::Drop { folder } => drop_folder(home, folder),
        BackupCommand::Restore(r) => restore(home, r),
    }
}

fn open(home: &Path) -> Result<Kernel, String> {
    Kernel::open(
        home,
        KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash: Box::new(NoCrash),
            idempotency: Idempotency::Enforced,
        },
    )
    .map_err(|e| e.to_string())
}

/// Refuses a home whose state and history disagree or whose content cannot be
/// used: a copy of it would be refused when it is needed.
fn sound(kernel: &Kernel) -> Result<(), String> {
    match kernel.quarantined().or_else(|| kernel.content_problem()) {
        Some(why) => Err(format!("this Rikuri home has a problem: {why}")),
        None => Ok(()),
    }
}

fn save(home: &Path, folder: &Path, is: Said) -> Result<String, String> {
    // the daemon must be stopped, and a mistyped --home must not make one
    drop(keys::open_stopped(home)?);
    let folder = folder
        .canonicalize()
        .map_err(|e| format!("cannot use {}: {e}", folder.display()))?;
    keys::outside(home, &folder.join(RECORD), "a backup")?;
    let kernel = open(home)?;
    sound(&kernel)?;
    let saved = kernel.save_backup(&folder, is, &step).map_err(|e| {
        let hint = match e {
            BackupError::Unreadable { .. } => {
                "\nNo restore would accept it. Put its file back if you can, or start rikurid, \
                     forget it (rikuri content forget with that deletion unit), and back up again. \
                     Forgetting one message of a chat forgets the whole chat."
            }
            BackupError::NotRecognised { .. } => {
                "\nIf it is that folder, moved or changed or not used since a restore, run: rikurid \
                 backup --same FOLDER. If it is a copy, run: rikurid backup --copy FOLDER. Then the \
                 other one is still asked for, until it was told what you forgot."
            }
            BackupError::Missing { .. } if is == Said::Same => {
                "\nBack up to it as a new folder: rikurid backup FOLDER"
            }
            BackupError::Twice { .. } => {
                "\nIf the one you named is the copy, run: rikurid backup --copy FOLDER. If the other \
                 one is, disconnect that one and try again."
            }
            BackupError::MaybeTwice { .. } => {
                "\nDisconnect what is there and try again. If the one you named is a copy, run: \
                 rikurid backup --copy FOLDER."
            }
            _ => "",
        };
        format!("no backup was made: {e}{hint}")
    })?;
    let mut said = format!(
        "saved a backup with {} text(s) to {}\n\
         It is encrypted, and only the spare key opens it. Keep the two apart.",
        saved.texts,
        saved.dir.display()
    );
    if !kernel.has_spare_key() {
        said.push_str(
            "\nWARNING: no spare key was ever saved. Without one this backup is useless when \
             this computer is lost. Run: rikurid key save FILE",
        );
    }
    if let Some(aside) = saved.damaged_record {
        said.push_str(&format!(
            "\nNOTE: the list of what was forgotten was damaged there. It is written anew; the \
             damaged one is {}",
            aside.display()
        ));
    } else if saved.begun_again {
        said.push_str(
            "\nNOTE: the list of what was forgotten was missing there, beside older backups. It \
             is written anew from all that this home knows.",
        );
    }
    if !saved.used_there.is_empty() {
        said.push_str(&format!(
            "\nNOTE: this counts as a new folder, because it has no list to know it by. If it is one \
             that was used there before, and its list was lost, drop the old entry with: rikurid \
             backup --drop ID. Those used there are:{}",
            listed(&saved.used_there)
        ));
    }
    if pages_changed(&kernel) {
        said.push_str(
            "\nNOTE: the generated pages are not in a backup, and some have changes of yours. To \
             keep those too, start rikurid, run: rikuri projection build, and back up again.",
        );
    }
    Ok(said)
}

/// Whether the folder of generated pages has changes that are not kept.
fn pages_changed(kernel: &Kernel) -> bool {
    let status = kernel.handle(&Request::new(command::PROJECTION_STATUS, json!({})));
    status
        .result
        .is_some_and(|s| s["edited"]["count"].as_u64().is_some_and(|n| n > 0))
}

/// One line for each folder, with the ID that names it for `--drop`.
fn listed(folders: &[KnownFolder]) -> String {
    let line = |f: &KnownFolder| {
        let last = f.saved_at.map_or("not known".into(), shown);
        format!("\n{} at {}, last backup {last}", f.id, f.path)
    };
    folders.iter().map(line).collect()
}

/// The path without links, as the home knows its folders, also if the last
/// part of it is gone: then the part that is there tells.
fn real_path(path: &Path) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let there = |a: &Path| Some(a.canonicalize().ok()?.join(full.strip_prefix(a).ok()?));
    full.ancestors().find_map(there).unwrap_or(full)
}

fn drop_folder(home: &Path, folder: &Path) -> Result<String, String> {
    drop(keys::open_stopped(home)?);
    let id = folder.to_str().and_then(|s| s.parse().ok());
    let real = real_path(folder);
    let dropped = open(home)?
        .drop_backups(id, &[folder, &real])
        .map_err(|e| e.to_string())?;
    match dropped.as_slice() {
        [] => Err(format!(
            "{} is not a folder this Rikuri home has backups in",
            folder.display()
        )),
        [_] => Ok(format!(
            "this folder is no longer told what is forgotten:{}\n\
             Nothing in it was changed: a backup there can still bring back what you forget from \
             now on, so destroy it if you still have it.",
            listed(&dropped)
        )),
        several => Err(format!(
            "{} folders were last used there, and none was dropped. Name the one that is gone by \
             its ID:{}",
            several.len(),
            listed(several)
        )),
    }
}

/// What is known to be forgotten, for a restore.
struct Known {
    /// Lists everything forgotten up to its time.
    trusted: Option<Forgotten>,
    /// All there is to go by, trusted or not.
    units: BTreeSet<DeletionUnitId>,
    /// The folder, by its record, and that record's mark: the new home saw
    /// this one, and no other.
    here: Option<(BackupFolderId, i64)>,
    /// The other folders its record names, trusted or not.
    others: Vec<OtherFolder>,
    note: Option<String>,
}

/// The record a restore may follow, or why there is none.
fn known(folder: &BackupFolder<'_>, backup: &Backup<'_>, r: &Restore) -> Result<Known, String> {
    // the mark first: a record that is changed in between is not this one
    let mark = folder.mark().ok();
    match folder.trusted_record(backup.manifest()) {
        Ok(t) => Ok(Known {
            here: mark.map(|m| (t.record.folder, m)),
            others: t.record.others.clone(),
            units: t.record.units.clone(),
            trusted: Some(t.record),
            note: t.unread.first().map(|dir| {
                format!(
                    "\nNOTE: {} other backup(s) in that folder cannot be read, so they could not \
                     confirm that the list of what was forgotten is complete; first {}",
                    t.unread.len(),
                    dir.display()
                )
            }),
        }),
        // an old one, and the other backups, still name some of what must not
        // come back
        Err(_) if r.record_lost => {
            let record = folder.record().ok();
            let here = record.as_ref().map(|r| r.folder).zip(mark);
            let (mut units, others) = record.map(|r| (r.units, r.others)).unwrap_or_default();
            units.extend(folder.heard().map(|h| h.units).unwrap_or_default());
            Ok(Known {
                trusted: None,
                units,
                here,
                others,
                note: None,
            })
        }
        Err(e) => Err(format!(
            "nothing was restored, because it is not known what was forgotten since this backup \
             was made: {e}\n\
             A backup must lie in the folder it was made in, beside its file {RECORD}. If that \
             file is lost, --record-lost restores all the same, and brings back what was \
             forgotten after the backup."
        )),
    }
}

fn restore(home: &Path, r: &Restore) -> Result<String, String> {
    if !r.verify {
        free(home)?;
    }
    let key = BackupKey::from_spare(&r.spare).map_err(|e| e.to_string())?;
    let dir = r
        .backup
        .canonicalize()
        .map_err(|e| format!("cannot use {}: {e}", r.backup.display()))?;
    let folder_path = dir.parent().unwrap_or(&dir).to_path_buf();
    let step: rikuri_backup::Step<'_> = &step;
    let backup = Backup::open(&dir, &key).map_err(|e| not_a_backup(e, &dir, &key))?;
    let folder = BackupFolder::new(&folder_path, &key, step);
    let known = known(&folder, &backup, r)?;

    let building = Building::start(home, r.verify)?;
    let new = building.dir.as_path();
    let done = fill(new, &backup, r, &known, &folder_path)
        .map_err(|e| format!("nothing was restored: {e}"))?;
    let made = shown(backup.manifest().made_at);
    let mut said = if r.verify {
        building.discard()?;
        format!(
            "the backup of {made} is good: a restore from it gave back all {} text(s), and was \
             then thrown away",
            done.texts
        )
    } else {
        building.finish(home)?;
        format!(
            "restored {} from the backup of {made}: {} text(s), each read back",
            home.display(),
            done.texts
        )
    };
    match &known.trusted {
        Some(record) => {
            said.push_str(&format!(
                "\n{} thing(s) forgotten after that backup stayed forgotten.\n\
             The backup folder was last told what was forgotten at {}. If you forgot anything \
             later, forget it again.",
                done.forgotten,
                shown(record.as_of)
            ));
            said.push_str(&unheard(record));
            if record.gap.is_some() {
                said.push_str(
                    "\nWARNING: that list was written by a home that was itself restored, or came \
                     from one, and that restore had no trustworthy record. What was forgotten \
                     before it may be back.",
                );
            }
        }
        None => said.push_str(
            "\nWARNING: without a trustworthy record, things forgotten after that backup may be \
             back. Forget them again.",
        ),
    }
    said.push_str(known.note.as_deref().unwrap_or_default());
    if !r.verify && !done.others.is_empty() {
        said.push_str(&format!(
            "\nNOTE: there are backups in {} other folder(s). This home did not use them yet, and \
             cannot tell them from a copy. Connect each one, not a copy of it, and run: rikurid \
             backup --same FOLDER. Until then it is not told what you forget. They were at:\n{}",
            done.others.len(),
            done.others.join("\n")
        ));
    }
    if !r.verify {
        said.push_str("\nThe generated pages are not in a backup: rikuri projection build");
    }
    Ok(said)
}

/// What the list cannot hold, because the home that wrote it did not know it.
fn unheard(record: &Forgotten) -> String {
    let line = |(from, to): &(Timestamp, Timestamp)| {
        format!(
            "\nIt was written since by a home that was itself restored. What was forgotten between \
             {} and {} may be missing from it, and be back now: forget it again.",
            shown(*from),
            shown(*to)
        )
    };
    record.unheard.iter().map(line).collect()
}

/// Says which backups there are when the folder itself was given.
fn not_a_backup(e: BackupError, dir: &Path, key: &BackupKey) -> String {
    let inside = BackupFolder::new(dir, key, &step).backups();
    match (&e, inside) {
        (BackupError::Missing { .. }, Ok(found)) if !found.is_empty() => {
            let names: Vec<String> = found.iter().map(|d| d.display().to_string()).collect();
            format!("name one of the backups there:\n{}", names.join("\n"))
        }
        _ => format!("not a backup that can be used: {e}"),
    }
}

/// Refuses if anything is where the home will be. An existing home may hold
/// what no backup does.
fn free(home: &Path) -> Result<(), String> {
    let empty = match fs::symlink_metadata(home) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => true,
        Err(e) => return Err(format!("cannot use {}: {e}", home.display())),
        Ok(m) => m.is_dir() && fs::read_dir(home).is_ok_and(|mut d| d.next().is_none()),
    };
    if empty {
        return Ok(());
    }
    Err(format!(
        "{} is already there, and a restore never touches it. If it still works, start rikurid \
         on it once with the backup folder connected, so that the folder learns what was \
         forgotten; then move it away, or restore to another place with --home.",
        home.display()
    ))
}

struct Filled {
    texts: usize,
    forgotten: usize,
    /// Where the other folders were.
    others: Vec<String>,
}

/// Builds the home in `new`.
fn fill(
    new: &Path,
    backup: &Backup<'_>,
    r: &Restore,
    known: &Known,
    folder: &Path,
) -> Result<Filled, String> {
    let (db, trusted) = (database_path(new), known.trusted.as_ref());
    let text = |e: BackupError| e.to_string();
    write_database(&db, &backup.database().map_err(text)?).map_err(|e| e.to_string())?;
    let folders = {
        let store = Store::open(&db, Box::new(SystemClock), migrations())
            .map_err(|e: StorageError| e.to_string())?;
        step().map_err(|e| e.to_string())?;
        place_spare(&r.spare, &master_key_path(new), &store).map_err(|e| e.to_string())?;
        // While this is not the home yet, it must tell no folder anything.
        store
            .write(|tx| {
                let folders = rikuri_backup::folders(tx)?;
                for f in &folders {
                    rikuri_backup::drop_folder(tx, f.id)?;
                }
                // a gap stays, and a restore without a record makes a new one
                let gap = match trusted {
                    Some(_) => rikuri_backup::origin(tx)?.and_then(|o| o.gap),
                    None => Some(
                        BackupId::generate(&SystemIdSource::new()).map_err(ContentError::from)?,
                    ),
                };
                if let Some(r) = trusted {
                    rikuri_backup::remember_unheard(tx, &r.unheard)?;
                    rikuri_backup::remember_unheard(tx, [&(r.as_of, store.now())])?;
                }
                rikuri_backup::set_origin(
                    tx,
                    &Origin {
                        gap,
                        backup_id: backup.manifest().backup_id,
                        restored_at: store.now(),
                        forgotten_as_of: trusted.map(|r| r.as_of),
                    },
                )?;
                Ok::<_, BackupError>(folders)
            })
            .map_err(text)?
    };

    let kernel = open(new)?;
    sound(&kernel)?;
    // before any content file is there, so what was forgotten never is
    kernel
        .store()
        .write(|tx| rikuri_backup::remember_forgotten(tx, &known.units))
        .map_err(text)?;
    let forgotten = kernel
        .forget_again(&step)
        .map_err(|e| format!("something forgotten could not be left out: {e}"))?;
    let texts = kernel.take_content(backup, &step).map_err(text)?;
    kernel.read_everything().map_err(text)?;
    let report = kernel.check_consistency();
    if let Some(problem) = report.problems.first() {
        return Err(format!("the state and the history disagree: {problem}"));
    }

    // From its first start on, the home tells its folders again. The record
    // knows them better than a backup does, which may be older than one.
    let named = known.others.iter().map(|o| KnownFolder {
        id: o.id,
        path: o.path.clone(),
        told: o.told,
        saved_at: None,
        mark: None,
    });
    let mut others: BTreeMap<_, _> = named.map(|f| (f.id, f)).collect();
    if trusted.is_none() {
        // it never saw them, so it has no mark of them
        for f in folders {
            others
                .entry(f.id)
                .or_insert(KnownFolder { mark: None, ..f });
        }
    }
    if let Some((id, _)) = known.here {
        others.remove(&id);
    }
    let here = known.here.map(|(id, mark)| KnownFolder {
        id,
        path: folder.to_string_lossy().into_owned(),
        told: trusted.map_or(0, |r| r.units.len() as u64),
        saved_at: Some(backup.manifest().made_at),
        mark: Some(mark),
    });
    let folders: Vec<KnownFolder> = here.into_iter().chain(others.into_values()).collect();
    kernel
        .store()
        .write(|tx| {
            for f in &folders {
                rikuri_backup::know_folder(tx, f)?;
            }
            Ok::<_, BackupError>(())
        })
        .map_err(text)?;
    let others = folders.into_iter().filter(|f| f.mark.is_none());
    Ok(Filled {
        texts,
        forgotten,
        others: others.map(|f| f.path).collect(),
    })
}

fn write_database(db: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = db.parent().unwrap_or(db);
    owner_only(dir)?;
    step()?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(db)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()
}

/// Makes `dir`, and what is missing above it, for the owner only.
fn owner_only(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// The directory a restore builds in, beside the home's place. Dropped, it is
/// removed; stopped, the next restore removes it.
struct Building {
    dir: PathBuf,
    /// Locked while the restore runs.
    _marker: File,
}

impl Building {
    fn start(home: &Path, verify: bool) -> Result<Building, String> {
        let ending = if verify { ".verifying" } else { ".restoring" };
        let Some(name) = home.file_name() else {
            return Err(format!("{} cannot be restored to; name it", home.display()));
        };
        let mut name = name.to_owned();
        name.push(ending);
        let dir = home.with_file_name(name);
        let failed = |e: io::Error| format!("cannot restore in {}: {e}", dir.display());
        if fs::symlink_metadata(&dir).is_ok() {
            clear_unfinished(&dir)?;
        }
        step().and_then(|()| owner_only(&dir)).map_err(failed)?;
        let marker = step()
            .and_then(|()| File::create_new(dir.join(BUILDING)))
            .map_err(failed)?;
        marker
            .try_lock()
            .map_err(|_| format!("another restore is running in {}", dir.display()))?;
        Ok(Building {
            dir,
            _marker: marker,
        })
    }

    /// Gives the finished home its name.
    fn finish(self, home: &Path) -> Result<(), String> {
        let failed = |e: io::Error| format!("the restored home could not be put in place: {e}");
        sync_tree(&self.dir).map_err(failed)?;
        // over an empty directory at most: the system refuses any other
        step()
            .and_then(|()| fs::rename(&self.dir, home))
            .map_err(failed)?;
        let parent = match home.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        File::open(parent).and_then(|d| d.sync_all()).map_err(|e| {
            format!("the home is restored, but it may not survive a power loss now: {e}")
        })?;
        // only a name now; left behind, it does no harm
        let _ = step().and_then(|()| fs::remove_file(home.join(BUILDING)));
        Ok(())
    }

    fn discard(self) -> Result<(), String> {
        remove(&self.dir).map_err(|e| format!("{} could not be removed: {e}", self.dir.display()))
    }
}

impl Drop for Building {
    fn drop(&mut self) {
        // after `finish` it is gone already
        let _ = remove(&self.dir);
    }
}

/// Removes what a stopped restore left, and nothing else.
fn clear_unfinished(dir: &Path) -> Result<(), String> {
    let marker = dir.join(BUILDING);
    // locked until all is removed
    let _lock = match File::open(&marker) {
        Ok(f) => {
            f.try_lock()
                .map_err(|_| format!("another restore is running in {}", dir.display()))?;
            Some(f)
        }
        // stopped before the marker was there, or after it was gone
        Err(_) if fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none()) => None,
        Err(_) => {
            return Err(format!(
                "{} is in the way, and no restore made it; move it away",
                dir.display()
            ));
        }
    };
    remove(dir).map_err(|e| format!("{} could not be removed: {e}", dir.display()))
}

/// Removes a directory a restore was building in, its marker last: stopped
/// half-way, it still says what it is.
fn remove(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() == BUILDING {
            continue;
        }
        step()?;
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    step()?;
    fs::remove_dir_all(dir)
}

/// Makes the names in `dir` and below survive a power loss; the files
/// themselves already do.
fn sync_tree(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_tree(&entry.path())?;
        }
    }
    File::open(dir)?.sync_all()
}

/// Before each change to the disk. Only a test build can stop here.
#[cfg(not(feature = "crash-injection"))]
fn step() -> io::Result<()> {
    Ok(())
}

/// Stops for ever before the change numbered `RIKURI_STOP_AT_STEP`, from 0,
/// so that a harness can kill the program there.
#[cfg(feature = "crash-injection")]
fn step() -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static DONE: AtomicU64 = AtomicU64::new(0);
    let n = DONE.fetch_add(1, Ordering::SeqCst);
    if std::env::var("RIKURI_STOP_AT_STEP").is_ok_and(|s| s == n.to_string()) {
        let _ = io::Write::write_all(&mut io::stderr(), b"RIKURI_STOPPED\n");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    Ok(())
}
