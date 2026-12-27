//! Source operations. Each runs inside the caller's `Store::write` or
//! `Store::read` transaction and takes the caller's [`SpaceScope`]; nothing
//! here reads or writes a row outside that scope.

use std::fmt::Display;
use std::str::FromStr;

use rikuri_content::{ContentError, ContentStore, NewContent};
use rikuri_domain::{
    ActorId, ContentId, ContentRef, ConversationId, DeletionUnitId, IdSource, MessageId, Origin,
    PrivacyClass, Provenance, SourceId, SourceSpanId, SourceVersionId, SpaceId, Timestamp, bounded,
    is_importer_tag, is_title,
};
use rikuri_knowledge::SpaceScope;
use rikuri_storage::Tx;
use rikuri_storage::rusqlite::{Row, params};
use zeroize::Zeroizing;

use crate::{
    Captured, Conversation, MAX_IMPORTER_CHARS, MAX_TITLE_CHARS, Message, NewMessage, NewSource,
    NewSpan, NewVersion, Opened, Source, SourceError, SourceKind, SourceSpan, SourceVersion,
    SpanTarget,
};

/// The span locator this build writes: a character range in text.
const TEXT_LOCATOR: i64 = 1;

// ------------------------------------------------------------ decoding

pub(crate) fn parsed<T>(r: &Row<'_>, column: &str) -> Result<T, SourceError>
where
    T: FromStr,
    T::Err: Display,
{
    decode(column, &r.get::<_, String>(column)?)
}

fn parsed_opt<T>(r: &Row<'_>, column: &str) -> Result<Option<T>, SourceError>
where
    T: FromStr,
    T::Err: Display,
{
    r.get::<_, Option<String>>(column)?
        .map(|text| decode(column, &text))
        .transpose()
}

fn decode<T>(column: &str, text: &str) -> Result<T, SourceError>
where
    T: FromStr,
    T::Err: Display,
{
    text.parse()
        .map_err(|e: T::Err| SourceError::Corrupt(format!("{column}: {}", bounded(&e.to_string()))))
}

fn number<T: TryFrom<i64>>(r: &Row<'_>, column: &str) -> Result<T, SourceError> {
    let value: i64 = r.get(column)?;
    T::try_from(value)
        .map_err(|_| SourceError::Corrupt(format!("{column} {value} is out of range")))
}

fn time(r: &Row<'_>, column: &str) -> Result<Timestamp, SourceError> {
    Ok(Timestamp(r.get(column)?))
}

fn time_opt(r: &Row<'_>, column: &str) -> Result<Option<Timestamp>, SourceError> {
    Ok(r.get::<_, Option<i64>>(column)?.map(Timestamp))
}

fn source_row(r: &Row<'_>) -> Result<Source, SourceError> {
    Ok(Source {
        id: parsed(r, "source_id")?,
        space_id: parsed(r, "space_id")?,
        kind: parsed(r, "kind")?,
        privacy_class: parsed(r, "privacy_class")?,
        deletion_unit_id: parsed(r, "deletion_unit_id")?,
        created_by: parsed(r, "created_by")?,
        created_at: time(r, "created_at_ms")?,
        forgotten_at: time_opt(r, "forgotten_at_ms")?,
    })
}

fn version_row(r: &Row<'_>) -> Result<SourceVersion, SourceError> {
    Ok(SourceVersion {
        id: parsed(r, "source_version_id")?,
        source_id: parsed(r, "source_id")?,
        space_id: parsed(r, "space_id")?,
        ordinal: number(r, "ordinal")?,
        content_id: parsed(r, "content_id")?,
        title_content_id: parsed_opt(r, "title_content_id")?,
        importer: r.get("importer")?,
        captured_at: time(r, "captured_at_ms")?,
        created_by: parsed(r, "created_by")?,
        created_at: time(r, "created_at_ms")?,
    })
}

fn conversation_row(r: &Row<'_>) -> Result<Conversation, SourceError> {
    Ok(Conversation {
        id: parsed(r, "conversation_id")?,
        source_id: parsed(r, "source_id")?,
        space_id: parsed(r, "space_id")?,
        created_by: parsed(r, "created_by")?,
        created_at: time(r, "created_at_ms")?,
    })
}

fn message_row(r: &Row<'_>) -> Result<Message, SourceError> {
    Ok(Message {
        id: parsed(r, "message_id")?,
        conversation_id: parsed(r, "conversation_id")?,
        source_id: parsed(r, "source_id")?,
        space_id: parsed(r, "space_id")?,
        source_version_id: parsed(r, "source_version_id")?,
        ordinal: number(r, "ordinal")?,
        parent: parsed_opt(r, "parent_message_id")?,
        role: parsed(r, "role")?,
        sent_at: time_opt(r, "sent_at_ms")?,
        content_id: parsed(r, "content_id")?,
        created_by: parsed(r, "created_by")?,
        created_at: time(r, "created_at_ms")?,
    })
}

fn span_row(r: &Row<'_>) -> Result<SourceSpan, SourceError> {
    let target = match (
        parsed_opt(r, "message_id")?,
        parsed_opt(r, "source_version_id")?,
    ) {
        (Some(m), None) => SpanTarget::Message(m),
        (None, Some(v)) => SpanTarget::Version(v),
        _ => {
            return Err(SourceError::Corrupt(
                "a span must point into exactly one of a message and a version".into(),
            ));
        }
    };
    Ok(SourceSpan {
        id: parsed(r, "source_span_id")?,
        source_id: parsed(r, "source_id")?,
        space_id: parsed(r, "space_id")?,
        target,
        start: number(r, "start_char")?,
        end: number(r, "end_char")?,
        created_by: parsed(r, "created_by")?,
        created_at: time(r, "created_at_ms")?,
    })
}

// ------------------------------------------------------------- lookups

const SOURCES: &str = "SELECT source.*, content_unit.forgotten_at_ms
     FROM source LEFT JOIN content_unit USING (deletion_unit_id)";

/// The one row `sql` finds for `id`, if its space is in the scope. A row of
/// another space answers like a missing one.
fn find<T>(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    kind: &'static str,
    sql: &str,
    id: &dyn Display,
    decode: fn(&Row<'_>) -> Result<T, SourceError>,
) -> Result<T, SourceError> {
    let mut stmt = tx.prepare(sql)?;
    let mut rows = stmt.query(params![id.to_string()])?;
    if let Some(r) = rows.next()?
        && scope.contains(parsed(r, "space_id")?)
    {
        return decode(r);
    }
    Err(SourceError::NotFound { kind })
}

/// The rows of `sql`, whose parameters are a space, the ID to start after
/// and a limit, over every space of the scope, in ID order.
fn page<T, I: Ord + Display>(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    sql: &str,
    after: Option<I>,
    limit: u32,
    decode: fn(&Row<'_>) -> Result<T, SourceError>,
    id: fn(&T) -> I,
) -> Result<Vec<T>, SourceError> {
    let after = after.map(|a| a.to_string()).unwrap_or_default();
    let mut out = Vec::new();
    for space in scope.spaces() {
        let mut stmt = tx.prepare(sql)?;
        let mut rows = stmt.query(params![space.to_string(), after, limit])?;
        while let Some(r) = rows.next()? {
            out.push(decode(r)?);
        }
    }
    out.sort_by_key(id);
    out.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(out)
}

/// A source of the scope.
pub fn get_source(tx: &Tx<'_>, scope: &SpaceScope, id: SourceId) -> Result<Source, SourceError> {
    let sql = format!("{SOURCES} WHERE source_id = ?1");
    find(tx, scope, "source", &sql, &id, source_row)
}

/// The source of the scope whose text `unit` holds, if it holds one's.
pub fn source_of_unit(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    unit: DeletionUnitId,
) -> Result<Option<Source>, SourceError> {
    let sql = format!("{SOURCES} WHERE source.deletion_unit_id = ?1");
    match find(tx, scope, "source", &sql, &unit, source_row) {
        Ok(source) => Ok(Some(source)),
        Err(SourceError::NotFound { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Up to `limit` sources of the scope after `after`, oldest ID first.
/// Forgotten ones are listed too, marked as such.
pub fn list_sources(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    after: Option<SourceId>,
    limit: u32,
) -> Result<Vec<Source>, SourceError> {
    let sql = format!(
        "{SOURCES} WHERE source.space_id = ?1 AND source_id > ?2 ORDER BY source_id LIMIT ?3"
    );
    page(tx, scope, &sql, after, limit, source_row, |s| s.id)
}

/// A captured version of the scope.
pub fn get_version(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: SourceVersionId,
) -> Result<SourceVersion, SourceError> {
    let sql = "SELECT * FROM source_version WHERE source_version_id = ?1";
    find(tx, scope, "source version", sql, &id, version_row)
}

/// Every version of a source, oldest first.
pub fn versions(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    source: SourceId,
) -> Result<Vec<SourceVersion>, SourceError> {
    get_source(tx, scope, source)?;
    let mut stmt =
        tx.prepare("SELECT * FROM source_version WHERE source_id = ?1 ORDER BY ordinal")?;
    let mut rows = stmt.query(params![source.to_string()])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(version_row(r)?);
    }
    Ok(out)
}

/// A conversation of the scope.
pub fn get_conversation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConversationId,
) -> Result<Conversation, SourceError> {
    let sql = "SELECT * FROM conversation WHERE conversation_id = ?1";
    find(tx, scope, "conversation", sql, &id, conversation_row)
}

/// The conversation a source holds.
pub fn conversation_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    source: SourceId,
) -> Result<Conversation, SourceError> {
    let sql = "SELECT * FROM conversation WHERE source_id = ?1";
    find(tx, scope, "conversation", sql, &source, conversation_row)
}

/// Up to `limit` conversations of the scope after `after`, oldest ID first.
pub fn list_conversations(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    after: Option<ConversationId>,
    limit: u32,
) -> Result<Vec<Conversation>, SourceError> {
    let sql = "SELECT * FROM conversation WHERE space_id = ?1 AND conversation_id > ?2
         ORDER BY conversation_id LIMIT ?3";
    page(tx, scope, sql, after, limit, conversation_row, |c| c.id)
}

/// A message of the scope.
pub fn get_message(tx: &Tx<'_>, scope: &SpaceScope, id: MessageId) -> Result<Message, SourceError> {
    let sql = "SELECT * FROM message WHERE message_id = ?1";
    find(tx, scope, "message", sql, &id, message_row)
}

/// Up to `limit` messages of a conversation whose ordinal is above `after`,
/// in order. Start with 0.
pub fn list_messages(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    conversation: ConversationId,
    after: u32,
    limit: u32,
) -> Result<Vec<Message>, SourceError> {
    get_conversation(tx, scope, conversation)?;
    let mut stmt = tx.prepare(
        "SELECT * FROM message WHERE conversation_id = ?1 AND ordinal > ?2
         ORDER BY ordinal LIMIT ?3",
    )?;
    let mut rows = stmt.query(params![conversation.to_string(), after, limit])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(message_row(r)?);
    }
    Ok(out)
}

/// How many messages a conversation has: also the ordinal of its last one.
pub fn message_count(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    conversation: ConversationId,
) -> Result<u32, SourceError> {
    get_conversation(tx, scope, conversation)?;
    Ok(tx.query_row(
        "SELECT COALESCE(max(ordinal), 0) FROM message WHERE conversation_id = ?1",
        params![conversation.to_string()],
        |r| r.get(0),
    )?)
}

/// A span of the scope.
pub fn get_span(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: SourceSpanId,
) -> Result<SourceSpan, SourceError> {
    let sql = "SELECT * FROM source_span WHERE source_span_id = ?1";
    find(tx, scope, "span", sql, &id, span_row)
}

/// Every span of a source of the scope, oldest ID first.
pub fn spans_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    source: SourceId,
) -> Result<Vec<SourceSpan>, SourceError> {
    let source = get_source(tx, scope, source)?;
    let mut stmt =
        tx.prepare("SELECT * FROM source_span WHERE source_id = ?1 ORDER BY source_span_id")?;
    let mut rows = stmt.query(params![source.id.to_string()])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(span_row(r)?);
    }
    Ok(out)
}

/// Which text of a source, or of none, a [`TextRow`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOf {
    Message(MessageId),
    /// The original of a note's latest version. A chat's is its export's own
    /// format; its messages are its text.
    Original(SourceVersionId),
    /// The title of a source's latest version.
    Title(SourceVersionId),
    /// Content stored by itself, of no source.
    Loose,
}

/// Where a text of the scope that can still be read is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRow {
    pub of: TextOf,
    pub content_id: ContentId,
    pub deletion_unit_id: DeletionUnitId,
}

