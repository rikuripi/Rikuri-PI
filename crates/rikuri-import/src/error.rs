//! Why an import was refused.

use rikuri_domain::wire_enum;
use thiserror::Error;

wire_enum! {
    /// The stable reason of a refused import.
    pub enum ImportErrorCode {
        /// Not a file this importer reads.
        NotRecognized => "not_recognized",
        /// The importer's format, in a form it does not know.
        UnsupportedFormat => "unsupported_format",
        /// Damaged or cut short.
        Malformed => "malformed",
        /// The importer returned something the contract does not allow.
        InvalidCandidate => "invalid_candidate",
        /// More, or larger, than Rikuri takes.
        TooLarge => "too_large",
    }
}

/// A refused import. The reason is fixed text of the program, so an error
/// cannot carry what was in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{code}: {reason}{}", place(*.item))]
pub struct ImportError {
    pub code: ImportErrorCode,
    pub reason: &'static str,
    /// The conversation or note it is about, counted from 0.
    pub item: Option<usize>,
}

fn place(item: Option<usize>) -> String {
    item.map(|i| format!(" (item {i})")).unwrap_or_default()
}

impl ImportError {
    pub fn new(code: ImportErrorCode, reason: &'static str) -> ImportError {
        ImportError {
            code,
            reason,
            item: None,
        }
    }

    /// The same error, about the item at `index`.
    pub fn at(self, index: usize) -> ImportError {
        ImportError {
            item: Some(index),
            ..self
        }
    }
}
