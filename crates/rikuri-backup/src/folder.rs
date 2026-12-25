//! A backup folder: the backups in it, and its record of what was forgotten.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rikuri_content::BackupKey;
use rikuri_domain::{BackupId, ContentId, DeletionUnitId, Timestamp};
use serde::{Deserialize, Serialize};

use crate::disk::{self, Step};
use crate::error::BackupError;
use crate::saved::{self, Backup, MANIFEST};

/// The record's file name.
pub const RECORD: &str = "forgotten.rikuri";

/// A backup that is still being written, or never was finished.
const UNFINISHED: &str = ".unfinished";
const PREFIX: &str = "rikuri-";

const MAX_RECORD_BYTES: u64 = 1024 * 1024 * 1024;

fn unfinished(dir: &Path) -> bool {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with(PREFIX) && name.ends_with(UNFINISHED)
}

/// Everything ever forgotten in a home, as a backup folder knows it. IDs
/// only: they say nothing about what it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forgotten {
    /// When a home last wrote it. What was forgotten later is not in it.
    pub as_of: Timestamp,
    pub units: BTreeSet<DeletionUnitId>,
    /// The other folders with backups of the home, and how many units their
    /// record was known to list. A home restored from a backup made before
    /// one of them was used learns of it here.
    pub folders: BTreeMap<String, u64>,
}

/// A record that can be followed.
#[derive(Debug)]
pub struct Trusted {
    pub record: Forgotten,
    /// Backups beside it that could not be read, and so could not vouch for
    /// it.
    pub unread: Vec<PathBuf>,
}

/// What goes into a new backup.
pub struct NewBackup<'a> {
    pub id: BackupId,
    pub at: Timestamp,
    /// The day, for the directory's name.
    pub day: &'a str,
    pub schema: BTreeMap<String, u32>,
    pub database: &'a [u8],
    pub content: &'a [ContentId],
    /// How much goes into one part: [`crate::PART_BYTES`].
    pub part_bytes: usize,
    /// Reads one content file, still encrypted.
    pub read: &'a mut dyn FnMut(ContentId) -> Result<Vec<u8>, BackupError>,
}

/// A folder that holds backups of one home.
pub struct BackupFolder<'a> {
    dir: PathBuf,
    key: &'a BackupKey,
    step: Step<'a>,
}

impl<'a> BackupFolder<'a> {
    pub fn new(dir: &Path, key: &'a BackupKey, step: Step<'a>) -> BackupFolder<'a> {
        BackupFolder {
            dir: dir.to_path_buf(),
            key,
            step,
        }
    }

    /// The record as it is in the folder. `Missing` if there is none, which
    /// is also so where the folder's disk is not connected.
    pub fn record(&self) -> Result<Forgotten, BackupError> {
        let path = self.dir.join(RECORD);
        let bytes = disk::open(&path, self.key, "forgotten", MAX_RECORD_BYTES)?;
        serde_json::from_slice(&bytes)
            .map_err(|_| disk::damaged(&path, "its contents make no sense"))
    }

    /// The record, if it can be trusted to list everything that was forgotten
    /// up to its time: it is authentic, and no backup beside it was made when
    /// it already listed more. A copy that is older than the last forget but
    /// newer than every backup cannot be told: hence `as_of`.
    pub fn trusted_record(&self) -> Result<Trusted, BackupError> {
        let record = self.record()?;
        let mut unread = vec![];
        for dir in self.with_manifest()? {
            let Ok(backup) = Backup::open(&dir, self.key) else {
                unread.push(dir);
                continue;
            };
            if backup.manifest().forgotten > record.units.len() as u64 {
                return Err(BackupError::RecordTooOld {
                    path: self.dir.join(RECORD).display().to_string(),
                    backup: dir.display().to_string(),
                });
            }
        }
        Ok(Trusted { record, unread })
    }

    /// Writes the record and reads it back.
    pub fn write_record(&self, record: &Forgotten) -> Result<(), BackupError> {
        let path = self.dir.join(RECORD);
        let json = serde_json::to_vec(record)
            .map_err(|e| disk::io(&path)(std::io::Error::other(e.to_string())))?;
        disk::replace(&path, &disk::seal(self.key, "forgotten", &json)?, self.step)?;
        if self.record()? != *record {
            return Err(disk::damaged(&path, "it did not read back as written"));
        }
        Ok(())
    }

    /// Makes sure the folder has a record this home can write to. One that is
    /// damaged is moved aside, and its new name is returned: this home knows
    /// everything it forgot. Another home's is refused.
    pub fn prepare(&self, now: Timestamp) -> Result<Option<PathBuf>, BackupError> {
        let aside = match self.record() {
            Ok(_) => return Ok(None),
            Err(BackupError::Missing { .. }) => None,
            Err(BackupError::Damaged { .. }) => Some(self.move_aside()?),
            Err(e) => return Err(e),
        };
        self.write_record(&Forgotten {
            as_of: now,
            units: BTreeSet::new(),
            folders: BTreeMap::new(),
        })?;
        Ok(aside)
    }

    fn move_aside(&self) -> Result<PathBuf, BackupError> {
        let mut n = 1u32;
        loop {
            let aside = self.dir.join(format!("{RECORD}.damaged-{n}"));
            if fs::symlink_metadata(&aside).is_err() {
                disk::rename(&self.dir.join(RECORD), &aside, self.step)?;
                return Ok(aside);
            }
            n += 1;
        }
    }

    /// The directories of the finished backups, oldest first.
    pub fn backups(&self) -> Result<Vec<PathBuf>, BackupError> {
        let mut found = self.with_manifest()?;
        found.retain(|d| !unfinished(d));
        Ok(found)
    }

    /// Every directory that has a manifest, whatever the owner calls it now.
    fn with_manifest(&self) -> Result<Vec<PathBuf>, BackupError> {
        let mut found = self.directories()?;
        found.retain(|d| d.join(MANIFEST).is_file());
        Ok(found)
    }

    fn directories(&self) -> Result<Vec<PathBuf>, BackupError> {
        let mut found = vec![];
        for entry in fs::read_dir(&self.dir).map_err(disk::io(&self.dir))? {
            let entry = entry.map_err(disk::io(&self.dir))?;
            if entry.path().is_dir() {
                found.push(entry.path());
            }
        }
        found.sort();
        Ok(found)
    }

    /// Makes a backup beside the others and returns its directory. It gets
    /// its name only once it is complete and has been read back. What an
    /// earlier one that was cut short left behind is removed.
    pub fn save(&self, new: &mut NewBackup<'_>) -> Result<PathBuf, BackupError> {
        for old in self.directories()? {
            if unfinished(&old) {
                (self.step)()
                    .and_then(|()| fs::remove_dir_all(&old))
                    .map_err(disk::io(&old))?;
            }
        }
        let name = format!("{PREFIX}{}-{}", new.day, new.id.ulid());
        let unfinished = self.dir.join(format!("{name}{UNFINISHED}"));
        let listed = self.record()?.units.len() as u64;
        saved::write(&unfinished, self.key, self.step, listed, new)?;
        let dir = self.dir.join(name);
        disk::rename(&unfinished, &dir, self.step)?;
        Ok(dir)
    }
}
