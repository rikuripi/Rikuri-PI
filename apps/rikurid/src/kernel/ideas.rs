//! Ideas (Stage Plan S01.02, Architecture §20.2, PRD IDEA-001 to 003): the
//! owner's own words, kept as given, and how far the idea has come.
//!
//! The words are encrypted content in a deletion unit of their own, so
//! `content.forget` forgets an idea, and no event, answer of a write or
//! idempotency record holds them. An idea is never taken for a claim or a
//! decision: nothing here makes one from it.

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode};
use rikuri_content::{ContentError, ContentStore, NewContent};
use rikuri_domain::{
    ContentRef, DeletionUnitId, IdeaId, Origin, PrivacyClass, Provenance, Timestamp,
};
use rikuri_knowledge::SpaceScope;
use rikuri_ledger::IdempotencyKey;
use rikuri_search::IdeaWords;
use rikuri_storage::{Repository, SqliteRepository, StorageError, Tx, Versioned};
use serde_json::{Value, json};

use super::knowledge::{about, listed, not_found, owner_scope, page, personal_space, word};
use super::sources::with;
use super::{Fail, Kernel, Planned, id_failure, invalid};
use crate::entities::{Idea, IdeaState};

/// How much of an idea `idea.list` shows, in characters.
const BEGINS_CHARS: usize = 120;

/// An idea write, parsed from its request. The plan and the candidate spec
/// both start from this.
#[derive(Clone, PartialEq)]
pub(crate) enum Write {
    Capture { text: String, privacy: PrivacyClass },
    Mark { idea: IdeaId, state: IdeaState },
}

pub(super) fn capture(p: api::IdeaCapture) -> Result<Write, Fail> {
    if p.text.trim().is_empty() {
        return Err(invalid("text must not be empty".into()).into());
    }
    Ok(Write::Capture {
        text: p.text,
        privacy: p.privacy_class.unwrap_or(PrivacyClass::UNCLASSIFIED),
    })
}

fn state(text: &str) -> Result<IdeaState, Fail> {
    word("state", text, IdeaState::ALL, IdeaState::as_str)
}

pub(super) fn mark(p: api::IdeaMark) -> Result<Write, Fail> {
    Ok(Write::Mark {
        idea: p.idea_id,
        state: state(&p.state)?,
    })
}

/// An idea of the scope. One of another space answers like a missing one.
pub(super) fn get(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: IdeaId,
) -> Result<Option<Versioned<Idea>>, StorageError> {
    let found = SqliteRepository::<Idea>::new().get(tx, id)?;
    Ok(found.filter(|i| scope.contains(i.value.space_id)))
}

/// Every idea of the scope, oldest first.
fn all(tx: &Tx<'_>, scope: &SpaceScope) -> Result<Vec<Versioned<Idea>>, StorageError> {
    let mut all = SqliteRepository::<Idea>::new().list(tx, u32::MAX)?;
    all.retain(|i| scope.contains(i.value.space_id));
    Ok(all)
}

/// When the idea was forgotten, if it was.
pub(crate) fn forgotten_at(tx: &Tx<'_>, idea: &Idea) -> Result<Option<Timestamp>, ContentError> {
    match rikuri_content::unit(tx, idea.deletion_unit_id)? {
        Some(unit) => Ok(unit.forgotten_at),
        None => Err(ContentError::NotFound {
            kind: "deletion unit of an idea",
        }),
    }
}

/// Where the words of every idea are that can still be read, for search.
pub(super) fn searchable(tx: &Tx<'_>, scope: &SpaceScope) -> Result<Vec<IdeaWords>, Fail> {
    let mut found = vec![];
    for Versioned { value: idea, .. } in all(tx, scope)? {
        if forgotten_at(tx, &idea)?.is_none() {
            found.push(IdeaWords {
                id: idea.id,
                space_id: idea.space_id,
                content_id: idea.content_id,
                deletion_unit_id: idea.deletion_unit_id,
            });
        }
    }
    Ok(found)
}

