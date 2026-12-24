//! Each source write's exact effect (S01.02), checked before it commits, as
//! `content.rs` does for content: the new rows, its one event, its answer,
//! how many rows changed in all, and that every text stored reads back
//! through its keys and file as the text given.

use rikuri_content::{self as content, ContentStore, ItemRow, UnitRow};
use rikuri_domain::{ActorId, AnyId, ContentId, ConversationId, PrivacyClass, SpaceId};
use rikuri_knowledge::SpaceScope;
use rikuri_ledger::Event;
use rikuri_sources::{
    self as sources, Conversation, Message, NewMessage, NewVersion, Reader, Source, SourceError,
    SourceKind, SourceSpan, SourceVersion, SpanTarget,
};
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, deletion_unit_size};
use serde_json::{Value, json};

use super::content::{content_failure, rows};
use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::spec::expect;
use crate::entities::Owner;
use crate::kernel::sources::{Write, captured, target_id, texts};

/// A source read that fails: a storage failure stays one; anything else
/// means what is stored is not what should be.
pub(crate) fn source_failure(e: SourceError) -> StorageError {
    match e {
        SourceError::Storage(s) => s,
        SourceError::Content(c) => content_failure(c),
        other => StorageError::Corrupt {
            kind: "source",
            id: "row".into(),
            reason: other.to_string(),
        },
    }
}

/// What a command names, before it runs. What it names wrongly is absent:
/// the command is then refused, or its effect is.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceId, SpaceScope)>,
    /// Whether the space had a key: its first content makes one.
    space_key: bool,
    /// The source the command adds to.
    source: Option<Source>,
    /// How many versions, or messages, there were.
    count: u32,
}

pub(super) fn found<T>(r: Result<T, SourceError>) -> Result<Option<T>, StorageError> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(SourceError::NotFound { .. }) => Ok(None),
        Err(e) => Err(source_failure(e)),
    }
}

impl Before {
    pub(crate) fn read(tx: &Tx<'_>, w: &Write) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            space_key: false,
            source: None,
            count: 0,
        };
        let owners = SqliteRepository::<Owner>::new().list(tx, 1)?;
        let Some(owner) = owners.first().map(|v| v.value.id) else {
            return Ok(before);
        };
        let scope = SpaceScope::for_owner(tx, owner).map_err(knowledge_failure)?;
        let Some(space) = scope.spaces().next() else {
            return Ok(before);
        };
        before.space_key = content::has_space_key(tx, space).map_err(content_failure)?;
        let source = match w {
            Write::Capture { .. } => None,
            Write::Update { source, .. } => {
                let versions = found(sources::versions(tx, &scope, *source))?;
                before.count = u32::try_from(versions.map_or(0, |v| v.len())).unwrap_or(u32::MAX);
                Some(*source)
            }
            Write::AddMessage { conversation, .. } => {
                let messages = found(sources::message_count(tx, &scope, *conversation))?;
                before.count = messages.unwrap_or(0);
                found(sources::get_conversation(tx, &scope, *conversation))?.map(|c| c.source_id)
            }
            Write::CreateSpan { of, .. } => match of {
                SpanTarget::Message(m) => {
                    found(sources::get_message(tx, &scope, *m))?.map(|m| m.source_id)
                }
                SpanTarget::Version(v) => {
                    found(sources::get_version(tx, &scope, *v))?.map(|v| v.source_id)
                }
            },
        };
        if let Some(id) = source {
            before.source = found(sources::get_source(tx, &scope, id))?;
        }
        before.owner = Some((owner, space, scope));
        Ok(before)
    }
}

/// The problems with what source command `w` wrote, appended and answers,
/// against its spec. Empty when they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    store: &ContentStore,
    w: &Write,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let mut problems = vec![];
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let [e] = appended.as_slice() else {
        return Ok(vec![format!(
            "a source command appends one event, but this one appended {}",
            appended.len()
        )]);
    };
    let Some((owner, space, scope)) = &before.owner else {
        return Ok(vec!["a source command ran without a space".into()]);
    };
    let spec = Spec {
        tx,
        store,
        scope,
        owner: *owner,
        space: *space,
        e,
    };
    let Some(effect) = spec.effect(w, before, &mut problems)? else {
        problems.push(format!(
            "this command does not name, in {} event {}, rows it could have written",
            e.event_type, e.event_id
        ));
        return Ok(problems);
    };
    effect.compare(*owner, e, done, answer, &mut problems);
    Ok(problems)
}

