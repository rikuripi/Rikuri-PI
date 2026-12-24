//! Storing a checked import (Stage Plan S01.03, ADR 0021): each conversation
//! or note is recognised by the ID its own program gave it, and becomes a
//! new source, a new version of a known one, or nothing.

use std::collections::{HashMap, VecDeque};

use rikuri_content::ContentError;
use rikuri_domain::{
    ActorId, ContentId, MessageId, MessageRole, Origin, PrivacyClass, SourceId, SourceKind,
    SourceVersionId, SpaceId, Timestamp,
};
use rikuri_import::{Body, Candidate, CandidateMessage, Checked};
use rikuri_storage::rusqlite::params;
use rikuri_storage::{Migration, Migrations};
use serde::Serialize;

use crate::ops::parsed;
use crate::{
    NewMessage, NewSource, NewVersion, Opened, Reader, Source, SourceError, SourceVersion, Writer,
    conversation_of, get_source, list_messages, versions,
};

// what an importer may return is what the content store takes
const _: () = assert!(rikuri_import::MAX_TEXT_BYTES == rikuri_content::MAX_CONTENT_BYTES);

/// The import component's table. Registered with `Store::open`, together
/// with the `sources` component and those it needs.
///
/// `mark` is a keyed fingerprint of the external ID; the ID itself is
/// encrypted content of the source. Forgetting the source erases the ID and
/// leaves the mark, so the next import can tell that it was forgotten.
pub const IMPORT_MIGRATIONS: Migrations = Migrations {
    component: "imports",
    list: &[Migration {
        version: 1,
        name: "what an imported source is called by its own program",
        sql: "
CREATE TABLE source_identity (
    source_id           TEXT PRIMARY KEY NOT NULL,
    space_id            TEXT NOT NULL,
    mark                BLOB NOT NULL CHECK (length(mark) = 32),
    external_content_id TEXT NOT NULL,
    FOREIGN KEY (source_id, space_id) REFERENCES source (source_id, space_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX source_identity_by_mark ON source_identity (space_id, mark);
CREATE TRIGGER source_identity_content BEFORE INSERT ON source_identity
    WHEN NOT EXISTS (SELECT 1 FROM source s JOIN content_item c USING (deletion_unit_id, privacy_class)
                     WHERE s.source_id = NEW.source_id AND c.content_id = NEW.external_content_id)
    BEGIN SELECT RAISE(ABORT, 'an external ID needs content of its source: same deletion unit and privacy class'); END;
CREATE TRIGGER source_identity_one_live BEFORE INSERT ON source_identity
    WHEN EXISTS (SELECT 1 FROM source_identity i
                 JOIN source s USING (source_id) JOIN content_unit u USING (deletion_unit_id)
                 WHERE i.space_id = NEW.space_id AND i.mark = NEW.mark AND u.forgotten_at_ms IS NULL)
    BEGIN SELECT RAISE(ABORT, 'this conversation or note is already a source'); END;
CREATE TRIGGER source_identity_no_replace BEFORE INSERT ON source_identity
    WHEN EXISTS (SELECT 1 FROM source_identity WHERE source_id = NEW.source_id)
    BEGIN SELECT RAISE(ABORT, 'this source already has its external ID'); END;
CREATE TRIGGER source_identity_no_update BEFORE UPDATE ON source_identity
    BEGIN SELECT RAISE(ABORT, 'an external ID never changes'); END;
CREATE TRIGGER source_identity_no_delete BEFORE DELETE ON source_identity
    BEGIN SELECT RAISE(ABORT, 'an external ID row is never deleted'); END;
",
    }],
};

/// What to do with something the owner forgot and an export still holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnForgotten {
    /// Leave it forgotten.
    Skip,
    /// The owner asked for it back: import it as a new source.
    ImportAgain,
}

/// Who imports, where to, and how restricted new sources are.
#[derive(Debug, Clone, Copy)]
pub struct ImportRequest {
    pub space_id: SpaceId,
    /// For new sources. A known source keeps the class it has; the import is
    /// refused if that is less restrictive than this.
    pub privacy_class: PrivacyClass,
    pub created_by: ActorId,
    /// When the export was observed.
    pub captured_at: Timestamp,
    pub on_forgotten: OnForgotten,
}

/// What became of one candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "outcome")]
pub enum ImportOutcome {
    /// A new source.
    Created {
        source_version_id: SourceVersionId,
        messages: u32,
    },
    /// Something changed since the last import: a new version, and the
    /// messages not seen before.
    Updated {
        source_version_id: SourceVersionId,
        messages: u32,
    },
    /// Exactly as stored. Nothing was written.
    Unchanged,
    /// Forgotten before, and left so. Nothing was written.
    SkippedForgotten,
}

/// One candidate's source and what was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Imported {
    pub source_id: SourceId,
    #[serde(flatten)]
    pub outcome: ImportOutcome,
}

