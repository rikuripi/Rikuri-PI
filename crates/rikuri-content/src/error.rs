//! Errors for encrypted content.

use rikuri_domain::{ContentId, DeletionUnitId, IdError, bounded};
use rikuri_storage::rusqlite;
use rikuri_storage::{StorageError, StoreFailure};
use thiserror::Error;

/// Every way a content operation can fail. No variant carries content, keys
/// or anything decrypted.
#[derive(Debug, Error)]
pub enum ContentError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// The ID source could not issue an ID.
    #[error(transparent)]
    Ids(#[from] IdError),
    /// A file under the content directory could not be read or written.
    #[error("content storage failed at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// The cipher could not encrypt, or the system gave no randomness.
    #[error("encryption failed: {0}")]
    Cipher(&'static str),
    #[error("content is {size} bytes; the limit is {max}")]
    TooLarge { size: usize, max: usize },
    /// No such content or deletion unit in this space. A row in another
    /// space gives the same answer (ADR 0017 §2).
    #[error("{kind} not found in this space")]
    NotFound { kind: &'static str },
    /// The deletion unit was forgotten: its key no longer exists.
    #[error("{unit} was forgotten; its content cannot be read or added to")]
    Forgotten { unit: DeletionUnitId },
    /// The supplied master key is not the one that protects this space.
    #[error("this is not the master key that protects this space")]
    WrongMasterKey,
    /// Content is protected by a master key whose file is gone.
    #[error(
        "the master key file {path} is missing, and stored content needs it; put it back from your spare key"
    )]
    MasterKeyMissing { path: String },
    /// The master key's file cannot be used.
    #[error("the master key file {path} is refused: {reason}")]
    MasterKeyFile { path: String, reason: &'static str },
    /// A spare key cannot be saved or used.
    #[error("the spare key {path} is refused: {reason}")]
    SpareKey { path: String, reason: &'static str },
    /// A stored key, row or file fails its check: damaged, swapped or edited.
    #[error("stored content is invalid ({what}): {reason}")]
    Corrupt { what: String, reason: &'static str },
}

impl ContentError {
    pub(crate) fn corrupt_content(id: ContentId, reason: &'static str) -> Self {
        ContentError::Corrupt {
            what: id.to_string(),
            reason,
        }
    }
}

impl From<rusqlite::Error> for ContentError {
    fn from(e: rusqlite::Error) -> Self {
        ContentError::Storage(StorageError::Sqlite(e))
    }
}

/// Failures of the disk, the keys, the randomness or a stored row count
/// against the store's health; a refused request does not.
impl StoreFailure for ContentError {
    fn store_failure(&self) -> Option<String> {
        match self {
            ContentError::Storage(e) => e.store_failure(),
            ContentError::Ids(_)
            | ContentError::Io { .. }
            | ContentError::Cipher(_)
            | ContentError::WrongMasterKey
            | ContentError::MasterKeyMissing { .. }
            | ContentError::MasterKeyFile { .. }
            | ContentError::Corrupt { .. } => Some(bounded(&self.to_string())),
            ContentError::TooLarge { .. }
            | ContentError::NotFound { .. }
            | ContentError::SpareKey { .. }
            | ContentError::Forgotten { .. } => None,
        }
    }
}