/// What one source event must have done.
pub(super) struct Spec<'a, 't> {
    pub(super) tx: &'a Tx<'t>,
    pub(super) store: &'a ContentStore,
    pub(super) scope: &'a SpaceScope,
    pub(super) owner: ActorId,
    pub(super) space: SpaceId,
    pub(super) e: &'a Event,
}

/// A capture's effect, with the rows it must have made.
pub(super) struct CapturedSource {
    /// Its row count leaves out the space's first key.
    pub(super) effect: Effect,
    pub(super) source: Source,
    pub(super) version: SourceVersion,
    pub(super) conversation: Option<ConversationId>,
    pub(super) items: Vec<ItemRow>,
}

/// The `n`th ID of `ids`, if it is of the kind wanted.
pub(super) fn nth<T: std::str::FromStr<Err = rikuri_domain::IdError>>(
    ids: &[AnyId],
    n: usize,
) -> Option<T> {
    ids.get(n)?.downcast().ok()
}

/// The row of a unit that is in use.
pub(super) fn live_unit(source: &Source) -> UnitRow {
    UnitRow {
        id: source.deletion_unit_id,
        space_id: source.space_id,
        created_at: source.created_at,
        has_key: true,
        forgotten_at: None,
        purged_at: None,
    }
}

impl Spec<'_, '_> {
    /// The row found must be `expected`.
    pub(super) fn row<T: serde::Serialize + PartialEq>(
        &self,
        id: impl std::fmt::Display,
        expected: &T,
        now: Result<T, SourceError>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        match found(now)? {
            Some(now) => expect(problems, id.to_string(), expected, &now),
            None => problems.push(format!("{id} is not in a space of the owner")),
        }
        Ok(())
    }

    /// Content `id` must be a new item of `source` that reads back as `text`.
    /// Returns the row it must be.
    pub(super) fn text(
        &self,
        source: &Source,
        id: ContentId,
        text: &[u8],
        problems: &mut Vec<String>,
    ) -> Result<ItemRow, StorageError> {
        let expected = ItemRow {
            id,
            deletion_unit_id: source.deletion_unit_id,
            space_id: self.space,
            created_by: self.owner,
            privacy_class: source.privacy_class,
            created_at: self.e.recorded_at,
            erased: false,
        };
        match content::item(self.tx, id).map_err(content_failure)? {
            Some(now) => expect(problems, id.to_string(), &expected, &now),
            None => problems.push(format!("{id} does not exist")),
        }
        let stored = self
            .store
            .materialize(self.tx, self.space, id)
            .map_err(content_failure)?;
        if stored.bytes() != text {
            problems.push(format!("{id} does not read back as the text given"));
        }
        Ok(expected)
    }

    /// Version number `ordinal` of `source` must be what was asked for.
    /// Returns it with the content rows it must have.
    fn version(
        &self,
        source: &Source,
        id: rikuri_domain::SourceVersionId,
        ordinal: u32,
        asked: &NewVersion<'_>,
        problems: &mut Vec<String>,
    ) -> Result<Option<(SourceVersion, Vec<ItemRow>)>, StorageError> {
        let at = self.e.recorded_at;
        let Some(original) = nth(&self.e.result_refs, 0) else {
            return Ok(None);
        };
        let title: Option<ContentId> = nth(&self.e.result_refs, 1);
        if title.is_some() != asked.title.is_some() {
            return Ok(None);
        }
        let mut items = vec![self.text(source, original, asked.original, problems)?];
        if let (Some(id), Some(words)) = (title, asked.title) {
            items.push(self.text(source, id, words.as_bytes(), problems)?);
        }
        let expected = SourceVersion {
            id,
            source_id: source.id,
            space_id: self.space,
            ordinal,
            content_id: original,
            title_content_id: title,
            importer: asked.importer.map(str::to_owned),
            captured_at: asked.captured_at,
            created_by: self.owner,
            created_at: at,
        };
        let now = sources::get_version(self.tx, self.scope, id);
        self.row(id, &expected, now, problems)?;
        Ok(Some((expected, items)))
    }

