//! Sources, their captured versions, conversations, messages and spans
//! (Stage Plan S01.02; ADR 0017 §2 and §7, ADR 0020).
//!
//! A source is one conversation or one note. What was captured is kept
//! byte for byte and never changes; a later capture is another version. All
//! imported text, titles included, is encrypted by `rikuri-content` under the
//! source's one deletion unit, so forgetting that unit makes every version,
//! title, message and span of the source unreadable at once. See `README.md`
//! for the Module Contract.

mod error;
mod import;
mod model;
mod ops;
mod schema;

pub use error::SourceError;
pub use import::*;
pub use model::*;
pub use ops::*;
pub use schema::MIGRATIONS;
