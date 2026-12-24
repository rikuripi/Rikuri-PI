//! Source types: the rows the operations return and the inputs
//! they accept. No row holds imported text; reading it is a separate call.

use rikuri_domain::{
    ActorId, ContentId, ConversationId, DeletionUnitId, MessageId, PrivacyClass, Provenance,
    SourceId, SourceSpanId, SourceVersionId, SpaceId, Timestamp,
};
pub use rikuri_domain::{MAX_IMPORTER_CHARS, MAX_TITLE_CHARS, MessageRole, SourceKind};
use serde::Serialize;
use zeroize::Zeroizing;

/// One conversation or note. Its deletion unit covers every version, title,
/// message and span of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub id: SourceId,
    pub space_id: SpaceId,
    pub kind: SourceKind,
    pub privacy_class: PrivacyClass,
    pub deletion_unit_id: DeletionUnitId,
    pub created_by: ActorId,
    pub created_at: Timestamp,
    /// When its deletion unit was forgotten. Its rows stay; its text is gone.
    pub forgotten_at: Option<Timestamp>,
}

/// One captured version of a source: 1, 2, 3, …
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceVersion {
    pub id: SourceVersionId,
    pub source_id: SourceId,
    pub space_id: SpaceId,
    pub ordinal: u32,
    pub content_id: ContentId,
    pub title_content_id: Option<ContentId>,
    /// The importer and its version, if one made this.
    pub importer: Option<String>,
    /// When the original was observed.
    pub captured_at: Timestamp,
    pub created_by: ActorId,
    pub created_at: Timestamp,
}

/// The conversation a source holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conversation {
    pub id: ConversationId,
    pub source_id: SourceId,
    pub space_id: SpaceId,
    pub created_by: ActorId,
    pub created_at: Timestamp,
}

/// One message, without its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    pub id: MessageId,
    pub conversation_id: ConversationId,
    pub source_id: SourceId,
    pub space_id: SpaceId,
    /// The version it was first seen in.
    pub source_version_id: SourceVersionId,
    /// Its place in the order it was added: 1, 2, 3, …
    pub ordinal: u32,
    /// The message it follows. Two messages with one parent are branches.
    pub parent: Option<MessageId>,
    pub role: MessageRole,
    /// When it was sent, if the source says.
    pub sent_at: Option<Timestamp>,
    pub content_id: ContentId,
    pub created_by: ActorId,
    pub created_at: Timestamp,
}

/// What a span points into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SpanTarget {
    Message(MessageId),
    Version(SourceVersionId),
}

/// An exact passage: characters `start` up to but not including `end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceSpan {
    pub id: SourceSpanId,
    pub source_id: SourceId,
    pub space_id: SpaceId,
    pub target: SpanTarget,
    pub start: u64,
    pub end: u64,
    pub created_by: ActorId,
    pub created_at: Timestamp,
}

/// A source with its first version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub source: Source,
    pub version: SourceVersion,
}

/// Decrypted bytes with where they came from. Wiped from memory when
/// dropped; `Debug` never shows them.
pub struct Opened {
    pub(crate) bytes: Zeroizing<Vec<u8>>,
    pub(crate) provenance: Provenance,
}

impl Opened {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }
}

impl std::fmt::Debug for Opened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opened")
            .field("len", &self.bytes.len())
            .field("provenance", &self.provenance)
            .finish_non_exhaustive()
    }
}

/// Input for a source.
#[derive(Debug, Clone, Copy)]
pub struct NewSource {
    pub space_id: SpaceId,
    pub kind: SourceKind,
    pub privacy_class: PrivacyClass,
}

/// Input for a captured version. Its `Debug` leaves the text out.
#[derive(Clone, Copy)]
pub struct NewVersion<'a> {
    /// The original, byte for byte.
    pub original: &'a [u8],
    pub title: Option<&'a str>,
    pub importer: Option<&'a str>,
    pub captured_at: Timestamp,
    pub created_by: ActorId,
}

impl std::fmt::Debug for NewVersion<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewVersion")
            .field("len", &self.original.len())
            .field("captured_at", &self.captured_at)
            .finish_non_exhaustive()
    }
}

/// Input for a message. Its `Debug` leaves the text out.
#[derive(Clone, Copy)]
pub struct NewMessage<'a> {
    pub conversation_id: ConversationId,
    /// The version it was found in.
    pub source_version_id: SourceVersionId,
    pub parent: Option<MessageId>,
    pub role: MessageRole,
    pub sent_at: Option<Timestamp>,
    /// May be empty: a message that held only an image has no text.
    pub text: &'a str,
    pub created_by: ActorId,
}

impl std::fmt::Debug for NewMessage<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewMessage")
            .field("conversation_id", &self.conversation_id)
            .field("role", &self.role)
            .field("len", &self.text.len())
            .finish_non_exhaustive()
    }
}

/// Input for a span.
#[derive(Debug, Clone, Copy)]
pub struct NewSpan {
    pub target: SpanTarget,
    pub start: u64,
    pub end: u64,
    pub created_by: ActorId,
}