/// Gives each current text of `space` that is not forgotten to `each`,
/// without reading it: for search. A space outside the scope has none.
pub fn current_texts(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    space: SpaceId,
    mut each: impl FnMut(TextRow),
) -> Result<(), SourceError> {
    if !scope.contains(space) {
        return Ok(());
    }
    let live = "JOIN content_unit u ON u.deletion_unit_id = s.deletion_unit_id
                                   AND u.forgotten_at_ms IS NULL";
    let mut stmt = tx.prepare(&format!(
        "SELECT m.message_id, m.content_id, s.deletion_unit_id
         FROM source s {live} JOIN conversation c USING (source_id)
         JOIN message m ON m.conversation_id = c.conversation_id
         WHERE s.space_id = ?1"
    ))?;
    let mut rows = stmt.query(params![space.to_string()])?;
    while let Some(r) = rows.next()? {
        each(TextRow {
            of: TextOf::Message(parsed(r, "message_id")?),
            content_id: parsed(r, "content_id")?,
            deletion_unit_id: parsed(r, "deletion_unit_id")?,
        });
    }
    let mut stmt = tx.prepare(&format!(
        "SELECT s.kind, s.deletion_unit_id, v.source_version_id, v.content_id, v.title_content_id
         FROM source s {live} JOIN source_version v ON v.source_id = s.source_id
              AND v.ordinal = (SELECT max(ordinal) FROM source_version
                               WHERE source_id = s.source_id)
         WHERE s.space_id = ?1"
    ))?;
    let mut rows = stmt.query(params![space.to_string()])?;
    while let Some(r) = rows.next()? {
        let version = parsed(r, "source_version_id")?;
        let deletion_unit_id = parsed(r, "deletion_unit_id")?;
        if !parsed::<SourceKind>(r, "kind")?.is_conversation() {
            each(TextRow {
                of: TextOf::Original(version),
                content_id: parsed(r, "content_id")?,
                deletion_unit_id,
            });
        }
        if let Some(content_id) = parsed_opt(r, "title_content_id")? {
            each(TextRow {
                of: TextOf::Title(version),
                content_id,
                deletion_unit_id,
            });
        }
    }
    let mut stmt = tx.prepare(
        "SELECT i.content_id, i.deletion_unit_id
         FROM content_item i JOIN content_unit u USING (deletion_unit_id)
         WHERE i.space_id = ?1 AND u.forgotten_at_ms IS NULL
           AND NOT EXISTS (SELECT 1 FROM source s
                           WHERE s.deletion_unit_id = i.deletion_unit_id)
           -- what belongs to an object, such as a kept edit of a page, is
           -- not a text of its own
           AND NOT EXISTS (SELECT 1 FROM objects o
                           WHERE o.deletion_unit_id = i.deletion_unit_id)",
    )?;
    let mut rows = stmt.query(params![space.to_string()])?;
    while let Some(r) = rows.next()? {
        each(TextRow {
            of: TextOf::Loose,
            content_id: parsed(r, "content_id")?,
            deletion_unit_id: parsed(r, "deletion_unit_id")?,
        });
    }
    Ok(())
}

