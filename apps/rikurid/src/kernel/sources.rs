//! Sources, conversations, messages and spans in the kernel (Stage Plan
//! S01.02): the commands over `rikuri-sources`.
//!
//! A write takes the same one-transaction path as every other command. No
//! event, answer or idempotency record holds a text or a title, or a hash of
//! one (ADR 0020 §2). Forgetting a source is `content.forget` of its deletion
//! unit.

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode};
use rikuri_content::{ContentError, ContentStore};
use rikuri_domain::{
    ActorId, AnyId, ConversationId, MessageId, PrivacyClass, SourceId, SourceVersionId, Timestamp,
};
use rikuri_ledger::{IdempotencyKey, IdempotencyRecord, NewEvent};
use rikuri_sources::{
    self as sources, Message, MessageRole, NewMessage, NewSource, NewSpan, NewVersion, Opened,
    Reader, Source, SourceError, SourceKind, SourceVersion, SpanTarget, Writer,
};
use rikuri_storage::Tx;
use serde_json::{Map, Value, json};

use super::knowledge::{about, listed, owner_scope, page, personal_space, word};
use super::{Fail, Kernel, Planned, id_failure, invalid, storage_error};

/// What a capture and an update both bring.
#[derive(Clone, PartialEq)]
pub(crate) struct Capture {
    pub(crate) text: String,
    pub(crate) title: Option<String>,
    pub(crate) importer: Option<String>,
    /// Now, when not given.
    pub(crate) captured_at: Option<Timestamp>,
}

impl Capture {
    pub(crate) fn new_version(&self, created_by: ActorId, now: Timestamp) -> NewVersion<'_> {
        NewVersion {
            original: self.text.as_bytes(),
            title: self.title.as_deref(),
            importer: self.importer.as_deref(),
            captured_at: self.captured_at.unwrap_or(now),
            created_by,
        }
    }
}

/// A source write, parsed from its request. The plan and the candidate spec
/// both start from this, so neither has to trust the other.
#[derive(Clone, PartialEq)]
pub(crate) enum Write {
    Capture {
        kind: SourceKind,
        privacy: PrivacyClass,
        version: Capture,
    },
    Update {
        source: SourceId,
        version: Capture,
    },
    AddMessage {
        conversation: ConversationId,
        found_in: SourceVersionId,
        parent: Option<MessageId>,
        role: MessageRole,
        sent_at: Option<Timestamp>,
        text: String,
    },
    CreateSpan {
        of: SpanTarget,
        start: u64,
        end: u64,
    },
}

pub(super) fn capture(p: api::SourceCapture) -> Result<Write, Fail> {
    Ok(Write::Capture {
        kind: word("kind", &p.kind, SourceKind::ALL, SourceKind::as_str)?,
        privacy: p.privacy_class.unwrap_or(PrivacyClass::UNCLASSIFIED),
        version: Capture {
            text: p.text,
            title: p.title,
            importer: p.importer,
            captured_at: p.captured_at,
        },
    })
}

pub(super) fn update(p: api::SourceUpdate) -> Result<Write, Fail> {
    Ok(Write::Update {
        source: p.source_id,
        version: Capture {
            text: p.text,
            title: p.title,
            importer: p.importer,
            captured_at: p.captured_at,
        },
    })
}

pub(super) fn message(p: api::MessageAdd) -> Result<Write, Fail> {
    Ok(Write::AddMessage {
        conversation: p.conversation_id,
        found_in: p.source_version_id,
        parent: p.parent,
        role: word("role", &p.role, MessageRole::ALL, MessageRole::as_str)?,
        sent_at: p.sent_at,
        text: p.text,
    })
}

pub(super) fn span(p: api::SpanCreate) -> Result<Write, Fail> {
    let of = if let Ok(m) = p.of.downcast() {
        SpanTarget::Message(m)
    } else if let Ok(v) = p.of.downcast() {
        SpanTarget::Version(v)
    } else {
        return Err(invalid("of must be a message or source version ID".into()).into());
    };
    Ok(Write::CreateSpan {
        of,
        start: p.start,
        end: p.end,
    })
}

pub(crate) fn target_id(of: SpanTarget) -> AnyId {
    match of {
        SpanTarget::Message(m) => m.into(),
        SpanTarget::Version(v) => v.into(),
    }
}

/// The words of a request that its idempotency record must not remember.
pub(super) const WORDS: &[&str] = &["text", "title"];

impl From<SourceError> for Fail {
    fn from(e: SourceError) -> Fail {
        let code = match e {
            SourceError::Storage(s) => return Fail::Api(storage_error(s)),
            SourceError::Ids(i) => return id_failure(i),
            SourceError::Content(c) => return c.into(),
            SourceError::Invalid(_) => ErrorCode::InvalidRequest,
            SourceError::NotFound { .. } => ErrorCode::NotFound,
            SourceError::Corrupt(_) => ErrorCode::StorageFailure,
        };
        Fail::Api(ApiError::new(code, e.to_string()))
    }
}

