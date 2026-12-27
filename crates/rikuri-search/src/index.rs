//! The index in memory: building it, keeping it up to date, and answering.

use std::collections::{BTreeMap, HashMap};

use rikuri_content::{ContentError, ContentStore};
use rikuri_domain::{
    ActorId, ArtifactId, ClaimId, ConceptId, ContentId, ContentRef, DeletionUnitId, IdeaId,
    MessageId, Origin, PrivacyClass, Provenance, SourceVersionId, SpaceId,
};
use rikuri_knowledge::{self as knowledge, SpaceScope};
use rikuri_sources::{self as sources, Reader, SourceError, TextOf};
use rikuri_storage::Tx;
use rikuri_storage::rusqlite::{Connection, OptionalExtension, params};

use crate::SearchError;
use crate::query::{Query, spaced, unspaced};

/// Words are compared without capitals and accents, and English ones by
/// their stem.
const TOKENIZE: &str = "porter unicode61 remove_diacritics 2";
/// Longest passage, in words and in characters.
const PASSAGE_WORDS: u32 = 40;
const PASSAGE_CHARS: usize = 600;

/// Something that can be found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Message(MessageId),
    /// A note: the original of its latest version.
    Note(SourceVersionId),
    /// The latest title of a chat or note.
    Title(SourceVersionId),
    /// Content stored by itself.
    Content(ContentId),
    /// A concept by its label, its aliases, and those merged into it.
    Concept(ConceptId),
    Claim(ClaimId),
    Idea(IdeaId),
    /// A finished file by its name, not by what is in it.
    Artifact(ArtifactId),
}

impl Item {
    fn key(self) -> (&'static str, String) {
        match self {
            Item::Message(id) => ("message", id.to_string()),
            Item::Note(id) => ("note", id.to_string()),
            Item::Title(id) => ("title", id.to_string()),
            Item::Content(id) => ("content", id.to_string()),
            Item::Concept(id) => ("concept", id.to_string()),
            Item::Claim(id) => ("claim", id.to_string()),
            Item::Idea(id) => ("idea", id.to_string()),
            Item::Artifact(id) => ("artifact", id.to_string()),
        }
    }

    /// The word for what this is.
    pub fn kind(self) -> &'static str {
        self.key().0
    }

    fn from_key(kind: &str, id: &str) -> Option<Item> {
        Some(match kind {
            "message" => Item::Message(id.parse().ok()?),
            "note" => Item::Note(id.parse().ok()?),
            "title" => Item::Title(id.parse().ok()?),
            "content" => Item::Content(id.parse().ok()?),
            "concept" => Item::Concept(id.parse().ok()?),
            "claim" => Item::Claim(id.parse().ok()?),
            "idea" => Item::Idea(id.parse().ok()?),
            "artifact" => Item::Artifact(id.parse().ok()?),
            _ => return None,
        })
    }
}

/// The part of a text that answers the query best: characters `start` up to
/// but not including `end` of the whole text, as a span counts them.
#[derive(Clone, PartialEq, Eq)]
pub struct Passage {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

/// One result. Its text comes from the canonical store, not the index.
pub struct Hit {
    pub item: Item,
    pub passage: Passage,
    pub provenance: Provenance,
}

/// An answer, best match first.
pub struct Found {
    pub hits: Vec<Hit>,
    /// Whether there are more than the limit.
    pub truncated: bool,
    /// Texts of the scope that could not be read, so were not searched.
    pub unreadable: usize,
}

/// What the index holds now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub items: usize,
    pub unreadable: usize,
}

/// Where the words are that an idea or an artifact is found by. Those are
/// the caller's objects, not a table this crate can read.
#[derive(Debug, Clone, Copy)]
pub struct ObjectWords {
    pub item: Item,
    /// Whose words they are.
    pub origin: Origin,
    pub space_id: SpaceId,
    pub content_id: ContentId,
    pub deletion_unit_id: DeletionUnitId,
}