/// A row given to [`audit`].
#[derive(Debug)]
pub enum AuditRow {
    Source(Source),
    Version(SourceVersion),
    Conversation(Conversation),
    Message(Message),
    Span(SourceSpan),
}

/// Gives every row of every space to `each`: for the daemon's check of state
/// against history.
pub fn audit(tx: &Tx<'_>, mut each: impl FnMut(AuditRow)) -> Result<(), SourceError> {
    type Decode = fn(&Row<'_>) -> Result<AuditRow, SourceError>;
    let tables: [(&str, Decode); 5] = [
        (SOURCES, |r| source_row(r).map(AuditRow::Source)),
        ("SELECT * FROM source_version", |r| {
            version_row(r).map(AuditRow::Version)
        }),
        ("SELECT * FROM conversation", |r| {
            conversation_row(r).map(AuditRow::Conversation)
        }),
        ("SELECT * FROM message", |r| {
            message_row(r).map(AuditRow::Message)
        }),
        ("SELECT * FROM source_span", |r| {
            span_row(r).map(AuditRow::Span)
        }),
    ];
    for (sql, decode) in tables {
        let mut stmt = tx.prepare(sql)?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            each(decode(r)?);
        }
    }
    Ok(())
}

// -------------------------------------------------------------- writes

/// What a write needs besides its input: the caller's transaction, scope and
/// encrypted content, and the ID source and time to use.
#[derive(Clone, Copy)]
pub struct Writer<'a, 'c> {
    pub tx: &'a Tx<'c>,
    pub scope: &'a SpaceScope,
    pub content: &'a ContentStore,
    pub ids: &'a dyn IdSource,
    pub now: Timestamp,
}

