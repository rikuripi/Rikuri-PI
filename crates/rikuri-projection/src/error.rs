//! Why the projection could not be made.

use std::path::Path;

use rikuri_knowledge::KnowledgeError;
use rikuri_sources::SourceError;

#[derive(Debug, thiserror::Error)]
pub enum ProjectionError {
    #[error(transparent)]
    Knowledge(#[from] KnowledgeError),
    #[error(transparent)]
    Sources(#[from] SourceError),
    #[error("{path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
}

/// Names the file or folder an I/O error is about.
pub(crate) fn at(path: &Path) -> impl FnOnce(std::io::Error) -> ProjectionError {
    move |source| ProjectionError::Io {
        path: path.display().to_string(),
        source,
    }
}
