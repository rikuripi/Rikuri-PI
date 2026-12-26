//! Errors for backups.

use rikuri_content::ContentError;
use rikuri_domain::{ContentId, DeletionUnitId, bounded};
use rikuri_storage::rusqlite;
use rikuri_storage::{StorageError, StoreFailure};
use thiserror::Error;

/// Every way a backup, its record or a restore can fail. No variant carries
/// content or a key.
#[derive(Debug, Error)]
pub enum BackupError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Content(#[from] ContentError),
    #[error("{path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// No such file: not a backup, or not all of it.
    #[error("{path} is missing")]
    Missing { path: String },
    #[error("{path} was made with the key of another Rikuri home")]
    OtherKey { path: String },
    /// Cut short, changed, or never Rikuri's.
    #[error("{path} is damaged: {reason}")]
    Damaged { path: String, reason: &'static str },
    #[error("{path} was made by a newer Rikuri (format {found}); this one cannot read it")]
    TooNew { path: String, found: u32 },
    /// The record knows less than a backup beside it did when it was made.
    #[error(
        "{path} does not list everything that a backup beside it knew to be forgotten: it is an \
         older copy, or was begun again"
    )]
    RecordTooOld { path: String },
    /// The record's writer does not know what the backup's maker forgot.
    #[error(
        "{path} was begun again by a Rikuri home that was itself restored without a \
         trustworthy list, and so may not name everything forgotten since this backup"
    )]
    RecordBegunAgain { path: String },
    #[error("the text {id} (deletion unit {unit}) cannot be read: {why}")]
    Unreadable {
        id: ContentId,
        unit: DeletionUnitId,
        why: String,
    },
    #[error("{id} is in the database but not in the backup")]
    NotInBackup { id: ContentId },
    #[error("something that {path} lists as forgotten could not be forgotten here")]
    StillHere { path: String },
    /// Is it that folder, or a copy of it? Only the owner knows.
    #[error("this may be the backup folder last used at {last}, or a copy of it")]
    NotRecognised { last: String },
    #[error("this backup folder is also connected at {other}: one of the two is a copy")]
    Twice { other: String },
    /// What is at `other` may be that folder: it is there, and unreadable.
    #[error("this backup folder may also be connected at {other}, which cannot be read now: {why}")]
    MaybeTwice { other: String, why: String },
    /// The path cannot be remembered as text.
    #[error("the folder {path} cannot be used: its name is not plain text")]
    Name { path: String },
}

impl From<rusqlite::Error> for BackupError {
    fn from(e: rusqlite::Error) -> Self {
        BackupError::Storage(StorageError::Sqlite(e))
    }
}

/// Only the home's own store and content count against its health; a backup
/// folder is somewhere else.
impl StoreFailure for BackupError {
    fn store_failure(&self) -> Option<String> {
        match self {
            BackupError::Storage(e) => e.store_failure(),
            BackupError::Content(e) => e.store_failure(),
            BackupError::NotInBackup { .. } | BackupError::Unreadable { .. } => {
                Some(bounded(&self.to_string()))
            }
            _ => None,
        }
    }
}
