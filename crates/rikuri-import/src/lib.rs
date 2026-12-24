//! The importer contract (Stage Plan S01.03; Architecture §20.1, ADR 0021).
//!
//! An [`Importer`] turns the files of an export into [`Candidate`]s: what
//! could become sources. It gets bytes and gives values. This crate depends
//! on nothing that can reach the store, and importers open no file, clock or
//! network of their own.
//!
//! [`read`] runs an importer and checks everything it returned. Only `read`
//! makes a [`Checked`] set, and only a `Checked` set can be stored
//! (`rikuri-sources`), so an importer's mistake is refused before anything is
//! written.

mod chatgpt;
mod check;
mod error;
mod markdown;
mod model;

pub use chatgpt::ChatGpt;
pub use check::{
    Checked, MAX_CANDIDATES, MAX_EXTERNAL_ID_BYTES, MAX_MESSAGES, MAX_TEXT_BYTES, read,
};
pub use error::{ImportError, ImportErrorCode};
pub use markdown::Markdown;
pub use model::{Body, Candidate, CandidateMessage, LeftOut, SnapshotFile};

use rikuri_domain::{SourceKind, Timestamp};

/// One export format. Implementations read untrusted bytes: they return an
/// error for anything they do not understand, and never panic on it.
pub trait Importer: Send + Sync {
    /// The importer and its version, such as `chatgpt/1`. Stored with every
    /// version it makes.
    fn tag(&self) -> &'static str;

    /// What every candidate of this importer is.
    fn kind(&self) -> SourceKind;

    /// Whether this looks like the importer's format, without reading all of
    /// it: [`ImportErrorCode::NotRecognized`] if it is something else,
    /// [`ImportErrorCode::UnsupportedFormat`] if it is a form of the format
    /// this importer cannot read.
    fn inspect(&self, files: &[SnapshotFile<'_>]) -> Result<(), ImportError>;

    /// Reads all of it, or fails. The same files always give the same
    /// candidates in the same order.
    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError>;

    /// When its own program last changed the conversation or note, from an
    /// original this importer made. `None` if the original does not say.
    fn updated_at(&self, _original: &[u8]) -> Option<Timestamp> {
        None
    }
}