/// What a search reads: one transaction, a scope and the encrypted content.
#[derive(Clone, Copy)]
pub struct View<'a, 'c> {
    pub tx: &'a Tx<'c>,
    pub scope: &'a SpaceScope,
    pub content: &'a ContentStore,
    /// Every idea and artifact of the scope that is not forgotten.
    pub objects: &'a [ObjectWords],
    /// A number that has changed whenever canonical state has: the ledger's
    /// newest sequence number. The same number means nothing to update.
    pub state: u64,
}

/// The index of every space searched so far. Dropping it loses nothing.
#[derive(Default)]
pub struct SearchIndex {
    parts: BTreeMap<SpaceId, Part>,
}

/// One space's index, in a database of its own.
struct Part {
    db: Connection,
    /// The state it agrees with; none while a text could not be read, so
    /// that the next search tries again.
    state: Option<u64>,
    unreadable: usize,
    concepts: BTreeMap<ConceptId, Names>,
}

/// What a concept is found by: its own names and those of every concept
/// merged into it, with one label for all of them.
struct Names {
    text: String,
    provenance: Provenance,
}

/// A text the index should hold. `stamp` changes when the text does.
struct Wanted {
    item: Item,
    unit: Option<DeletionUnitId>,
    stamp: String,
    text: Text,
}

enum Text {
    Encrypted(ContentId),
    Plain(String),
}

impl SearchIndex {
    /// Brings the index up to date and answers `query` with up to `limit`
    /// results of the scope.
    pub fn search(
        &mut self,
        view: &View<'_, '_>,
        query: &Query,
        limit: usize,
    ) -> Result<Found, SearchError> {
        let done = self.answer(view, query, limit);
        if matches!(done, Err(SearchError::Index(_))) {
            self.parts.clear();
        }
        done
    }

    /// Takes out everything of a forgotten unit, now rather than at the next
    /// search. A space whose index cannot do that loses its index.
    pub fn forget(&mut self, unit: DeletionUnitId) {
        self.parts.retain(|_, part| part.forget(unit).is_ok());
    }

    /// What it holds, or none before the first search.
    pub fn status(&self) -> Option<Status> {
        let mut parts = self.parts.values().peekable();
        parts.peek()?;
        Some(parts.fold(
            Status {
                items: 0,
                unreadable: 0,
            },
            |all, part| Status {
                items: all.items + part.items().unwrap_or(0),
                unreadable: all.unreadable + part.unreadable,
            },
        ))
    }

    fn answer(
        &mut self,
        view: &View<'_, '_>,
        query: &Query,
        limit: usize,
    ) -> Result<Found, SearchError> {
        let mut ranked = Vec::new();
        let mut unreadable = 0;
        for space in view.scope.spaces() {
            let part = match self.parts.entry(space) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(Part::new()?),
            };
            if part.state != Some(view.state) {
                // half an update is not an index
                part.state = None;
                if let Err(e) = part.update(view, space) {
                    self.parts.remove(&space);
                    return Err(e);
                }
            }
            unreadable += part.unreadable;
            ranked.extend(
                part.ranked(query, limit + 1)?
                    .into_iter()
                    .map(|(rank, item)| (rank, item, space)),
            );
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let truncated = ranked.len() > limit;
        ranked.truncate(limit);
        let scratch = words_table("")?;
        let mut hits = Vec::new();
        for (_, item, space) in ranked {
            let (text, provenance) = match read(view, item, space, &self.parts) {
                Ok(found) => found,
                Err(e) if is_damage(&e) => {
                    unreadable += 1;
                    if let Some(part) = self.parts.get_mut(&space) {
                        part.drop_damaged(item)?;
                    }
                    continue;
                }
                Err(e) => return Err(e),
            };
            hits.push(Hit {
                item,
                passage: passage(&scratch, &text, query)?,
                provenance,
            });
        }
        Ok(Found {
            hits,
            truncated,
            unreadable,
        })
    }
}