/// What a mark is made from: IDs of two programs never collide.
fn marked(kind: SourceKind, external_id: &str) -> Vec<u8> {
    format!("{kind}\n{external_id}").into_bytes()
}

/// Stored messages not yet matched to a candidate, by what makes them the
/// same: the message they follow, who wrote them and what they say.
type Unmatched = HashMap<(Option<MessageId>, MessageRole, Vec<u8>), VecDeque<Stored>>;

struct Stored {
    id: MessageId,
    sent_at: Option<Timestamp>,
}

/// Takes the stored message `new` is, if there is one: of several that look
/// the same, one sent at the same time.
fn take(
    unmatched: &mut Unmatched,
    parent: Option<MessageId>,
    new: &CandidateMessage<'_>,
) -> Option<MessageId> {
    let same = unmatched.get_mut(&(parent, new.role, new.text.as_bytes().to_vec()))?;
    let at = same
        .iter()
        .position(|m| m.sent_at == new.sent_at)
        .unwrap_or(0);
    same.remove(at).map(|m| m.id)
}

impl Writer<'_, '_> {
    /// Stores every candidate, in order, and says what became of each. All
    /// in the caller's transaction: on any error the caller rolls back, and
    /// nothing of the import remains.
    pub fn import(
        &self,
        request: &ImportRequest,
        checked: &Checked<'_>,
    ) -> Result<Vec<Imported>, SourceError> {
        if !self.scope.contains(request.space_id) {
            return Err(SourceError::NotFound { kind: "space" });
        }
        checked
            .candidates()
            .iter()
            .map(|candidate| self.import_one(request, checked, candidate))
            .collect()
    }

    fn import_one(
        &self,
        request: &ImportRequest,
        checked: &Checked<'_>,
        candidate: &Candidate<'_>,
    ) -> Result<Imported, SourceError> {
        let version = NewVersion {
            original: &candidate.original,
            title: candidate.title.as_deref(),
            importer: Some(checked.tag()),
            captured_at: request.captured_at,
            created_by: request.created_by,
        };
        match self.known(request.space_id, checked.kind(), &candidate.external_id)? {
            Some(source) if source.forgotten_at.is_none() => {
                self.import_known(request, &source, candidate, &version)
            }
            Some(source) if request.on_forgotten == OnForgotten::Skip => Ok(Imported {
                source_id: source.id,
                outcome: ImportOutcome::SkippedForgotten,
            }),
            _ => self.import_new(request, checked.kind(), candidate, &version),
        }
    }

    /// The source imported under this external ID: the live one, or else
    /// the one forgotten last.
    fn known(
        &self,
        space: SpaceId,
        kind: SourceKind,
        external_id: &str,
    ) -> Result<Option<Source>, SourceError> {
        let Some(mark) = self
            .content
            .mark(self.tx, space, &marked(kind, external_id))?
        else {
            return Ok(None);
        };
        let mut stmt = self.tx.prepare(
            "SELECT i.source_id FROM source_identity i
                 JOIN source USING (source_id) JOIN content_unit u USING (deletion_unit_id)
             WHERE i.space_id = ?1 AND i.mark = ?2
             ORDER BY u.forgotten_at_ms IS NOT NULL, i.source_id DESC LIMIT 1",
        )?;
        let mut rows = stmt.query(params![space.to_string(), mark])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let source = get_source(self.tx, self.scope, parsed(row, "source_id")?)?;
        if source.forgotten_at.is_none() {
            let stored = self.reader().read_external_id(source.id)?;
            if stored.is_none_or(|id| id.bytes() != external_id.as_bytes()) {
                return Err(SourceError::Corrupt(format!(
                    "the mark and the external ID of {} do not agree",
                    source.id
                )));
            }
        }
        Ok(Some(source))
    }