/// Whether a retry of `w` carries the words its first run stored. Once they
/// are forgotten nothing is left to compare, and the answer is yes.
pub(super) fn same_words(
    tx: &Tx<'_>,
    content: &ContentStore,
    record: &IdempotencyRecord,
    w: &Write,
) -> Result<bool, Fail> {
    let scope = owner_scope(tx)?.1;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let same = || -> Result<bool, SourceError> {
        Ok(match w {
            Write::Capture { version, .. } | Write::Update { version, .. } => {
                let id = answered(record, "source_version_id")?;
                let title = reader.read_title(id)?;
                reader.read_original(id)?.bytes() == version.text.as_bytes()
                    && title.as_ref().map(Opened::bytes)
                        == version.title.as_ref().map(String::as_bytes)
            }
            Write::AddMessage { text, .. } => {
                let id = answered(record, "message_id")?;
                reader.read_message(id)?.bytes() == text.as_bytes()
            }
            Write::CreateSpan { .. } => true,
        })
    };
    match same() {
        Err(SourceError::Content(ContentError::Forgotten { .. })) => Ok(true),
        other => Ok(other?),
    }
}

/// The ID a stored answer gives as `field`.
fn answered<T: serde::de::DeserializeOwned>(
    record: &IdempotencyRecord,
    field: &str,
) -> Result<T, SourceError> {
    serde_json::from_value(record.response[field].clone())
        .map_err(|_| SourceError::Corrupt(format!("a stored answer has no {field}")))
}

impl Kernel {
    /// Carries out `w` in the command's transaction and says what it did.
    pub(super) fn plan_sources(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        content: &ContentStore,
        w: &Write,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped_sources();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        let (owner, scope) = owner_scope(tx)?;
        let space_id = personal_space(&scope)?;
        let writer = Writer {
            tx,
            scope: &scope,
            content,
            ids: self.ids.as_ref(),
            now,
        };
        let (mut e, mut result);
        match w {
            Write::Capture {
                kind,
                privacy,
                version,
            } => {
                let source = NewSource {
                    space_id,
                    kind: *kind,
                    privacy_class: *privacy,
                };
                let made = writer.capture_source(&source, &version.new_version(owner, now))?;
                let conversation = match kind.is_conversation() {
                    true => Some(writer.create_conversation(made.source.id, owner)?.id),
                    false => None,
                };
                let (id, unit) = (made.source.id, made.source.deletion_unit_id);
                e = self.new_event("source.captured", owner, key)?;
                about_captured(&mut e, &made.source, &made.version, conversation);
                result = json!({"source_id": id, "deletion_unit_id": unit,
                                "source_version_id": made.version.id,
                                "conversation_id": conversation, "privacy_class": privacy});
            }
            Write::Update { source, version } => {
                let made = writer.capture_version(*source, &version.new_version(owner, now))?;
                e = self.new_event("source.updated", owner, key)?;
                about_updated(&mut e, &made);
                result = json!({"source_id": source, "source_version_id": made.id,
                                "ordinal": made.ordinal});
            }
            Write::AddMessage {
                conversation,
                found_in,
                parent,
                role,
                sent_at,
                text,
            } => {
                let made = writer.add_message(&NewMessage {
                    conversation_id: *conversation,
                    source_version_id: *found_in,
                    parent: *parent,
                    role: *role,
                    sent_at: *sent_at,
                    text,
                    created_by: owner,
                })?;
                e = self.new_event("message.added", owner, key)?;
                about_message(&mut e, &made);
                result = json!({"message_id": made.id, "conversation_id": conversation,
                                "ordinal": made.ordinal});
            }
            Write::CreateSpan { of, start, end } => {
                let made = writer.create_span(&NewSpan {
                    target: *of,
                    start: *start,
                    end: *end,
                    created_by: owner,
                })?;
                e = self.new_event("span.created", owner, key)?;
                let subjects = vec![made.id.into(), target_id(*of)];
                about(&mut e, subjects, vec![], vec![made.id.into()]);
                e.metadata.insert("start".into(), json!(start));
                e.metadata.insert("end".into(), json!(end));
                result = json!({"source_span_id": made.id, "source_id": made.source_id});
            }
        }
        result["event_id"] = json!(e.event_id);
        Ok(Planned {
            result,
            events: vec![e],
        })
    }
}

/// What `source.captured` says of a new source and its first version.
pub(super) fn about_captured(
    e: &mut NewEvent,
    source: &Source,
    version: &SourceVersion,
    conversation: Option<ConversationId>,
) {
    let mut subjects = vec![
        source.id.into(),
        source.deletion_unit_id.into(),
        version.id.into(),
    ];
    subjects.extend(conversation.map(AnyId::from));
    about(e, subjects, vec![], texts(version));
    e.metadata = captured(version);
    e.metadata.insert("space_id".into(), json!(source.space_id));
    e.metadata
        .insert("privacy_class".into(), json!(source.privacy_class));
    e.metadata.insert("kind".into(), json!(source.kind));
}