/// An empty table of words in memory. `secure_delete` and `temp_store` keep
/// what it held from staying behind or reaching a temporary file.
fn words_table(options: &str) -> Result<Connection, SearchError> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(&format!(
        "PRAGMA temp_store = MEMORY; PRAGMA secure_delete = ON;
         CREATE VIRTUAL TABLE words USING fts5 (text, tokenize = '{TOKENIZE}'{options});"
    ))?;
    Ok(db)
}

impl Part {
    fn new() -> Result<Part, SearchError> {
        // the words and where they are, without the text
        let db = words_table(", content = '', contentless_delete = 1")?;
        db.execute_batch(
            "CREATE TABLE item (
                 rowid INTEGER PRIMARY KEY,
                 kind  TEXT NOT NULL,
                 id    TEXT NOT NULL,
                 unit  TEXT,
                 stamp TEXT NOT NULL,
                 UNIQUE (kind, id)
             ) STRICT;
             CREATE INDEX item_by_unit ON item (unit);",
        )?;
        Ok(Part {
            db,
            state: None,
            unreadable: 0,
            concepts: BTreeMap::new(),
        })
    }

    fn items(&self) -> Result<usize, SearchError> {
        let n: i64 = self
            .db
            .query_row("SELECT count(*) FROM item", [], |r| r.get(0))?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    /// Makes the index hold exactly the current texts of `space`.
    fn update(&mut self, view: &View<'_, '_>, space: SpaceId) -> Result<(), SearchError> {
        let mut held: HashMap<(String, String), (i64, String)> = HashMap::new();
        {
            let mut stmt = self.db.prepare("SELECT kind, id, rowid, stamp FROM item")?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                held.insert((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?));
            }
        }
        let mut new = Vec::new();
        self.concepts = wanted(view, space, |w| {
            let (kind, id) = w.item.key();
            let key = (kind.to_owned(), id);
            if held.get(&key).is_some_and(|(_, stamp)| *stamp == w.stamp) {
                held.remove(&key);
            } else {
                new.push(w);
            }
        })?;
        self.db.execute_batch("BEGIN")?;
        let gone: Vec<i64> = held.into_values().map(|(rowid, _)| rowid).collect();
        self.remove(&gone)?;
        self.unreadable = 0;
        for w in &new {
            let opened;
            let text = match &w.text {
                Text::Plain(text) => text.as_str(),
                Text::Encrypted(id) => match view.content.materialize(view.tx, space, *id) {
                    Ok(text) => {
                        opened = text;
                        match std::str::from_utf8(opened.bytes()) {
                            Ok(text) => text,
                            Err(_) => {
                                self.unreadable += 1;
                                continue;
                            }
                        }
                    }
                    Err(e) if is_damaged_content(&e) => {
                        self.unreadable += 1;
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                },
            };
            let (kind, id) = w.item.key();
            self.db
                .prepare_cached("INSERT INTO item (kind, id, unit, stamp) VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![kind, id, w.unit.map(|u| u.to_string()), w.stamp])?;
            self.db
                .prepare_cached("INSERT INTO words (rowid, text) VALUES (?1, ?2)")?
                .execute(params![self.db.last_insert_rowid(), spaced(text)])?;
        }
        self.db.execute_batch("COMMIT")?;
        self.state = (self.unreadable == 0).then_some(view.state);
        Ok(())
    }

    /// Deletes rows. FTS5 only marks them as deleted until it rewrites the
    /// index, so that is done at once.
    fn remove(&self, rowids: &[i64]) -> Result<(), SearchError> {
        for rowid in rowids {
            self.db
                .prepare_cached("DELETE FROM words WHERE rowid = ?1")?
                .execute([rowid])?;
            self.db
                .prepare_cached("DELETE FROM item WHERE rowid = ?1")?
                .execute([rowid])?;
        }
        if !rowids.is_empty() {
            self.db
                .execute("INSERT INTO words (words) VALUES ('optimize')", [])?;
        }
        Ok(())
    }

    /// Takes out an item whose text can no longer be read, so that the next
    /// search tries it again.
    fn drop_damaged(&mut self, item: Item) -> Result<(), SearchError> {
        let (kind, id) = item.key();
        let rowid = self.db.query_row(
            "SELECT rowid FROM item WHERE kind = ?1 AND id = ?2",
            [kind, &id],
            |r| r.get(0),
        )?;
        self.remove(&[rowid])?;
        self.unreadable += 1;
        self.state = None;
        Ok(())
    }

    fn forget(&self, unit: DeletionUnitId) -> Result<(), SearchError> {
        let rowids = self
            .db
            .prepare("SELECT rowid FROM item WHERE unit = ?1")?
            .query_map([unit.to_string()], |r| r.get(0))?
            .collect::<Result<Vec<i64>, _>>()?;
        self.db.execute_batch("BEGIN")?;
        self.remove(&rowids)?;
        self.db.execute_batch("COMMIT")?;
        Ok(())
    }

    /// The best `limit` matches; equal ones in the order of their IDs, so a
    /// rebuilt index answers the same.
    fn ranked(&self, query: &Query, limit: usize) -> Result<Vec<(f64, Item)>, SearchError> {
        let mut stmt = self.db.prepare(
            "SELECT bm25(words), item.kind, item.id FROM words JOIN item ON item.rowid = words.rowid
             WHERE words MATCH ?1 ORDER BY 1, 2, 3 LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![query.fts, i64::try_from(limit).unwrap_or(i64::MAX)])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let (kind, id): (String, String) = (r.get(1)?, r.get(2)?);
            let item = Item::from_key(&kind, &id)
                .ok_or_else(|| SearchError::Index("it holds an unknown item".into()))?;
            out.push((r.get(0)?, item));
        }
        Ok(out)
    }
}