    /// The effect of `source.captured`, with the rows checked on the way;
    /// `None` when the event does not name what it needs. The caller checks
    /// the rows of the deletion unit, which may hold more.
    pub(super) fn captured(
        &self,
        kind: SourceKind,
        privacy: PrivacyClass,
        asked: &NewVersion<'_>,
        problems: &mut Vec<String>,
    ) -> Result<Option<CapturedSource>, StorageError> {
        let (tx, scope, e, at) = (self.tx, self.scope, self.e, self.e.recorded_at);
        let (Some(id), Some(unit), Some(version_id)) = (
            nth(&e.subject_ids, 0),
            nth(&e.subject_ids, 1),
            nth(&e.subject_ids, 2),
        ) else {
            return Ok(None);
        };
        let source = Source {
            id,
            space_id: self.space,
            kind,
            privacy_class: privacy,
            deletion_unit_id: unit,
            created_by: self.owner,
            created_at: at,
            forgotten_at: None,
        };
        self.row(id, &source, sources::get_source(tx, scope, id), problems)?;
        let Some((version, items)) = self.version(&source, version_id, 1, asked, problems)? else {
            return Ok(None);
        };
        if deletion_unit_size(tx, unit)? != 0 {
            problems.push(format!("{unit} also holds an object"));
        }
        let conversation = match kind.is_conversation() {
            false => None,
            true => {
                let Some(id) = nth(&e.subject_ids, 3) else {
                    return Ok(None);
                };
                let expected = Conversation {
                    id,
                    source_id: source.id,
                    space_id: self.space,
                    created_by: self.owner,
                    created_at: at,
                };
                let now = sources::get_conversation(tx, scope, id);
                self.row(id, &expected, now, problems)?;
                Some(id)
            }
        };
        let mut subjects = vec![id.into(), unit.into(), version_id.into()];
        subjects.extend(conversation.map(AnyId::from));
        let mut metadata = captured(&version);
        metadata.insert("space_id".into(), json!(self.space));
        metadata.insert("privacy_class".into(), json!(privacy));
        metadata.insert("kind".into(), json!(kind));
        let effect = Effect {
            event: "source.captured",
            subjects,
            inputs: vec![],
            results: texts(&version),
            metadata: metadata.into(),
            answer: json!({"source_id": id, "deletion_unit_id": unit,
                           "source_version_id": version_id,
                           "conversation_id": conversation, "privacy_class": privacy}),
            // the unit and its key, the texts, the source and its version,
            // and the conversation
            rows: 4 + items.len() + usize::from(conversation.is_some()),
        };
        Ok(Some(CapturedSource {
            effect,
            source,
            version,
            conversation,
            items,
        }))
    }

    /// The effect of `source.updated`, as [`Spec::captured`], with the
    /// version and content rows it must have made.
    pub(super) fn updated(
        &self,
        source: &Source,
        ordinal: u32,
        asked: &NewVersion<'_>,
        problems: &mut Vec<String>,
    ) -> Result<Option<(Effect, SourceVersion, Vec<ItemRow>)>, StorageError> {
        let Some(id) = nth(&self.e.subject_ids, 1) else {
            return Ok(None);
        };
        let Some((version, items)) = self.version(source, id, ordinal, asked, problems)? else {
            return Ok(None);
        };
        let effect = Effect {
            event: "source.updated",
            subjects: vec![source.id.into(), id.into()],
            inputs: vec![],
            results: texts(&version),
            metadata: captured(&version).into(),
            answer: json!({"source_id": source.id, "source_version_id": id,
                           "ordinal": ordinal}),
            rows: 1 + items.len(),
        };
        Ok(Some((effect, version, items)))
    }