fn check_version(new: &NewVersion<'_>) -> Result<(), SourceError> {
    if let Some(title) = new.title
        && !is_title(title)
    {
        return Err(SourceError::Invalid(format!(
            "a title must be 1 to {MAX_TITLE_CHARS} characters, got {}",
            title.chars().count()
        )));
    }
    if let Some(tag) = new.importer
        && !is_importer_tag(tag)
    {
        return Err(SourceError::Invalid(format!(
            "an importer tag must be 1 to {MAX_IMPORTER_CHARS} characters of letters, digits and . _ : @ / -"
        )));
    }
    Ok(())
}

impl Writer<'_, '_> {
    /// Stores `bytes` as content of a source, with its labels.
    pub(crate) fn put(
        &self,
        space_id: SpaceId,
        deletion_unit_id: DeletionUnitId,
        privacy_class: PrivacyClass,
        created_by: ActorId,
        bytes: &[u8],
    ) -> Result<ContentId, SourceError> {
        let labels = NewContent {
            space_id,
            deletion_unit_id,
            created_by,
            privacy_class,
        };
        let stored = self
            .content
            .put(self.tx, self.ids, self.now, &labels, bytes)?;
        Ok(stored.content_id)
    }

    /// Creates a source, in a deletion unit of its own, with its first
    /// version.
    pub fn capture_source(
        &self,
        new: &NewSource,
        version: &NewVersion<'_>,
    ) -> Result<Captured, SourceError> {
        if !self.scope.contains(new.space_id) {
            return Err(SourceError::NotFound { kind: "space" });
        }
        check_version(version)?;
        let source = Source {
            id: SourceId::generate(self.ids)?,
            space_id: new.space_id,
            kind: new.kind,
            privacy_class: new.privacy_class,
            deletion_unit_id: DeletionUnitId::generate(self.ids)?,
            created_by: version.created_by,
            created_at: self.now,
            forgotten_at: None,
        };
        // the first content makes the deletion unit the source refers to
        let original = self.put(
            source.space_id,
            source.deletion_unit_id,
            source.privacy_class,
            version.created_by,
            version.original,
        )?;
        self.tx.execute(
            "INSERT INTO source (source_id, space_id, kind, privacy_class, deletion_unit_id,
                 created_by, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                source.id.to_string(),
                source.space_id.to_string(),
                source.kind.as_str(),
                source.privacy_class.as_str(),
                source.deletion_unit_id.to_string(),
                source.created_by.to_string(),
                source.created_at.millis(),
            ],
        )?;
        let version = self.insert_version(&source, 1, original, version)?;
        Ok(Captured { source, version })
    }

    /// Adds the next version of a source. Whether it differs from the last
    /// one is checked by [`Writer::import`].
    pub fn capture_version(
        &self,
        source: SourceId,
        new: &NewVersion<'_>,
    ) -> Result<SourceVersion, SourceError> {
        let source = get_source(self.tx, self.scope, source)?;
        check_version(new)?;
        let ordinal: u32 = self.tx.query_row(
            "SELECT count(*) + 1 FROM source_version WHERE source_id = ?1",
            params![source.id.to_string()],
            |r| r.get(0),
        )?;
        let original = self.put(
            source.space_id,
            source.deletion_unit_id,
            source.privacy_class,
            new.created_by,
            new.original,
        )?;
        self.insert_version(&source, ordinal, original, new)
    }

    fn insert_version(
        &self,
        source: &Source,
        ordinal: u32,
        original: ContentId,
        new: &NewVersion<'_>,
    ) -> Result<SourceVersion, SourceError> {
        let title = new
            .title
            .map(|t| {
                self.put(
                    source.space_id,
                    source.deletion_unit_id,
                    source.privacy_class,
                    new.created_by,
                    t.as_bytes(),
                )
            })
            .transpose()?;
        let version = SourceVersion {
            id: SourceVersionId::generate(self.ids)?,
            source_id: source.id,
            space_id: source.space_id,
            ordinal,
            content_id: original,
            title_content_id: title,
            importer: new.importer.map(str::to_owned),
            captured_at: new.captured_at,
            created_by: new.created_by,
            created_at: self.now,
        };
        self.tx.execute(
            "INSERT INTO source_version (source_version_id, source_id, space_id, ordinal,
                 content_id, title_content_id, importer, captured_at_ms, created_by, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                version.id.to_string(),
                version.source_id.to_string(),
                version.space_id.to_string(),
                version.ordinal,
                version.content_id.to_string(),
                version.title_content_id.map(|c| c.to_string()),
                version.importer,
                version.captured_at.millis(),
                version.created_by.to_string(),
                version.created_at.millis(),
            ],
        )?;
        Ok(version)
    }

    /// Creates the conversation a source holds. A source holds one.
    pub fn create_conversation(
        &self,
        source: SourceId,
        created_by: ActorId,
    ) -> Result<Conversation, SourceError> {
        let source = get_source(self.tx, self.scope, source)?;
        refuse_forgotten(&source)?;
        if !source.kind.is_conversation() {
            return Err(SourceError::Invalid(format!(
                "a {} holds no conversation",
                source.kind
            )));
        }
        match conversation_of(self.tx, self.scope, source.id) {
            Err(SourceError::NotFound { .. }) => {}
            Ok(_) => {
                return Err(SourceError::Invalid(
                    "this source already has its conversation".into(),
                ));
            }
            Err(e) => return Err(e),
        }
        let conversation = Conversation {
            id: ConversationId::generate(self.ids)?,
            source_id: source.id,
            space_id: source.space_id,
            created_by,
            created_at: self.now,
        };
        self.tx.execute(
            "INSERT INTO conversation (conversation_id, source_id, space_id, created_by, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                conversation.id.to_string(),
                conversation.source_id.to_string(),
                conversation.space_id.to_string(),
                conversation.created_by.to_string(),
                conversation.created_at.millis(),
            ],
        )?;
        Ok(conversation)
    }

    /// Adds the next message of a conversation.
    pub fn add_message(&self, new: &NewMessage<'_>) -> Result<Message, SourceError> {
        let conversation = get_conversation(self.tx, self.scope, new.conversation_id)?;
        let source = get_source(self.tx, self.scope, conversation.source_id)?;
        let version = get_version(self.tx, self.scope, new.source_version_id)?;
        if version.source_id != source.id {
            return Err(SourceError::Invalid(
                "the version is of another source than the conversation".into(),
            ));
        }
        if let Some(parent) = new.parent {
            let parent = get_message(self.tx, self.scope, parent)?;
            if parent.conversation_id != conversation.id {
                return Err(SourceError::Invalid(
                    "the parent message is in another conversation".into(),
                ));
            }
        }
        let ordinal = message_count(self.tx, self.scope, conversation.id)? + 1;
        let content_id = self.put(
            source.space_id,
            source.deletion_unit_id,
            source.privacy_class,
            new.created_by,
            new.text.as_bytes(),
        )?;
        let message = Message {
            id: MessageId::generate(self.ids)?,
            conversation_id: conversation.id,
            source_id: source.id,
            space_id: source.space_id,
            source_version_id: version.id,
            ordinal,
            parent: new.parent,
            role: new.role,
            sent_at: new.sent_at,
            content_id,
            created_by: new.created_by,
            created_at: self.now,
        };
        self.tx.execute(
            "INSERT INTO message (message_id, conversation_id, source_id, space_id,
                 source_version_id, ordinal, parent_message_id, role, sent_at_ms, content_id,
                 created_by, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                message.id.to_string(),
                message.conversation_id.to_string(),
                message.source_id.to_string(),
                message.space_id.to_string(),
                message.source_version_id.to_string(),
                message.ordinal,
                message.parent.map(|p| p.to_string()),
                message.role.as_str(),
                message.sent_at.map(Timestamp::millis),
                message.content_id.to_string(),
                message.created_by.to_string(),
                message.created_at.millis(),
            ],
        )?;
        Ok(message)
    }

    /// Records a span. The passage must exist, so the text is read to check.
    pub fn create_span(&self, new: &NewSpan) -> Result<SourceSpan, SourceError> {
        let reader = self.reader();
        let (source_id, space_id, text) = reader.target(new.target)?;
        passage(&text.bytes, new.start, new.end)?.ok_or_else(|| {
            SourceError::Invalid(format!(
                "characters {} to {} are not a passage of this text",
                new.start, new.end
            ))
        })?;
        let span = SourceSpan {
            id: SourceSpanId::generate(self.ids)?,
            source_id,
            space_id,
            target: new.target,
            start: new.start,
            end: new.end,
            created_by: new.created_by,
            created_at: self.now,
        };
        let (message, version) = match span.target {
            SpanTarget::Message(m) => (Some(m.to_string()), None),
            SpanTarget::Version(v) => (None, Some(v.to_string())),
        };
        self.tx.execute(
            "INSERT INTO source_span (source_span_id, source_id, space_id, message_id,
                 source_version_id, locator, start_char, end_char, created_by, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                span.id.to_string(),
                span.source_id.to_string(),
                span.space_id.to_string(),
                message,
                version,
                TEXT_LOCATOR,
                position(span.start)?,
                position(span.end)?,
                span.created_by.to_string(),
                span.created_at.millis(),
            ],
        )?;
        Ok(span)
    }

    pub(crate) fn reader(&self) -> Reader<'_, '_> {
        Reader {
            tx: self.tx,
            scope: self.scope,
            content: self.content,
        }
    }
}