/// Whether one text cannot be read, as opposed to the store failing.
fn is_damaged_content(e: &ContentError) -> bool {
    matches!(e, ContentError::Corrupt { .. } | ContentError::Io { .. })
}

fn is_damage(e: &SearchError) -> bool {
    match e {
        SearchError::Content(e) | SearchError::Source(SourceError::Content(e)) => {
            is_damaged_content(e)
        }
        SearchError::Source(SourceError::Corrupt(_)) => true,
        _ => false,
    }
}

/// What somebody else wrote is not the owner's word.
fn written(scope: &SpaceScope, by: ActorId, class: PrivacyClass) -> Provenance {
    match by == scope.principal() {
        true => Provenance::new(Origin::UserAuthored, class),
        false => Provenance::new(Origin::Imported, class),
    }
}

/// Gives every text the index of `space` should hold to `each`, and returns
/// what its concepts are found by.
fn wanted(
    view: &View<'_, '_>,
    space: SpaceId,
    mut each: impl FnMut(Wanted),
) -> Result<BTreeMap<ConceptId, Names>, SearchError> {
    sources::current_texts(view.tx, view.scope, space, |row| {
        each(Wanted {
            item: match row.of {
                TextOf::Message(id) => Item::Message(id),
                TextOf::Original(id) => Item::Note(id),
                TextOf::Title(id) => Item::Title(id),
                TextOf::Loose => Item::Content(row.content_id),
            },
            unit: Some(row.deletion_unit_id),
            // stored content never changes
            stamp: String::new(),
            text: Text::Encrypted(row.content_id),
        });
    })?;
    // a space outside the scope has none, whatever the caller gives
    let objects = view.objects.iter().filter(|o| o.space_id == space);
    for object in objects {
        each(Wanted {
            item: object.item,
            unit: Some(object.deletion_unit_id),
            stamp: String::new(),
            text: Text::Encrypted(object.content_id),
        });
    }
    // the names of each concept that stands for itself, its own label first
    let mut found_by: BTreeMap<ConceptId, (Vec<String>, PrivacyClass, ActorId)> = BTreeMap::new();
    let concepts = knowledge::list_concepts(view.tx, view.scope, u32::MAX)?;
    let (merged, standing): (Vec<_>, Vec<_>) = concepts
        .into_iter()
        .filter(|c| c.space_id == space)
        .partition(|c| c.merged_into.is_some());
    for c in standing.into_iter().chain(merged) {
        let stands = knowledge::resolve_concept(view.tx, view.scope, c.id)?.unwrap_or(c.id);
        let (known, class, by) =
            found_by
                .entry(stands)
                .or_insert((Vec::new(), c.privacy_class, c.created_by));
        // a merge declassifies nothing (PRD SEC-023)
        *class = class.combine(c.privacy_class);
        let aliases = knowledge::aliases(view.tx, view.scope, c.id)?;
        let aliases = aliases.into_iter().map(|a| (a.alias, a.created_by));
        for (name, author) in std::iter::once((c.label, c.created_by)).chain(aliases) {
            // one name of somebody else, and it is not the owner's word
            if author != view.scope.principal() {
                *by = author;
            }
            if !known.contains(&name) {
                known.push(name);
            }
        }
    }
    let mut concepts = BTreeMap::new();
    for (id, (names, class, by)) in found_by {
        let text = names.join("\n");
        each(Wanted {
            item: Item::Concept(id),
            unit: None,
            stamp: text.clone(),
            text: Text::Plain(text.clone()),
        });
        let provenance = written(view.scope, by, class);
        concepts.insert(id, Names { text, provenance });
    }
    for claim in knowledge::list_claims(view.tx, view.scope, u32::MAX)? {
        if claim.space_id == space {
            each(Wanted {
                item: Item::Claim(claim.id),
                unit: claim.deletion_unit,
                stamp: String::new(),
                text: Text::Plain(claim.text),
            });
        }
    }
    Ok(concepts)
}