    /// The effect of `message.added`, as [`Spec::captured`], with the content
    /// row it must have made.
    pub(super) fn message(
        &self,
        source: &Source,
        ordinal: u32,
        asked: &NewMessage<'_>,
        problems: &mut Vec<String>,
    ) -> Result<Option<(Effect, ItemRow)>, StorageError> {
        let e = self.e;
        let (Some(id), Some(content_id)) = (nth(&e.subject_ids, 0), nth(&e.result_refs, 0)) else {
            return Ok(None);
        };
        let item = self.text(source, content_id, asked.text.as_bytes(), problems)?;
        let expected = Message {
            id,
            conversation_id: asked.conversation_id,
            source_id: source.id,
            space_id: self.space,
            source_version_id: asked.source_version_id,
            ordinal,
            parent: asked.parent,
            role: asked.role,
            sent_at: asked.sent_at,
            content_id,
            created_by: self.owner,
            created_at: e.recorded_at,
        };
        let now = sources::get_message(self.tx, self.scope, id);
        self.row(id, &expected, now, problems)?;
        let mut metadata = json!({"ordinal": ordinal, "role": asked.role});
        if let Some(at) = asked.sent_at {
            metadata["sent_at"] = json!(at);
        }
        let effect = Effect {
            event: "message.added",
            subjects: vec![
                id.into(),
                asked.conversation_id.into(),
                asked.source_version_id.into(),
            ],
            inputs: asked.parent.iter().map(|p| (*p).into()).collect(),
            results: vec![content_id.into()],
            metadata,
            answer: json!({"message_id": id, "conversation_id": asked.conversation_id,
                           "ordinal": ordinal}),
            rows: 2,
        };
        Ok(Some((effect, item)))
    }

    /// The command's effect, with the rows checked on the way; `None` when
    /// the event or the rows before do not name what the command needs.
    fn effect(
        &self,
        w: &Write,
        before: &Before,
        problems: &mut Vec<String>,
    ) -> Result<Option<Effect>, StorageError> {
        let (tx, scope, e, at) = (self.tx, self.scope, self.e, self.e.recorded_at);
        if let Some(s) = &before.source
            && s.forgotten_at.is_some()
        {
            problems.push(format!("{} was already forgotten", s.id));
        }
        match w {
            Write::Capture {
                kind,
                privacy,
                version,
            } => {
                let asked = version.new_version(self.owner, at);
                let Some(mut made) = self.captured(*kind, *privacy, &asked, problems)? else {
                    return Ok(None);
                };
                made.items.sort_by_key(|i| i.id);
                rows(tx, &live_unit(&made.source), &made.items, problems)?;
                // its first content gives the space a key
                made.effect.rows += usize::from(!before.space_key);
                Ok(Some(made.effect))
            }
            Write::Update { version, .. } => {
                let Some(source) = &before.source else {
                    return Ok(None);
                };
                let asked = version.new_version(self.owner, at);
                let made = self.updated(source, before.count + 1, &asked, problems)?;
                Ok(made.map(|(effect, ..)| effect))
            }
            Write::AddMessage {
                conversation,
                found_in,
                parent,
                role,
                sent_at,
                text,
            } => {
                let Some(source) = &before.source else {
                    return Ok(None);
                };
                let asked = NewMessage {
                    conversation_id: *conversation,
                    source_version_id: *found_in,
                    parent: *parent,
                    role: *role,
                    sent_at: *sent_at,
                    text,
                    created_by: self.owner,
                };
                let made = self.message(source, before.count + 1, &asked, problems)?;
                Ok(made.map(|(effect, _)| effect))
            }
            Write::CreateSpan { of, start, end } => {
                let (Some(source), Some(id)) = (&before.source, nth(&e.subject_ids, 0)) else {
                    return Ok(None);
                };
                let expected = SourceSpan {
                    id,
                    source_id: source.id,
                    space_id: self.space,
                    target: *of,
                    start: *start,
                    end: *end,
                    created_by: self.owner,
                    created_at: at,
                };
                self.row(id, &expected, sources::get_span(tx, scope, id), problems)?;
                // it must point at a passage that is there
                let reader = Reader {
                    tx,
                    scope,
                    content: self.store,
                };
                reader.read_span(id).map_err(source_failure)?;
                Ok(Some(Effect {
                    event: "span.created",
                    subjects: vec![id.into(), target_id(*of)],
                    inputs: vec![],
                    results: vec![id.into()],
                    metadata: json!({"start": start, "end": end}),
                    answer: json!({"source_span_id": id, "source_id": source.id}),
                    rows: 1,
                }))
            }
        }
    }
}
