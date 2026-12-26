//! A backup folder: the backups in it, and its record of what was forgotten.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rikuri_content::BackupKey;
use rikuri_domain::{BackupFolderId, BackupId, ContentId, DeletionUnitId, Timestamp};
use serde::{Deserialize, Serialize};

use crate::disk::{self, Step};
use crate::error::BackupError;
use crate::saved::{self, Backup, MANIFEST, Manifest};

/// The record's file name.
pub const RECORD: &str = "forgotten.rikuri";

/// A backup that is still being written, or never was finished.
const UNFINISHED: &str = ".unfinished";
const PREFIX: &str = "rikuri-";

const MAX_RECORD_BYTES: u64 = 1 << 30;

fn unfinished(dir: &Path) -> bool {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with(PREFIX) && name.ends_with(UNFINISHED)
}

/// Everything ever forgotten in a home, as a backup folder knows it. IDs
/// only: they say nothing about what it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forgotten {
    /// Which folder this is: two sticks are often connected at one place.
    pub folder: BackupFolderId,
    /// When a home last wrote it. What was forgotten later is not in it.
    pub as_of: Timestamp,
    pub units: BTreeSet<DeletionUnitId>,
    /// Set if the home that wrote it does not know everything forgotten
    /// before it was restored: the name of that gap. A backup made with
    /// another one, or none, may hold something this does not list.
    pub gap: Option<BackupId>,
    /// Times from and to which something may have been forgotten that this
    /// does not list: a home restored from a record written at the first, at
    /// the second, wrote it since.
    pub unheard: BTreeSet<(Timestamp, Timestamp)>,
    /// The other folders with backups of the home. A home restored from a
    /// backup made before one of them was used learns of it here.
    pub others: Vec<OtherFolder>,
}

/// A folder, as the record of another one names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherFolder {
    pub id: BackupFolderId,
    pub path: String,
    /// How many units its record was known to list.
    pub told: u64,
}

/// What the readable backups in a folder say.
#[derive(Debug, Default)]
pub struct Heard {
    /// Everything that was known to be forgotten when one of them was made.
    pub units: BTreeSet<DeletionUnitId>,
    /// Those that could not be read.
    pub unread: Vec<PathBuf>,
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

    /// Another place, looked at with the same key.
    pub fn at(&self, dir: &Path) -> BackupFolder<'a> {
        BackupFolder::new(dir, self.key, self.step)
    }

    /// The record as it is in the folder. `Missing` if there is none, which
    /// is also so where the folder's disk is not connected.
    pub fn record(&self) -> Result<Forgotten, BackupError> {
        let path = self.dir.join(RECORD);
        let bytes = disk::open(&path, self.key, "forgotten", MAX_RECORD_BYTES)?;
        serde_json::from_slice(&bytes)
            .map_err(|_| disk::damaged(&path, "its contents make no sense"))
    }

    /// What changes in the record's file each time it is written, and with
    /// every copy of it: a home that finds another mark than it left there
    /// has another folder before it, though all else may be the same.
    pub fn mark(&self) -> Result<i64, BackupError> {
        let path = self.dir.join(RECORD);
        let file = fs::metadata(&path).map_err(disk::io(&path))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let seconds = file.ctime().wrapping_mul(1_000_000_000);
            Ok(seconds.wrapping_add(file.ctime_nsec()))
        }
        #[cfg(not(unix))]
        {
            let at = file.modified().map_err(disk::io(&path))?;
            let since = at.duration_since(std::time::UNIX_EPOCH);
            Ok(since.map_or(0, |d| d.as_nanos() as i64))
        }
    }

    /// Whether both are one folder, seen by two names. If that cannot be
    /// told, they are two.
    pub fn is(&self, other: &BackupFolder<'_>) -> bool {
        #[cfg(unix)]
        let same = |a: &Path, b: &Path| {
            use std::os::unix::fs::MetadataExt;
            let (a, b) = (fs::metadata(a)?, fs::metadata(b)?);
            Ok::<_, std::io::Error>((a.dev(), a.ino()) == (b.dev(), b.ino()))
        };
        #[cfg(not(unix))]
        let same =
            |a: &Path, b: &Path| Ok::<_, std::io::Error>(a.canonicalize()? == b.canonicalize()?);
        same(&self.dir, &other.dir).unwrap_or(false)
    }

    /// The record, if it can be trusted to list everything that was forgotten
    /// up to its time and that `backup` may hold: it is authentic, it lists
    /// all that any backup beside it knew, and it was written by a home that
    /// knows no less than the one that made `backup`. A copy that is older
    /// than the last forget but newer than every backup cannot be told: hence
    /// `as_of`.
    pub fn trusted_record(&self, backup: &Manifest) -> Result<Trusted, BackupError> {
        let record = self.record()?;
        let heard = self.heard()?;
        let mut listed = heard.units.iter().chain(&backup.forgotten);
        if listed.any(|u| !record.units.contains(u)) {
            return Err(BackupError::RecordTooOld {
                path: self.dir.join(RECORD).display().to_string(),
            });
        }
        if record.gap != backup.gap {
            return Err(BackupError::RecordBegunAgain {
                path: self.dir.join(RECORD).display().to_string(),
            });
        }
        Ok(Trusted {
            record,
            unread: heard.unread,
        })
    }

    /// Asks every backup in the folder what was forgotten when it was made.
    pub fn heard(&self) -> Result<Heard, BackupError> {
        let mut heard = Heard::default();
        for dir in self.directories()? {
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            // the owner may have renamed one, or lost its manifest
            if !dir.join(MANIFEST).exists() && (!name.starts_with(PREFIX) || unfinished(&dir)) {
                continue;
            }
            match Backup::open(&dir, self.key) {
                Ok(backup) => heard.units.extend(&backup.manifest().forgotten),
                Err(_) if unfinished(&dir) => {}
                Err(_) => heard.unread.push(dir),
            }
        }
        Ok(heard)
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

    /// Begins the record in a folder that has none, or a damaged one, which
    /// is moved aside and its new name returned. It begins with all that the
    /// home knows: an empty one, however short-lived, would vouch for
    /// backups that hold something forgotten.
    pub fn begin_record(&self, record: &Forgotten) -> Result<Option<PathBuf>, BackupError> {
        let aside = match self.record() {
            Err(BackupError::Missing { .. }) => None,
            Err(BackupError::Damaged { .. }) => Some(self.move_aside()?),
            Err(e) => return Err(e),
            Ok(_) => None,
        };
        self.write_record(record)?;
        Ok(aside)
    }

    fn move_aside(&self) -> Result<PathBuf, BackupError> {
        let aside = (1u32..)
            .map(|n| self.dir.join(format!("{RECORD}.damaged-{n}")))
            .find(|p| fs::symlink_metadata(p).is_err())
            .unwrap_or_default();
        disk::rename(&self.dir.join(RECORD), &aside, self.step)?;
        Ok(aside)
    }

    /// The directories of the finished backups, oldest first.
    pub fn backups(&self) -> Result<Vec<PathBuf>, BackupError> {
        let mut found = self.directories()?;
        found.retain(|d| !unfinished(d) && d.join(MANIFEST).is_file());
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
        let record = self.record()?;
        saved::write(&unfinished, self.key, self.step, record, new)?;
        let dir = self.dir.join(name);
        disk::rename(&unfinished, &dir, self.step)?;
        Ok(dir)
    }
}