/// What `source.updated` says of a later version.
pub(super) fn about_updated(e: &mut NewEvent, version: &SourceVersion) {
    let subjects = vec![version.source_id.into(), version.id.into()];
    about(e, subjects, vec![], texts(version));
    e.metadata = captured(version);
}

/// What `message.added` says of a message.
pub(super) fn about_message(e: &mut NewEvent, m: &Message) {
    about(
        e,
        vec![
            m.id.into(),
            m.conversation_id.into(),
            m.source_version_id.into(),
        ],
        m.parent.iter().map(|p| (*p).into()).collect(),
        vec![m.content_id.into()],
    );
    e.metadata.insert("ordinal".into(), json!(m.ordinal));
    e.metadata.insert("role".into(), json!(m.role));
    if let Some(at) = m.sent_at {
        e.metadata.insert("sent_at".into(), json!(at));
    }
}

/// The content a version's event names: its original, then its title.
pub(crate) fn texts(v: &SourceVersion) -> Vec<AnyId> {
    let mut ids = vec![v.content_id.into()];
    ids.extend(v.title_content_id.map(AnyId::from));
    ids
}

/// What a version's event records of it.
pub(crate) fn captured(v: &SourceVersion) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("ordinal".into(), json!(v.ordinal));
    m.insert("captured_at".into(), json!(v.captured_at));
    if let Some(tag) = &v.importer {
        m.insert("importer".into(), json!(tag));
    }
    m
}

// --------------------------------------------------------------- reads

/// The text and where it came from. Its provenance never carries authority
/// to instruct (Architecture §19.1).
fn opened(o: &Opened) -> Result<Value, Fail> {
    let text = std::str::from_utf8(o.bytes())
        .map_err(|_| ApiError::new(ErrorCode::InvalidState, "this original is not text"))?;
    Ok(json!({"text": text, "provenance": o.provenance()}))
}

/// `row` with the fields of `more` beside its own.
pub(super) fn with(row: impl serde::Serialize, more: Value) -> Result<Value, Fail> {
    let mut row =
        serde_json::to_value(row).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
    if let (Value::Object(row), Value::Object(more)) = (&mut row, more) {
        row.extend(more);
    }
    Ok(row)
}

/// A version's title: null when it has none or it was forgotten. One that
/// cannot be read says why, and does not hide the rest of the answer.
pub(super) fn title(reader: &Reader<'_, '_>, v: &SourceVersion) -> Value {
    match reader.read_title(v.id) {
        Ok(t) => json!({"title": t.map(|t| String::from_utf8_lossy(t.bytes()).into_owned())}),
        Err(SourceError::Content(ContentError::Forgotten { .. })) => json!({"title": null}),
        Err(e) => json!({"title": null, "title_problem": e.to_string()}),
    }
}

pub(super) fn list_sources(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::SourceList,
) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let scope = owner_scope(tx)?.1;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let mut rows = vec![];
    for source in sources::list_sources(tx, &scope, p.after, limit + 1)? {
        let latest = sources::versions(tx, &scope, source.id)?.pop();
        let title = latest.map_or(Value::Null, |v| title(&reader, &v));
        rows.push(with(source, title)?);
    }
    Ok(page("sources", rows, limit))
}

pub(super) fn show_source(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::SourceRef,
) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let source = sources::get_source(tx, &scope, p.source_id)?;
    let mut versions = vec![];
    for v in sources::versions(tx, &scope, source.id)? {
        let title = title(&reader, &v);
        versions.push(with(v, title)?);
    }
    let conversation = match source.kind.is_conversation() {
        true => {
            let c = sources::conversation_of(tx, &scope, source.id)?;
            let messages = sources::message_count(tx, &scope, c.id)?;
            json!({"id": c.id, "messages": messages})
        }
        false => Value::Null,
    };
    Ok(json!({"source": source, "versions": versions, "conversation": conversation}))
}

pub(super) fn read_source(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::SourceRead,
) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let version = sources::get_version(tx, &scope, p.source_version_id)?;
    let text = opened(&reader.read_original(version.id)?)?;
    let title = title(&reader, &version);
    with(with(version, title)?, text)
}

pub(super) fn list_messages(tx: &Tx<'_>, p: &api::MessageList) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let scope = owner_scope(tx)?.1;
    let rows = sources::list_messages(tx, &scope, p.conversation_id, p.after, limit + 1)?;
    Ok(page("messages", rows, limit))
}

pub(super) fn show_message(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::MessageRef,
) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let message = sources::get_message(tx, &scope, p.message_id)?;
    let text = opened(&reader.read_message(message.id)?)?;
    with(message, text)
}

pub(super) fn show_span(
    tx: &Tx<'_>,
    content: &ContentStore,
    p: &api::SpanRef,
) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let reader = Reader {
        tx,
        scope: &scope,
        content,
    };
    let span = sources::get_span(tx, &scope, p.source_span_id)?;
    let text = opened(&reader.read_span(span.id)?)?;
    with(span, text)
}
