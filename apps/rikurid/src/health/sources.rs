//! Sources, versions, conversations, messages and spans against the ledger
//! (S01.02), in both directions. Their events also say which encrypted items
//! they stored, which `content.rs` compares. When a source was forgotten is
//! its deletion unit's history, compared there. An import's event says how
//! many of the others it caused, and it must have caused exactly those.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::str::FromStr;

use rikuri_content::ItemRow;
use rikuri_domain::{
    AnyId, ContentId, ConversationId, EventId, IdError, MessageId, SourceId, SourceSpanId,
    SourceVersionId, Timestamp,
};
use rikuri_ledger::Event;
use rikuri_sources::{
    AuditRow, Conversation, Message, Source, SourceIdentity, SourceSpan, SourceVersion, SpanTarget,
};
use rikuri_storage::{StorageError, Tx};

use super::content::{ContentHistory, compare};
use crate::candidate::source_failure;

/// The rows the ledger's events add up to.
#[derive(Default)]
pub(super) struct SourceHistory {
    sources: BTreeMap<SourceId, Source>,
    versions: BTreeMap<SourceVersionId, SourceVersion>,
    conversations: BTreeMap<ConversationId, Conversation>,
    messages: BTreeMap<MessageId, Message>,
    spans: BTreeMap<SourceSpanId, SourceSpan>,
    identities: BTreeMap<SourceId, SourceIdentity>,
    /// The events each import says it caused and that have not come yet.
    owed: BTreeMap<EventId, BTreeMap<&'static str, u64>>,
    /// How many versions and messages there are so far.
    version_count: BTreeMap<SourceId, u32>,
    message_count: BTreeMap<ConversationId, u32>,
}

/// The `n`th ID of `ids`, if it is of the kind wanted.
fn nth<T: FromStr<Err = IdError>>(ids: &[AnyId], n: usize) -> Option<T> {
    ids.get(n)?.downcast().ok()
}

fn text<'a>(e: &'a Event, field: &str) -> Option<&'a str> {
    e.metadata.get(field)?.as_str()
}

fn time(e: &Event, field: &str) -> Option<Timestamp> {
    e.metadata.get(field)?.as_i64().map(Timestamp)
}

fn number(e: &Event, field: &str) -> Option<u64> {
    e.metadata.get(field)?.as_u64()
}

/// Adds a row under a new ID.
fn fresh<K: Ord, V>(rows: &mut BTreeMap<K, V>, id: K, row: V) -> Option<()> {
    rows.insert(id, row).is_none().then_some(())
}

/// Counts one more, which must be number `ordinal`.
fn next<K: Ord>(counts: &mut BTreeMap<K, u32>, of: K, ordinal: u32) -> Option<()> {
    let n = counts.entry(of).or_default();
    *n += 1;
    (*n == ordinal).then_some(())
}

impl SourceHistory {
    /// Applies `e` if it is a source event. An event that cannot follow the
    /// ones before it is a problem.
    pub(super) fn apply(
        &mut self,
        e: &Event,
        content: &mut ContentHistory,
        problems: &mut Vec<String>,
    ) {
        let ours = ["source.", "message.", "span.", "import."];
        let is_ours = ours.iter().any(|p| e.event_type.starts_with(p));
        if is_ours && (self.owe(e).is_none() || self.step(e, content).is_none()) {
            problems.push(format!(
                "{} event {} does not follow from the events before it",
                e.event_type, e.event_id
            ));
        }
    }

    /// Whether an import caused `e`: such events share its key, and are
    /// counted instead.
    pub(super) fn is_part(&self, e: &Event) -> bool {
        e.caused_by.is_some_and(|c| self.owed.contains_key(&c))
    }

    /// Takes `e` off what its import still owes. Only an import causes source
    /// events, and only an import identifies a source.
    fn owe(&mut self, e: &Event) -> Option<()> {
        let Some(cause) = e.caused_by else {
            return (e.event_type != "source.identified").then_some(());
        };
        let left = self.owed.get_mut(&cause)?.get_mut(e.event_type.as_str())?;
        *left = left.checked_sub(1)?;
        Some(())
    }