    fn import_new(
        &self,
        request: &ImportRequest,
        kind: SourceKind,
        candidate: &Candidate<'_>,
        version: &NewVersion<'_>,
    ) -> Result<Imported, SourceError> {
        let new = NewSource {
            space_id: request.space_id,
            kind,
            privacy_class: request.privacy_class,
        };
        let captured = self.capture_source(&new, version)?;
        let source = &captured.source;
        let external = self.put(
            source.space_id,
            source.deletion_unit_id,
            source.privacy_class,
            source.created_by,
            candidate.external_id.as_bytes(),
        )?;
        // storing the source gave the space its key
        let mark = self
            .content
            .mark(
                self.tx,
                source.space_id,
                &marked(kind, &candidate.external_id),
            )?
            .ok_or(ContentError::NotFound { kind: "space key" })?;
        self.tx.execute(
            "INSERT INTO source_identity (source_id, space_id, mark, external_content_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                source.id.to_string(),
                source.space_id.to_string(),
                mark,
                external.to_string(),
            ],
        )?;
        let messages = match &candidate.body {
            Body::Note => 0,
            Body::Conversation(messages) => {
                self.create_conversation(source.id, request.created_by)?;
                self.import_messages(source, &captured.version, messages)?
            }
        };
        Ok(Imported {
            source_id: source.id,
            outcome: ImportOutcome::Created {
                source_version_id: captured.version.id,
                messages,
            },
        })
    }

    fn import_known(
        &self,
        request: &ImportRequest,
        source: &Source,
        candidate: &Candidate<'_>,
        version: &NewVersion<'_>,
    ) -> Result<Imported, SourceError> {
        if source.privacy_class < request.privacy_class {
            return Err(SourceError::Invalid(format!(
                "{} is stored as {}, which is less restrictive than {}",
                source.id, source.privacy_class, request.privacy_class
            )));
        }
        if self.is_latest(source, version)? {
            return Ok(Imported {
                source_id: source.id,
                outcome: ImportOutcome::Unchanged,
            });
        }
        let version = self.capture_version(source.id, version)?;
        let messages = match &candidate.body {
            Body::Note => 0,
            Body::Conversation(messages) => self.import_messages(source, &version, messages)?,
        };
        Ok(Imported {
            source_id: source.id,
            outcome: ImportOutcome::Updated {
                source_version_id: version.id,
                messages,
            },
        })
    }

    /// Whether `new` is, byte for byte, the last version of `source`.
    fn is_latest(&self, source: &Source, new: &NewVersion<'_>) -> Result<bool, SourceError> {
        let versions = versions(self.tx, self.scope, source.id)?;
        let last = versions
            .last()
            .ok_or_else(|| SourceError::Corrupt(format!("{} has no version", source.id)))?;
        let title = self.reader().read_title(last.id)?;
        Ok(
            title.as_ref().map(Opened::bytes) == new.title.map(str::as_bytes)
                && self.reader().read_original(last.id)?.bytes() == new.original,
        )
    }

    /// Adds the messages the conversation does not have yet, and says how
    /// many. A stored message never changes: an edited one is another
    /// message after the same parent, and one the export left out stays.
    fn import_messages(
        &self,
        source: &Source,
        version: &SourceVersion,
        messages: &[CandidateMessage<'_>],
    ) -> Result<u32, SourceError> {
        let conversation = conversation_of(self.tx, self.scope, source.id)?;
        let mut unmatched = Unmatched::new();
        for m in list_messages(self.tx, self.scope, conversation.id, 0, u32::MAX)? {
            let text = self.reader().read_message(m.id)?.bytes().to_vec();
            unmatched
                .entry((m.parent, m.role, text))
                .or_default()
                .push_back(Stored {
                    id: m.id,
                    sent_at: m.sent_at,
                });
        }
        let mut added = 0;
        let mut ids: Vec<MessageId> = Vec::with_capacity(messages.len());
        for m in messages {
            // `read` checked that a parent comes first
            let parent = m.parent.and_then(|at| ids.get(at).copied());
            let id = match take(&mut unmatched, parent, m) {
                Some(id) => id,
                None => {
                    added += 1;
                    self.add_message(&NewMessage {
                        conversation_id: conversation.id,
                        source_version_id: version.id,
                        parent,
                        role: m.role,
                        sent_at: m.sent_at,
                        text: &m.text,
                        created_by: version.created_by,
                    })?
                    .id
                }
            };
            ids.push(id);
        }
        Ok(added)
    }
}

impl Reader<'_, '_> {
    /// What the source's own program calls it, or `None` if it was not
    /// imported.
    pub fn read_external_id(&self, id: SourceId) -> Result<Option<Opened>, SourceError> {
        let source = get_source(self.tx, self.scope, id)?;
        let mut stmt = self
            .tx
            .prepare("SELECT external_content_id FROM source_identity WHERE source_id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let content: ContentId = parsed(row, "external_content_id")?;
        self.opened(&source, content, source.created_by, Origin::Imported)
            .map(Some)
    }
}
