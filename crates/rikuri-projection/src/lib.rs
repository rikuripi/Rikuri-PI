//! The generated Markdown projection (Stage Plan S01.08, Architecture
//! §20.3.1): canonical knowledge, chats and notes written out as pages, one
//! way.
//!
//! [`render`] turns records into pages. [`Folder`] writes them, and never
//! replaces or removes a page that is not byte for byte what it wrote,
//! unless the caller has first kept what is there. Nothing here writes a
//! canonical row.

mod error;
mod folder;
mod markdown;
mod pages;
mod sources;

pub use error::ProjectionError;
pub use folder::{Base, Blocked, Edit, Folder, MAX_PAGE_BYTES, Report, Status, Step};
pub use markdown::time;
pub use pages::{GENERATOR, Page, Rendered, render};