fn position(at: u64) -> Result<i64, SourceError> {
    i64::try_from(at).map_err(|_| SourceError::Invalid("a position is too large".into()))
}

fn refuse_forgotten(source: &Source) -> Result<(), SourceError> {
    match source.forgotten_at {
        Some(_) => Err(ContentError::Forgotten {
            unit: source.deletion_unit_id,
        }
        .into()),
        None => Ok(()),
    }
}

// ------------------------------------------------------- reading text

/// Reads the text itself: the caller's transaction, scope and encrypted
/// content.
#[derive(Clone, Copy)]
pub struct Reader<'a, 'c> {
    pub tx: &'a Tx<'c>,
    pub scope: &'a SpaceScope,
    pub content: &'a ContentStore,
}

/// The bytes of characters `start..end` of `text`, or `None` if that is not
/// a non-empty range inside it.
fn passage(text: &[u8], start: u64, end: u64) -> Result<Option<&[u8]>, SourceError> {
    let text = std::str::from_utf8(text)
        .map_err(|_| SourceError::Invalid("this original is not text".into()))?;
    let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(end)) else {
        return Ok(None);
    };
    if start >= end {
        return Ok(None);
    }
    // where each character starts, and where the text ends
    let mut edges = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()));
    let from = edges.nth(start);
    let to = edges.nth(end - start - 1);
    Ok(from
        .zip(to)
        .and_then(|(from, to)| text.as_bytes().get(from..to)))
}