    fn step(&mut self, e: &Event, content: &mut ContentHistory) -> Option<()> {
        match e.event_type.as_str() {
            "source.captured" => {
                let source = Source {
                    id: nth(&e.subject_ids, 0)?,
                    space_id: text(e, "space_id")?.parse().ok()?,
                    kind: text(e, "kind")?.parse().ok()?,
                    privacy_class: text(e, "privacy_class")?.parse().ok()?,
                    deletion_unit_id: nth(&e.subject_ids, 1)?,
                    created_by: e.actor_id,
                    created_at: e.recorded_at,
                    forgotten_at: None,
                };
                content.new_unit(source.deletion_unit_id, source.space_id, e)?;
                self.version(e, nth(&e.subject_ids, 2)?, &source, content)?;
                if source.kind.is_conversation() {
                    let id = nth(&e.subject_ids, 3)?;
                    let conversation = Conversation {
                        id,
                        source_id: source.id,
                        space_id: source.space_id,
                        created_by: e.actor_id,
                        created_at: e.recorded_at,
                    };
                    fresh(&mut self.conversations, id, conversation)?;
                }
                fresh(&mut self.sources, source.id, source)
            }
            "import.completed" => {
                let created = number(e, "created")?;
                let caused = BTreeMap::from([
                    ("source.captured", created),
                    ("source.identified", created),
                    ("source.updated", number(e, "updated")?),
                    ("message.added", number(e, "messages")?),
                ]);
                fresh(&mut self.owed, e.event_id, caused)
            }
            "source.identified" => {
                let source = self.sources.get(&nth(&e.subject_ids, 0)?)?.clone();
                let identity = SourceIdentity {
                    source_id: source.id,
                    space_id: source.space_id,
                    external_content_id: nth(&e.result_refs, 0)?,
                };
                store(e, identity.external_content_id, &source, content)?;
                fresh(&mut self.identities, source.id, identity)
            }
            "source.updated" => {
                let source = self.sources.get(&nth(&e.subject_ids, 0)?)?.clone();
                self.version(e, nth(&e.subject_ids, 1)?, &source, content)
            }
            "message.added" => {
                let conversation_id = nth(&e.subject_ids, 1)?;
                let source_id = self.conversations.get(&conversation_id)?.source_id;
                let source = self.sources.get(&source_id)?.clone();
                let source_version_id = nth(&e.subject_ids, 2)?;
                let parent: Option<MessageId> = match e.input_refs.first() {
                    Some(p) => Some(p.downcast().ok()?),
                    None => None,
                };
                let linked = self.versions.get(&source_version_id)?.source_id == source_id
                    && match parent {
                        Some(p) => self.messages.get(&p)?.conversation_id == conversation_id,
                        None => true,
                    };
                let ordinal = u32::try_from(number(e, "ordinal")?).ok()?;
                next(&mut self.message_count, conversation_id, ordinal)?;
                let message = Message {
                    id: nth(&e.subject_ids, 0)?,
                    conversation_id,
                    source_id,
                    space_id: source.space_id,
                    source_version_id,
                    ordinal,
                    parent,
                    role: text(e, "role")?.parse().ok()?,
                    sent_at: time(e, "sent_at"),
                    content_id: nth(&e.result_refs, 0)?,
                    created_by: e.actor_id,
                    created_at: e.recorded_at,
                };
                store(e, message.content_id, &source, content)?;
                fresh(&mut self.messages, message.id, message)?;
                linked.then_some(())
            }
            "span.created" => {
                let (id, of) = (nth(&e.subject_ids, 0)?, e.subject_ids.get(1)?);
                let (target, source_id) = if let Ok(m) = of.downcast() {
                    (SpanTarget::Message(m), self.messages.get(&m)?.source_id)
                } else {
                    let v = of.downcast().ok()?;
                    (SpanTarget::Version(v), self.versions.get(&v)?.source_id)
                };
                let source = self.sources.get(&source_id)?;
                let span = SourceSpan {
                    id,
                    source_id,
                    space_id: source.space_id,
                    target,
                    start: number(e, "start")?,
                    end: number(e, "end")?,
                    created_by: e.actor_id,
                    created_at: e.recorded_at,
                };
                let readable = content.is_live(source.deletion_unit_id);
                fresh(&mut self.spans, id, span)?;
                readable.then_some(())
            }
            _ => None,
        }
    }

