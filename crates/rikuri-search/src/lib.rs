//! Full-text search (Stage Plan S01.07; Architecture §23, ADR 0018).
//!
//! The index is SQLite FTS5 in memory only. What it holds is made from
//! encrypted content, so it is never written to disk; it is built from the
//! canonical rows when it is first needed and brought up to date before
//! every answer. Each space has an index of its own, so what one space holds
//! cannot be found, counted or change the order of results in another. See
//! `README.md` for the Module Contract.

mod error;
mod index;
mod query;
mod vector;

pub use error::SearchError;
pub use index::{Found, Hit, Item, ObjectWords, Passage, SearchIndex, Status, View};
pub use query::{MAX_QUERY_CHARS, Query};
pub use vector::*;