impl Reader<'_, '_> {
    /// Decrypts one content item of `source`, checking that it carries the
    /// source's labels.
    pub(crate) fn opened(
        &self,
        source: &Source,
        id: ContentId,
        by: ActorId,
        origin: Origin,
    ) -> Result<Opened, SourceError> {
        let labelled = rikuri_content::item(self.tx, id)?.is_some_and(|item| {
            item.deletion_unit_id == source.deletion_unit_id
                && item.space_id == source.space_id
                && item.privacy_class == source.privacy_class
                && item.created_by == by
        });
        if !labelled {
            return Err(SourceError::Corrupt(format!(
                "content {id} does not carry the labels of {}",
                source.id
            )));
        }
        let text = self.content.materialize(self.tx, source.space_id, id)?;
        Ok(Opened {
            bytes: Zeroizing::new(text.bytes().to_vec()),
            provenance: Provenance::new(origin, source.privacy_class)
                .with_source(source.id, None)
                .with_content(ContentRef {
                    content_id: id,
                    deletion_unit_id: source.deletion_unit_id,
                }),
        })
    }

    /// The original of a version, byte for byte.
    pub fn read_original(&self, id: SourceVersionId) -> Result<Opened, SourceError> {
        let version = get_version(self.tx, self.scope, id)?;
        let source = get_source(self.tx, self.scope, version.source_id)?;
        self.opened(
            &source,
            version.content_id,
            version.created_by,
            Origin::Imported,
        )
    }