    /// The version of `source` that `e` captured, with its texts.
    fn version(
        &mut self,
        e: &Event,
        id: SourceVersionId,
        source: &Source,
        content: &mut ContentHistory,
    ) -> Option<()> {
        let ordinal = u32::try_from(number(e, "ordinal")?).ok()?;
        next(&mut self.version_count, source.id, ordinal)?;
        let version = SourceVersion {
            id,
            source_id: source.id,
            space_id: source.space_id,
            ordinal,
            content_id: nth(&e.result_refs, 0)?,
            title_content_id: match e.result_refs.get(1) {
                Some(t) => Some(t.downcast().ok()?),
                None => None,
            },
            importer: text(e, "importer").map(str::to_owned),
            captured_at: time(e, "captured_at")?,
            created_by: e.actor_id,
            created_at: e.recorded_at,
        };
        store(e, version.content_id, source, content)?;
        if let Some(title) = version.title_content_id {
            store(e, title, source, content)?;
        }
        fresh(&mut self.versions, id, version)
    }

    /// Compares every stored row with the row its events add up to.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        rikuri_sources::audit(tx, |stored| match stored {
            AuditRow::Source(now) => {
                let expected = self.sources.remove(&now.id).map(|s| Source {
                    forgotten_at: now.forgotten_at,
                    ..s
                });
                compare(now.id, expected, &now, problems);
            }
            AuditRow::Version(now) => {
                compare(now.id, self.versions.remove(&now.id), &now, problems);
            }
            AuditRow::Conversation(now) => {
                compare(now.id, self.conversations.remove(&now.id), &now, problems);
            }
            AuditRow::Message(now) => {
                compare(now.id, self.messages.remove(&now.id), &now, problems);
            }
            AuditRow::Span(now) => compare(now.id, self.spans.remove(&now.id), &now, problems),
        })
        .map_err(source_failure)?;
        rikuri_sources::audit_identities(tx, |now| {
            let id = format!("the external ID of {}", now.source_id);
            let expected = self.identities.remove(&now.source_id);
            compare(id, expected, &now, problems);
        })
        .map_err(source_failure)?;
        for (import, owed) in &self.owed {
            if owed.values().any(|n| *n > 0) {
                problems.push(format!(
                    "import event {import} says it caused more events than the ledger has"
                ));
            }
        }
        for id in self.identities.keys() {
            problems.push(format!(
                "the ledger created the external ID of {id}, which does not exist"
            ));
        }
        let mut missing = |id: &dyn Display| {
            problems.push(format!("the ledger created {id}, which does not exist"));
        };
        self.sources.keys().for_each(|id| missing(id));
        self.versions.keys().for_each(|id| missing(id));
        self.conversations.keys().for_each(|id| missing(id));
        self.messages.keys().for_each(|id| missing(id));
        self.spans.keys().for_each(|id| missing(id));
        Ok(())
    }
}

/// `e` stored content `id` of `source`.
fn store(e: &Event, id: ContentId, source: &Source, content: &mut ContentHistory) -> Option<()> {
    content.new_item(ItemRow {
        id,
        deletion_unit_id: source.deletion_unit_id,
        space_id: source.space_id,
        created_by: e.actor_id,
        privacy_class: source.privacy_class,
        created_at: e.recorded_at,
        erased: false,
    })
}
