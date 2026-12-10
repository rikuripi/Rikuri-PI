//! Knowledge spaces, concepts, claims and typed relations (Stage Plan
//! S01.14, [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md)).
//!
//! Every row belongs to a space and names its author. Every read and write
//! takes a [`SpaceScope`], applied before any ranking, counting or limit, so
//! one person's query cannot see, count or cite another space's rows. See
//! `README.md` for the Module Contract.

mod error;
mod model;
mod ops;
mod scope;

pub use error::KnowledgeError;
pub use model::*;
pub use ops::*;
pub use scope::SpaceScope;

use rikuri_storage::{Migration, Migrations};

/// The knowledge tables. Registered with `Store::open`.
pub const MIGRATIONS: Migrations = Migrations {
    component: "knowledge",
    list: &[Migration {
        version: 1,
        name: "spaces, concepts, claims and relations",
        sql: "SELECT 1;",
    }],
};
