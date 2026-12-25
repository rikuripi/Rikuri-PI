//! One backup: a directory with a manifest, the database in sealed parts, and
//! the encrypted content files, joined into parts so that a stick with a
//! simple file system can hold them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rikuri_content::BackupKey;
use rikuri_domain::{BackupFolderId, BackupId, ContentId, DeletionUnitId, Timestamp};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::disk::{self, Step};
use crate::error::BackupError;
use crate::folder::{Forgotten, NewBackup};

/// The file that makes a directory a backup. Written last.
pub const MANIFEST: &str = "manifest.rikuri";

/// The format this build writes, and the only one it reads.
const FORMAT: u32 = 1;

/// How much goes into one part, before the content item that passes it. It
/// may change: the manifest says what is in each.
pub const PART_BYTES: usize = 16 * 1024 * 1024;

/// More than a manifest needs: about 150 bytes for each content item.
const MAX_MANIFEST_BYTES: u64 = 1 << 30;

/// What sealing adds to a part, and more.
const SEAL_BYTES: u64 = 256;

/// What a backup holds, sealed with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub backup_id: BackupId,
    pub made_at: Timestamp,
    /// The version of the program that made it.
    pub program: String,
    /// Each component's schema version.
    pub schema: BTreeMap<String, u32>,
    /// The folder it was made in.
    pub folder: BackupFolderId,
    /// What the folder's record listed when this was made: one that lists
    /// less is an older copy, or was begun again.
    pub forgotten: BTreeSet<DeletionUnitId>,
    /// The record's gap ([`crate::Forgotten::gap`]).
    pub gap: Option<BackupId>,
    /// The length of each part of the database.
    pub database: Vec<u64>,
    /// The content files, in the order they are in the parts.
    pub content: Vec<ContentFile>,
}

/// One encrypted content file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentFile {
    pub id: ContentId,
    /// Which part it is in, from 1.
    pub part: u32,
    pub bytes: u64,
    /// The BLAKE3 hash of the encrypted file.
    pub hash: String,
}

/// Takes one encrypted content file.
pub type Each<'a> = &'a mut dyn FnMut(ContentId, &[u8]) -> Result<(), BackupError>;

/// A format this build does not know may have other fields.
#[derive(Deserialize)]
struct FormatOnly {
    format: u32,
}

/// An opened backup: its manifest is authentic, the rest is checked as it is
/// read.
#[derive(Debug)]
pub struct Backup<'a> {
    dir: PathBuf,
    key: &'a BackupKey,
    manifest: Manifest,
}

fn part(kind: &str, n: usize) -> String {
    format!("{kind}-{n:04}")
}

fn database_part(id: BackupId, n: usize) -> String {
    format!("{id} database {n}")
}

impl<'a> Backup<'a> {
    pub fn open(dir: &Path, key: &'a BackupKey) -> Result<Backup<'a>, BackupError> {
        let path = dir.join(MANIFEST);
        let bytes = disk::open(&path, key, "manifest", MAX_MANIFEST_BYTES)?;
        let unreadable = |_| disk::damaged(&path, "its contents make no sense");
        let FormatOnly { format } = serde_json::from_slice(&bytes).map_err(unreadable)?;
        if format != FORMAT {
            return Err(BackupError::TooNew {
                path: path.display().to_string(),
                found: format,
            });
        }
        Ok(Backup {
            dir: dir.to_path_buf(),
            key,
            manifest: serde_json::from_slice(&bytes).map_err(unreadable)?,
        })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The database file.
    pub fn database(&self) -> Result<Zeroizing<Vec<u8>>, BackupError> {
        let total: u64 = self.manifest.database.iter().sum();
        // sized up front: growing would leave unwiped copies behind
        let size = usize::try_from(total).unwrap_or_default();
        let mut out = Zeroizing::new(Vec::with_capacity(size));
        for (i, bytes) in self.manifest.database.iter().enumerate() {
            let path = self.dir.join(part("database", i + 1));
            let what = database_part(self.manifest.backup_id, i + 1);
            out.extend_from_slice(&disk::open(&path, self.key, &what, bytes + SEAL_BYTES)?);
        }
        Ok(out)
    }

    /// Gives every content file, checked against the manifest, to `each`.
    pub fn content(&self, each: Each<'_>) -> Result<(), BackupError> {
        for files in self.manifest.content.chunk_by(|a, b| a.part == b.part) {
            let Some(first) = files.first() else { continue };
            let path = self.dir.join(part("content", first.part as usize));
            let bytes = disk::read(&path, files.iter().map(|f| f.bytes).sum())?;
            let mut rest = bytes.as_slice();
            for file in files {
                let (sealed, after) = usize::try_from(file.bytes)
                    .ok()
                    .and_then(|n| rest.split_at_checked(n))
                    .ok_or_else(|| disk::damaged(&path, "it is shorter than it was made"))?;
                if blake3::hash(sealed).to_hex().as_str() != file.hash {
                    return Err(disk::damaged(&path, "it is not what was written"));
                }
                each(file.id, sealed)?;
                rest = after;
            }
        }
        Ok(())
    }

    /// Reads all of it, and refuses it if anything is missing or changed.
    pub fn check(&self) -> Result<(), BackupError> {
        self.database()?;
        self.content(&mut |_, _| Ok(()))
    }
}

/// Fills `dir` with a backup, and reads it back.
pub(crate) fn write(
    dir: &Path,
    key: &BackupKey,
    step: Step<'_>,
    record: Forgotten,
    new: &mut NewBackup<'_>,
) -> Result<(), BackupError> {
    step()
        .and_then(|()| fs::create_dir(dir))
        .map_err(disk::io(dir))?;
    let mut manifest = Manifest {
        format: FORMAT,
        backup_id: new.id,
        made_at: new.at,
        program: env!("CARGO_PKG_VERSION").into(),
        schema: std::mem::take(&mut new.schema),
        folder: record.folder,
        forgotten: record.units,
        gap: record.gap,
        database: vec![],
        content: vec![],
    };
    for (i, bytes) in new.database.chunks(new.part_bytes).enumerate() {
        let sealed = disk::seal(key, &database_part(new.id, i + 1), bytes)?;
        disk::write_new(&dir.join(part("database", i + 1)), &sealed, step)?;
        manifest.database.push(bytes.len() as u64);
    }
    let (mut joined, mut n) = (Vec::new(), 1u32);
    for (i, id) in new.content.iter().enumerate() {
        let sealed = (new.read)(*id)?;
        manifest.content.push(ContentFile {
            id: *id,
            part: n,
            bytes: sealed.len() as u64,
            hash: blake3::hash(&sealed).to_hex().to_string(),
        });
        joined.extend(sealed);
        if joined.len() >= new.part_bytes || i + 1 == new.content.len() {
            disk::write_new(&dir.join(part("content", n as usize)), &joined, step)?;
            joined.clear();
            n += 1;
        }
    }
    let json = serde_json::to_vec(&manifest)
        .map_err(|e| disk::io(dir)(std::io::Error::other(e.to_string())))?;
    let sealed = disk::seal(key, "manifest", &json)?;
    disk::write_new(&dir.join(MANIFEST), &sealed, step)?;
    disk::sync_dir(dir)?;
    let back = Backup::open(dir, key)?;
    if back.manifest != manifest {
        return Err(disk::damaged(dir, "it did not read back as written"));
    }
    back.check()
}