/// A text that belongs to no source, and whose words it is: `origin`, or
/// by who stored it.
fn by_itself(
    view: &View<'_, '_>,
    space: SpaceId,
    id: ContentId,
    origin: Option<Origin>,
) -> Result<(String, Provenance), SearchError> {
    let row = rikuri_content::item(view.tx, id)?;
    let row = row.ok_or_else(|| SearchError::Index("it holds a text that is not stored".into()))?;
    let text = view.content.materialize(view.tx, space, id)?;
    let from = match origin {
        Some(origin) => Provenance::new(origin, text.privacy_class),
        None => written(view.scope, text.created_by, text.privacy_class),
    };
    let provenance = from.with_content(ContentRef {
        content_id: id,
        deletion_unit_id: row.deletion_unit_id,
    });
    Ok((
        String::from_utf8_lossy(text.bytes()).into_owned(),
        provenance,
    ))
}

/// The text of `item` from the canonical store, and where it came from.
fn read(
    view: &View<'_, '_>,
    item: Item,
    space: SpaceId,
    parts: &BTreeMap<SpaceId, Part>,
) -> Result<(String, Provenance), SearchError> {
    let reader = Reader {
        tx: view.tx,
        scope: view.scope,
        content: view.content,
    };
    let gone = || SearchError::Index("it holds an item that is not stored".into());
    let opened = match item {
        Item::Message(id) => reader.read_message(id)?,
        Item::Note(id) => reader.read_original(id)?,
        Item::Title(id) => reader.read_title(id)?.ok_or_else(gone)?,
        Item::Content(id) => return by_itself(view, space, id, None),
        Item::Idea(_) | Item::Artifact(_) => {
            let object = view.objects.iter().find(|o| o.item == item);
            let object = object.ok_or_else(gone)?;
            return by_itself(view, space, object.content_id, Some(object.origin));
        }
        Item::Concept(id) => {
            let names = parts.get(&space).and_then(|p| p.concepts.get(&id));
            let names = names.ok_or_else(gone)?;
            return Ok((names.text.clone(), names.provenance.clone()));
        }
        Item::Claim(id) => {
            let row = knowledge::get_claim(view.tx, view.scope, id)?.ok_or_else(gone)?;
            return Ok((
                row.text,
                written(view.scope, row.created_by, row.privacy_class),
            ));
        }
    };
    let text = String::from_utf8_lossy(opened.bytes()).into_owned();
    Ok((text, opened.provenance().clone()))
}