    /// The title a version had, if it had one.
    pub fn read_title(&self, id: SourceVersionId) -> Result<Option<Opened>, SourceError> {
        let version = get_version(self.tx, self.scope, id)?;
        let source = get_source(self.tx, self.scope, version.source_id)?;
        version
            .title_content_id
            .map(|title| self.opened(&source, title, version.created_by, Origin::Imported))
            .transpose()
    }

    /// The text of a message.
    pub fn read_message(&self, id: MessageId) -> Result<Opened, SourceError> {
        let message = get_message(self.tx, self.scope, id)?;
        let source = get_source(self.tx, self.scope, message.source_id)?;
        self.opened(
            &source,
            message.content_id,
            message.created_by,
            message.role.origin(),
        )
    }

    /// The passage a span points at.
    pub fn read_span(&self, id: SourceSpanId) -> Result<Opened, SourceError> {
        let span = get_span(self.tx, self.scope, id)?;
        let (source_id, _, whole) = self.target(span.target)?;
        let bytes = passage(&whole.bytes, span.start, span.end)?.ok_or_else(|| {
            SourceError::Corrupt(format!("span {id} is outside the text it points into"))
        })?;
        Ok(Opened {
            bytes: Zeroizing::new(bytes.to_vec()),
            provenance: whole.provenance.clone().with_source(source_id, Some(id)),
        })
    }

    /// What a span points into: its source, space and whole text.
    fn target(&self, target: SpanTarget) -> Result<(SourceId, SpaceId, Opened), SourceError> {
        match target {
            SpanTarget::Message(id) => {
                let m = get_message(self.tx, self.scope, id)?;
                Ok((m.source_id, m.space_id, self.read_message(id)?))
            }
            SpanTarget::Version(id) => {
                let v = get_version(self.tx, self.scope, id)?;
                Ok((v.source_id, v.space_id, self.read_original(id)?))
            }
        }
    }
}
