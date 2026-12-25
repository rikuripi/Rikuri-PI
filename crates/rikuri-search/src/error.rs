//! Errors for search.

use rikuri_content::ContentError;
use rikuri_knowledge::KnowledgeError;
use rikuri_sources::SourceError;
use rikuri_storage::rusqlite;
use thiserror::Error;

/// Every way a search can fail. No variant carries a query or stored text.
#[derive(Debug, Error)]
pub enum SearchError {
    #[error("invalid request: {0}")]
    Invalid(String),
    #[error(transparent)]
    Knowledge(#[from] KnowledgeError),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error(transparent)]
    Content(#[from] ContentError),
    /// The index itself failed. It is thrown away and built again by the
    /// next search; nothing stored is touched.
    #[error("the search index failed: {0}")]
    Index(String),
}

/// Only the index runs SQL here; the stores have errors of their own.
impl From<rusqlite::Error> for SearchError {
    fn from(e: rusqlite::Error) -> Self {
        SearchError::Index(e.to_string())
    }
}