/// The passage of `text` with the most of `query`, found by putting the text
/// into the empty `scratch` table alone.
fn passage(scratch: &Connection, text: &str, query: &Query) -> Result<Passage, SearchError> {
    let wide = spaced(text);
    scratch.execute("INSERT INTO words (rowid, text) VALUES (1, ?1)", [&wide])?;
    // the same twice, the second time with a mark before each match
    let best: Option<(String, String)> = scratch
        .query_row(
            "SELECT snippet(words, 0, '', '', '', ?2), snippet(words, 0, char(1), '', '', ?2)
             FROM words WHERE words MATCH ?1",
            params![query.fts, PASSAGE_WORDS],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    scratch.execute("DELETE FROM words", [])?;
    let place = best.and_then(|(best, marked)| {
        let best = best.trim();
        let same = best.chars().zip(marked.trim_start().chars());
        let before: usize = same
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        let from = wide.find(best)?;
        Some((from, from + before, from + best.len()))
    });
    let (from, first, to) = place.ok_or_else(|| {
        SearchError::Index("it found a text that does not hold what was searched for".into())
    })?;
    let (start, end) = unspaced(text, from, to);
    let (first, _) = unspaced(text, first, to);
    // a passage too long is cut so that it still shows the first match
    let latest = end.saturating_sub(PASSAGE_CHARS);
    let start = start.max(latest.min(first.saturating_sub(PASSAGE_CHARS / 2)));
    let end = end.min(start + PASSAGE_CHARS);
    Ok(Passage {
        text: text.chars().skip(start).take(end - start).collect(),
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every byte FTS5 keeps of the words.
    fn kept(part: &Part) -> Vec<u8> {
        let mut stmt = part.db.prepare("SELECT block FROM words_data").unwrap();
        let blocks = stmt.query_map([], |r| r.get::<_, Vec<u8>>(0)).unwrap();
        blocks.flat_map(Result::unwrap).collect()
    }

    /// Deleting only marks a row as gone; its words must leave the index
    /// itself, whether it is one of several or the only one.
    #[test]
    fn a_removed_text_leaves_no_word_behind() {
        for others in [0, 1, 50] {
            let part = Part::new().unwrap();
            for n in 0..=others {
                let word = if n == 0 { "zanzibar" } else { "plain" };
                part.db
                    .execute(
                        "INSERT INTO words (rowid, text) VALUES (?1, ?2)",
                        params![n + 1, word],
                    )
                    .unwrap();
            }
            let has = |word: &str| {
                kept(&part)
                    .windows(word.len())
                    .any(|w| w == word.as_bytes())
            };
            assert!(has("zanzibar"));
            part.remove(&[1]).unwrap();
            assert!(!has("zanzibar"), "beside {others} others");
            assert_eq!(has("plain"), others > 0);
        }
    }

    #[test]
    fn nothing_of_the_index_is_a_file() {
        let part = Part::new().unwrap();
        assert_eq!(part.db.path(), Some(""));
        let store: i64 = part
            .db
            .query_row("PRAGMA temp_store", [], |r| r.get(0))
            .unwrap();
        assert_eq!(store, 2, "temporary tables stay in memory");
    }

    #[test]
    fn an_item_is_read_back_from_its_key() {
        let ids = rikuri_testkit::FixtureIds::sequential(rikuri_testkit::T0);
        for item in [
            Item::Message(MessageId::generate(&ids).unwrap()),
            Item::Note(SourceVersionId::generate(&ids).unwrap()),
            Item::Title(SourceVersionId::generate(&ids).unwrap()),
            Item::Content(ContentId::generate(&ids).unwrap()),
            Item::Concept(ConceptId::generate(&ids).unwrap()),
            Item::Claim(ClaimId::generate(&ids).unwrap()),
            Item::Idea(IdeaId::generate(&ids).unwrap()),
            Item::Artifact(ArtifactId::generate(&ids).unwrap()),
        ] {
            let (kind, id) = item.key();
            assert_eq!(Item::from_key(kind, &id), Some(item));
        }
        assert_eq!(Item::from_key("other", "x"), None);
    }
}
