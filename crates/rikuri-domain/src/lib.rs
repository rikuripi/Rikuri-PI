//! Pure domain types for the Rikuri Pi kernel (Stage Plan S00.04).
//!
//! This crate owns vocabulary, not behavior: stable IDs, privacy and risk
//! classes, provenance with instruction authority, deletion units, project
//! trust, schema versions, and the ID and clock seams. It performs no I/O and depends on no other
//! Rikuri crate (Architecture §45.1, "`rikuri-domain` stays pure"). See
//! `README.md` for the Module Contract.

pub mod authority;
pub mod crash;
pub mod deletion;
pub mod id;
pub mod privacy;
pub mod risk;
pub mod schema;
pub mod source;
pub mod time;
pub mod trust;
mod wire;

pub use authority::{InstructionAuthority, Origin, Provenance, ProvenanceError};
pub use crash::{CrashHook, CrashPoint, Crashed, Progress};
pub use deletion::ContentRef;
pub use id::{
    ActorId, AnyId, ArtifactId, BackupFolderId, BackupId, ClaimId, ConceptId, ContentId,
    ConversationId, CostRecordId, DeletionUnitId, EventId, GrantId, IdError, IdSource, IdeaId,
    LocationId, MessageId, ProjectId, ProjectionEditId, RelationId, RunId, SecurityDecisionId,
    SourceId, SourceSpanId, SourceVersionId, SpaceId, SystemIdSource, TaskId,
};
pub use privacy::{ExecutionIntent, PrivacyClass};
pub use risk::RiskClass;
pub use schema::SchemaVersion;
pub use source::{
    MAX_IMPORTER_CHARS, MAX_TITLE_CHARS, MessageRole, SourceKind, is_importer_tag, is_title,
    note_path,
};
pub use time::{Clock, SystemClock, Timestamp};
pub use trust::ProjectTrust;
pub use wire::{UnknownVariant, bounded};
