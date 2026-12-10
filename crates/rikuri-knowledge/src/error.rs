//! Errors for the knowledge layer.

use rikuri_domain::{IdError, bounded};
use rikuri_storage::rusqlite;
use rikuri_storage::{StorageError, StoreFailure};
use thiserror::Error;

/// Every way a knowledge operation can fail.
///
/// `NotFound` is the answer for a row that does not exist **and** for a row
/// that exists in a space outside the caller's scope: the two are
/// deliberately indistinguishable, so a probe cannot learn that another
/// space holds something (ADR 0017 §2).
#[derive(Debug, Error)]
pub enum KnowledgeError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    /// The ID source could not issue an ID. Counts against store health.
    #[error(transparent)]
    Ids(#[from] IdError),
    /// The request is malformed or breaks a rule on its own (empty label,
    /// bad language tag, range out of order, privacy lowered).
    #[error("invalid request: {0}")]
    Invalid(String),
    /// The named space, concept, claim or relation is not visible in this
    /// scope (missing, or in another space).
    #[error("{kind} not found in this scope")]
    NotFound { kind: &'static str },
    /// The operation is not allowed in the row's current state (already
    /// merged, already superseded, not merged, …).
    #[error("conflict: {0}")]
    Conflict(String),
    /// An equal row already exists (a duplicate relation, a second personal
    /// space for one owner).
    #[error("already exists: {0}")]
    AlreadyExists(String),
    /// Valid in the schema but not available in this slice yet.
    #[error("not supported yet: {0}")]
    Unsupported(String),
    /// A stored row cannot be decoded. Counts against store health.
    #[error("stored knowledge row is invalid: {0}")]
    Corrupt(String),
}

impl From<rusqlite::Error> for KnowledgeError {
    fn from(e: rusqlite::Error) -> Self {
        KnowledgeError::Storage(StorageError::Sqlite(e))
    }
}

/// A storage failure or a corrupt stored row counts against the store's
/// health; a refused request does not.
impl StoreFailure for KnowledgeError {
    fn store_failure(&self) -> Option<String> {
        match self {
            KnowledgeError::Storage(e) => e.store_failure(),
            KnowledgeError::Ids(e) => Some(bounded(&e.to_string())),
            KnowledgeError::Corrupt(m) => Some(bounded(m)),
            KnowledgeError::Invalid(_)
            | KnowledgeError::NotFound { .. }
            | KnowledgeError::Conflict(_)
            | KnowledgeError::AlreadyExists(_)
            | KnowledgeError::Unsupported(_) => None,
        }
    }
}
