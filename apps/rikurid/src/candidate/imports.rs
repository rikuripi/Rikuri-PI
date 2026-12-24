//! An import's exact effect (S01.03), checked before it commits, as
//! `sources.rs` does for one source: what each chat or note of the export
//! was before decides what may have happened to it, every row and text it
//! stored is read back, and nothing else was written.

use std::collections::{HashMap, VecDeque};

use rikuri_content::{self as content, ContentStore, ItemRow};
use rikuri_domain::{ActorId, ContentId, ConversationId, MessageId, SourceVersionId, SpaceId};
use rikuri_import::{Body, Candidate, CandidateMessage};
use rikuri_knowledge::SpaceScope;
use rikuri_ledger::Event;
use rikuri_sources::{self as sources, NewMessage, NewVersion, Reader, Source, SourceIdentity};
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx};
use serde_json::{Value, json};

use super::content::{content_failure, rows};
use super::knowledge::{Done, Effect, knowledge_failure};
use super::ledger_failure;
use super::sources::{Spec, live_unit, nth, source_failure};
use crate::entities::Owner;
use crate::kernel::imports::{Counts, Run, counted, holds, said};

/// One chat or note of the export, as Rikuri had it before.
#[derive(Default)]
struct Known {
    source: Option<Source>,
    /// Whether the last version is what the export has.
    same: bool,
    /// Whether the last version is newer than what the export has.
    older: bool,
    versions: u32,
    messages: u32,
    items: Vec<ItemRow>,
}