impl Kernel {
    /// Carries out `w` in the command's transaction and says what it did.
    pub(super) fn plan_ideas(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        content: &ContentStore,
        w: &Write,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped_ideas();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        let (owner, scope) = owner_scope(tx)?;
        let space_id = personal_space(&scope)?;
        let ids = self.ids.as_ref();
        let (e, mut result);
        match w {
            Write::Capture { text, privacy } => {
                let unit = DeletionUnitId::generate(ids).map_err(id_failure)?;
                let new = NewContent {
                    space_id,
                    deletion_unit_id: unit,
                    created_by: owner,
                    privacy_class: *privacy,
                };
                let words = content.put(tx, ids, now, &new, text.as_bytes())?.content_id;
                let idea = Idea {
                    id: IdeaId::generate(ids).map_err(id_failure)?,
                    space_id,
                    content_id: words,
                    state: IdeaState::Captured,
                    created_by: owner,
                    privacy_class: *privacy,
                    deletion_unit_id: unit,
                };
                SqliteRepository::new().insert(tx, &idea, now)?;
                let mut captured = self.new_event("idea.captured", owner, key)?;
                about(
                    &mut captured,
                    vec![idea.id.into(), unit.into()],
                    vec![],
                    vec![idea.id.into(), words.into()],
                );
                captured.metadata.insert("space_id".into(), json!(space_id));
                captured
                    .metadata
                    .insert("privacy_class".into(), json!(privacy));
                e = captured;
                result = json!({"idea_id": idea.id, "content_id": words,
                                "deletion_unit_id": unit, "state": idea.state,
                                "privacy_class": privacy});
            }
            Write::Mark { idea: id, state } => {
                let old = get(tx, &scope, *id)?.ok_or_else(|| not_found("idea"))?;
                let was = old.value.state;
                if forgotten_at(tx, &old.value)?.is_some() {
                    return Err(refuse("this idea was forgotten", *id));
                }
                if was == *state {
                    return Err(refuse("the idea is in this state already", *id));
                }
                let next = Idea {
                    state: *state,
                    ..old.value
                };
                SqliteRepository::new().update(tx, &next, old.version, now)?;
                let mut marked = self.new_event("idea.marked", owner, key)?;
                about(&mut marked, vec![(*id).into()], vec![], vec![(*id).into()]);
                marked.metadata.insert("from".into(), json!(was));
                marked.metadata.insert("to".into(), json!(state));
                e = marked;
                result = json!({"idea_id": id, "from": was, "state": state});
            }
        }
        result["event_id"] = json!(e.event_id);
        Ok(Planned {
            result,
            events: vec![e],
        })
    }
}

fn refuse(why: &str, id: IdeaId) -> Fail {
    ApiError::new(ErrorCode::InvalidState, why)
        .with_details(json!({"id": id}))
        .into()
}

/// The words of an idea and where they came from, without authority to
/// instruct (Architecture §19.1); none once it is forgotten.
fn words(
    tx: &Tx<'_>,
    content: &ContentStore,
    idea: &Idea,
) -> Result<Option<(String, Provenance)>, ContentError> {
    let text = match content.materialize(tx, idea.space_id, idea.content_id) {
        Ok(text) => text,
        Err(ContentError::Forgotten { .. }) => return Ok(None),
        Err(e) => return Err(e),
    };
    let from = Provenance::new(Origin::UserAuthored, text.privacy_class).with_content(ContentRef {
        content_id: idea.content_id,
        deletion_unit_id: idea.deletion_unit_id,
    });
    Ok(Some((
        String::from_utf8_lossy(text.bytes()).into_owned(),
        from,
    )))
}

fn row(tx: &Tx<'_>, idea: &Versioned<Idea>) -> Result<Value, Fail> {
    with(
        &idea.value,
        json!({"created_at": idea.created_at, "updated_at": idea.updated_at,
               "forgotten_at": forgotten_at(tx, &idea.value)?}),
    )
}

/// `idea.show`: an idea with its words, or without when it was forgotten.
pub(super) fn show(tx: &Tx<'_>, content: &ContentStore, p: &api::IdeaRef) -> Result<Value, Fail> {
    let scope = owner_scope(tx)?.1;
    let idea = get(tx, &scope, p.idea_id)?.ok_or_else(|| not_found("idea"))?;
    let (text, from) = words(tx, content, &idea.value)?.unzip();
    with(row(tx, &idea)?, json!({"text": text, "provenance": from}))
}

/// The first line that says something, cut to what a list has room for.
fn begins(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty());
    line.unwrap_or_default()
        .chars()
        .take(BEGINS_CHARS)
        .collect()
}

/// `idea.list`. An idea whose words cannot be read says why, and does not
/// hide the others.
pub(super) fn list(tx: &Tx<'_>, content: &ContentStore, p: &api::IdeaList) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let of = p.state.as_deref().map(state).transpose()?;
    let scope = owner_scope(tx)?.1;
    let wanted = all(tx, &scope)?
        .into_iter()
        .filter(|i| of.is_none_or(|s| i.value.state == s))
        .filter(|i| p.after.is_none_or(|a| i.value.id > a))
        .take(usize::try_from(limit).unwrap_or(usize::MAX) + 1);
    let mut rows = vec![];
    for idea in wanted {
        let shown = match words(tx, content, &idea.value) {
            Ok(found) => {
                let (text, from) = found.unzip();
                json!({"begins": text.map(|t| begins(&t)), "provenance": from})
            }
            Err(e) => json!({"begins": null, "provenance": null, "problem": e.to_string()}),
        };
        rows.push(with(row(tx, &idea)?, shown)?);
    }
    Ok(page("ideas", rows, limit))
}
