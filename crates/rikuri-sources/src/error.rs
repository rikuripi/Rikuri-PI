//! Errors for sources.

use rikuri_content::ContentError;
use rikuri_domain::{IdError, bounded};
use rikuri_storage::rusqlite;
use rikuri_storage::{StorageError, StoreFailure};
use thiserror::Error;

/// Every way a source operation can fail. No variant carries imported text.
#[derive(Debug, Error)]
pub enum SourceError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// The ID source could not issue an ID.
    #[error(transparent)]
    Ids(#[from] IdError),
    /// Encrypting, reading or finding the text failed, or its source was
    /// forgotten ([`ContentError::Forgotten`]).
    #[error(transparent)]
    Content(#[from] ContentError),
    #[error("invalid request: {0}")]
    Invalid(String),
    /// Missing, or in a space outside the caller's scope: the two are
    /// deliberately the same answer (ADR 0017 §2).
    #[error("{kind} not found in this scope")]
    NotFound { kind: &'static str },
    /// A stored row cannot be decoded or disagrees with its content.
    #[error("stored source row is invalid: {0}")]
    Corrupt(String),
}

impl From<rusqlite::Error> for SourceError {
    fn from(e: rusqlite::Error) -> Self {
        SourceError::Storage(StorageError::Sqlite(e))
    }
}

/// A failure of the store, the content or a stored row counts against the
/// store's health; a refused request does not.
impl StoreFailure for SourceError {
    fn store_failure(&self) -> Option<String> {
        match self {
            SourceError::Storage(e) => e.store_failure(),
            SourceError::Content(e) => e.store_failure(),
            SourceError::Ids(e) => Some(bounded(&e.to_string())),
            SourceError::Corrupt(m) => Some(bounded(m)),
            SourceError::Invalid(_) | SourceError::NotFound { .. } => None,
        }
    }
}
