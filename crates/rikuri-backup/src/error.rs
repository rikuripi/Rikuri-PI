//! Errors for backups.

use rikuri_content::ContentError;
use rikuri_domain::{ContentId, bounded};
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
        "{path} is older than the backup {backup} beside it, so it does not list everything \
         that was forgotten"
    )]
    RecordTooOld { path: String, backup: String },
    #[error("{id} is in the database but not in the backup")]
    NotInBackup { id: ContentId },
    #[error("something that {path} lists as forgotten could not be forgotten here")]
    StillHere { path: String },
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
            BackupError::NotInBackup { .. } => Some(bounded(&self.to_string())),
            _ => None,
        }
    }
}