/// What an import finds, before it runs.
pub(crate) struct Before {
    owner: Option<(ActorId, SpaceId, SpaceScope)>,
    /// Whether the space had a key: its first content makes one.
    space_key: bool,
    /// One for each candidate, in order.
    known: Vec<Known>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Before {
    pub(crate) fn read(
        tx: &Tx<'_>,
        store: &ContentStore,
        run: &Run<'_>,
    ) -> Result<Before, StorageError> {
        let mut before = Before {
            owner: None,
            space_key: false,
            known: vec![],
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
        let reader = Reader {
            tx,
            scope: &scope,
            content: store,
        };
        for c in run.checked.candidates() {
            let mut known = Known {
                source: reader
                    .find_import(space, run.checked.kind(), &c.external_id)
                    .map_err(source_failure)?,
                ..Known::default()
            };
            if let Some(source) = &known.source
                && source.forgotten_at.is_none()
            {
                let versions = sources::versions(tx, &scope, source.id).map_err(source_failure)?;
                known.versions = count(versions.len());
                if let Some(last) = versions.last() {
                    known.same = holds(&reader, last.id, &c.original, c.title.as_deref())
                        .map_err(source_failure)?;
                    known.older = !known.same
                        && reader
                            .is_older(source.id, &run.checked, c)
                            .map_err(source_failure)?;
                }
                if source.kind.is_conversation() {
                    known.messages = sources::conversation_of(tx, &scope, source.id)
                        .and_then(|c| sources::message_count(tx, &scope, c.id))
                        .map_err(source_failure)?;
                }
                known.items =
                    content::items(tx, source.deletion_unit_id).map_err(content_failure)?;
            }
            before.known.push(known);
        }
        before.owner = Some((owner, space, scope));
        Ok(before)
    }
}

/// The problems with what import `run` wrote, appended and answers, against
/// its spec. Empty when they agree.
pub(crate) fn check(
    tx: &Tx<'_>,
    store: &ContentStore,
    run: &Run<'_>,
    before: &Before,
    done: &Done<'_>,
    answer: &Value,
) -> Result<Vec<String>, StorageError> {
    let appended = rikuri_ledger::after(tx, done.since).map_err(|e| ledger_failure(e, "events"))?;
    let Some((whole, parts)) = appended.split_first() else {
        return Ok(vec!["an import appended no event".into()]);
    };
    let Some((owner, space, scope)) = &before.owner else {
        return Ok(vec!["an import ran without a space".into()]);
    };
    let mut walk = Walk {
        tx,
        store,
        scope,
        owner: *owner,
        space: *space,
        key: done.key,
        whole,
        parts: parts.iter(),
        rows: 0,
        counts: Counts::default(),
        problems: vec![],
    };
    for (n, (candidate, known)) in run
        .checked
        .candidates()
        .iter()
        .zip(&before.known)
        .enumerate()
    {
        if walk.candidate(run, candidate, known)?.is_none() {
            walk.problems.push(format!(
                "the events do not name what importing item {n} could have written"
            ));
            return Ok(walk.problems);
        }
    }
    let (mut left, mut rows, counts) = (walk.parts, walk.rows, walk.counts);
    let mut problems = walk.problems;
    if let Some(e) = left.next() {
        problems.push(format!(
            "{} event {} is for nothing the export has",
            e.event_type, e.event_id
        ));
    }
    for id in &run.bring_back {
        let was_forgotten = |k: &Known| {
            let source = k.source.as_ref();
            source.is_some_and(|s| s.id == *id && s.forgotten_at.is_some())
        };
        if !before.known.iter().any(was_forgotten) {
            problems.push(format!("{id} was not there to bring back"));
        }
    }
    // its first content gives the space a key
    rows += usize::from(counts.created > 0 && !before.space_key);
    let effect = Effect {
        event: "import.completed",
        subjects: vec![(*space).into()],
        inputs: run.bring_back.iter().map(|s| (*s).into()).collect(),
        results: vec![],
        metadata: said(run, *space, whole.recorded_at, &counts),
        answer: counted(json!({"importer": run.checked.tag()}), &counts),
        rows,
    };
    effect.compare_event(*owner, whole, done.key, None, &mut problems);
    effect.compare_answer(appended.len(), whole.event_id, done, answer, &mut problems);
    Ok(problems)
}

/// A message an import stored: its ID, the one it follows, and what the
/// export says.
type NewOne<'m> = (MessageId, (Option<MessageId>, &'m CandidateMessage<'m>));

/// Goes through the export and the events side by side.
struct Walk<'a, 't> {
    tx: &'a Tx<'t>,
    store: &'a ContentStore,
    scope: &'a SpaceScope,
    owner: ActorId,
    space: SpaceId,
    key: &'a str,
    whole: &'a Event,
    /// The events not yet accounted for.
    parts: std::slice::Iter<'a, Event>,
    rows: usize,
    counts: Counts,
    problems: Vec<String>,
}

impl<'a, 't> Walk<'a, 't> {
    /// The spec of the next event.
    fn next(&mut self) -> Option<Spec<'a, 't>> {
        Some(Spec {
            tx: self.tx,
            store: self.store,
            scope: self.scope,
            owner: self.owner,
            space: self.space,
            e: self.parts.next()?,
        })
    }

    /// Compares an event the import caused with its effect.
    fn part(&mut self, e: &Event, effect: &Effect) {
        self.rows += effect.rows;
        let cause = Some(self.whole.event_id);
        effect.compare_event(self.owner, e, self.key, cause, &mut self.problems);
    }

    /// What became of one candidate; `None` when the events do not say.
    fn candidate(
        &mut self,
        run: &Run<'_>,
        c: &Candidate<'_>,
        known: &Known,
    ) -> Result<Option<()>, StorageError> {
        let asked = NewVersion {
            original: &c.original,
            title: c.title.as_deref(),
            importer: Some(run.checked.tag()),
            captured_at: run.captured_at.unwrap_or(self.whole.recorded_at),
            created_by: self.owner,
        };
        let mut privacy = run.privacy;
        match &known.source {
            Some(s) if s.forgotten_at.is_none() => {
                if s.privacy_class < run.privacy {
                    self.problems.push(format!(
                        "{} is less restrictive than this import asks",
                        s.id
                    ));
                }
                if known.same {
                    self.counts.unchanged += 1;
                    return Ok(Some(()));
                }
                if known.older {
                    self.counts.older += 1;
                    return Ok(Some(()));
                }
                self.counts.updated += 1;
                let Some(spec) = self.next() else {
                    return Ok(None);
                };
                let made = spec.updated(s, known.versions + 1, &asked, &mut self.problems)?;
                let Some((effect, version, made)) = made else {
                    return Ok(None);
                };
                self.part(spec.e, &effect);
                let mut items = known.items.clone();
                items.extend(made);
                let conversation = match s.kind.is_conversation() {
                    true => Some(
                        sources::conversation_of(self.tx, self.scope, s.id)
                            .map_err(source_failure)?
                            .id,
                    ),
                    false => None,
                };
                return self.messages(s, conversation, version.id, c, known.messages, items);
            }
            Some(s) if !run.bring_back.contains(&s.id) => {
                self.counts.skipped += 1;
                return Ok(Some(()));
            }
            // never less restricted than it was
            Some(s) => privacy = privacy.combine(s.privacy_class),
            None => {}
        }
        self.counts.created += 1;
        let Some(spec) = self.next() else {
            return Ok(None);
        };
        let made = spec.captured(run.checked.kind(), privacy, &asked, &mut self.problems)?;
        let Some(made) = made else {
            return Ok(None);
        };
        self.part(spec.e, &made.effect);
        let mut items = made.items;
        let Some(item) = self.identity(&made.source, c)? else {
            return Ok(None);
        };
        items.push(item);
        self.messages(
            &made.source,
            made.conversation,
            made.version.id,
            c,
            0,
            items,
        )
    }

    /// The external ID of a new source. Its mark is right if the source is
    /// found by that ID. Returns the content row it must have made.
    fn identity(
        &mut self,
        source: &Source,
        c: &Candidate<'_>,
    ) -> Result<Option<ItemRow>, StorageError> {
        let Some(spec) = self.next() else {
            return Ok(None);
        };
        let Some(id): Option<ContentId> = nth(&spec.e.result_refs, 0) else {
            return Ok(None);
        };
        let item = spec.text(source, id, c.external_id.as_bytes(), &mut self.problems)?;
        let expected = SourceIdentity {
            source_id: source.id,
            space_id: self.space,
            external_content_id: id,
        };
        let now = sources::identity(self.tx, self.scope, source.id).map_err(source_failure)?;
        if now.as_ref() != Some(&expected) {
            self.problems
                .push(format!("{} does not have its external ID", source.id));
        }
        let reader = Reader {
            tx: self.tx,
            scope: self.scope,
            content: self.store,
        };
        let found = reader
            .find_import(self.space, source.kind, &c.external_id)
            .map_err(source_failure)?;
        if found.map(|s| s.id) != Some(source.id) {
            self.problems
                .push(format!("{} is not found by its external ID", source.id));
        }
        let effect = Effect {
            event: "source.identified",
            subjects: vec![source.id.into()],
            inputs: vec![],
            results: vec![id.into()],
            metadata: json!({}),
            answer: Value::Null,
            rows: 2,
        };
        self.part(spec.e, &effect);
        Ok(Some(item))
    }

    /// The conversation must now hold every message of the export once: the
    /// first `had` were there, and each later one is a message it lacked.
    /// The source's unit must hold `items` and those messages.
    fn messages(
        &mut self,
        source: &Source,
        conversation: Option<ConversationId>,
        version: SourceVersionId,
        c: &Candidate<'_>,
        had: u32,
        mut items: Vec<ItemRow>,
    ) -> Result<Option<()>, StorageError> {
        if let (Some(conversation), Body::Conversation(messages)) = (conversation, &c.body) {
            let mut new = self.matched(conversation, messages, had)?;
            let mut ordinal = had;
            while let Some((id, (parent, m))) = new.pop_front() {
                ordinal += 1;
                self.counts.messages += 1;
                let Some(spec) = self.next() else {
                    return Ok(None);
                };
                let asked = NewMessage {
                    conversation_id: conversation,
                    source_version_id: version,
                    parent,
                    role: m.role,
                    sent_at: m.sent_at,
                    text: &m.text,
                    created_by: self.owner,
                };
                let made = spec.message(source, ordinal, &asked, &mut self.problems)?;
                let Some((effect, item)) = made else {
                    return Ok(None);
                };
                if nth(&spec.e.subject_ids, 0) != Some(id) {
                    self.problems
                        .push(format!("the event of {id} is about another message"));
                }
                self.part(spec.e, &effect);
                items.push(item);
            }
        }
        items.sort_by_key(|i| i.id);
        rows(self.tx, &live_unit(source), &items, &mut self.problems)?;
        Ok(Some(()))
    }

    /// Finds each message of the export among the stored ones, and returns
    /// those that are new, as stored, with the one each follows.
    fn matched<'m>(
        &mut self,
        conversation: ConversationId,
        messages: &'m [CandidateMessage<'m>],
        had: u32,
    ) -> Result<VecDeque<NewOne<'m>>, StorageError> {
        let reader = Reader {
            tx: self.tx,
            scope: self.scope,
            content: self.store,
        };
        let stored = sources::list_messages(self.tx, self.scope, conversation, 0, u32::MAX)
            .map_err(source_failure)?;
        let mut free: HashMap<_, VecDeque<MessageId>> = HashMap::new();
        for m in &stored {
            let text = reader.read_message(m.id).map_err(source_failure)?;
            free.entry((m.parent, m.role, m.sent_at, text.bytes().to_vec()))
                .or_default()
                .push_back(m.id);
        }
        let mut ids: Vec<Option<MessageId>> = Vec::with_capacity(messages.len());
        let mut taken = HashMap::new();
        for (n, m) in messages.iter().enumerate() {
            let parent = m.parent.and_then(|at| ids.get(at).copied().flatten());
            let wanted = (parent, m.role, m.sent_at, m.text.as_bytes().to_vec());
            let id = free.get_mut(&wanted).and_then(VecDeque::pop_front);
            match id {
                Some(id) => {
                    taken.insert(id, (parent, m));
                }
                None => self
                    .problems
                    .push(format!("message {n} of {conversation} was not stored")),
            }
            ids.push(id);
        }
        let mut new = VecDeque::new();
        for m in stored.iter().filter(|m| m.ordinal > had) {
            match taken.remove(&m.id) {
                Some(from) => new.push_back((m.id, from)),
                None => self
                    .problems
                    .push(format!("{} is not a message the export has", m.id)),
            }
        }
        Ok(new)
    }
}
