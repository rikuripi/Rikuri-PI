//! Running an importer and checking what it returned.

use std::collections::HashSet;
use std::fmt;

use rikuri_domain::{SourceKind, is_importer_tag, is_title};

use crate::{
    Body, Candidate, CandidateMessage, ImportError, ImportErrorCode, Importer, LeftOut,
    SnapshotFile,
};

/// The most conversations or notes in one import.
pub const MAX_CANDIDATES: usize = 100_000;
/// The most messages in one conversation.
pub const MAX_MESSAGES: usize = 100_000;
/// The largest original or message: what `rikuri-content` stores in one piece.
pub const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;
/// The longest external ID.
pub const MAX_EXTERNAL_ID_BYTES: usize = 4096;

/// Candidates that keep every rule of the contract. Made only by [`read`].
pub struct Checked<'a> {
    importer: &'a dyn Importer,
    candidates: Vec<Candidate<'a>>,
}

impl fmt::Debug for Checked<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checked")
            .field("tag", &self.tag())
            .field("candidates", &self.candidates)
            .finish()
    }
}

impl<'a> Checked<'a> {
    /// The importer that made them.
    pub fn tag(&self) -> &'static str {
        self.importer.tag()
    }

    pub fn kind(&self) -> SourceKind {
        self.importer.kind()
    }

    pub fn candidates(&self) -> &[Candidate<'a>] {
        &self.candidates
    }

    /// Whether `candidate` is from before `stored`, the original of a version
    /// of the same conversation or note. Not when either does not say.
    pub fn is_older(&self, candidate: &Candidate<'_>, stored: &[u8]) -> bool {
        let at = |original| self.importer.updated_at(original);
        matches!((at(&candidate.original), at(stored)), (Some(new), Some(old)) if new < old)
    }

    /// What all of them leave out.
    pub fn left_out(&self) -> LeftOut {
        let mut all = LeftOut::default();
        self.candidates.iter().for_each(|c| all.add(c.left_out));
        all
    }
}

/// Reads an export with `importer`: all of it, checked, or an error.
pub fn read<'a>(
    importer: &'a dyn Importer,
    files: &[SnapshotFile<'a>],
) -> Result<Checked<'a>, ImportError> {
    if !is_importer_tag(importer.tag()) {
        return Err(invalid("the importer's tag cannot be stored"));
    }
    importer.inspect(files)?;
    let checked = Checked {
        importer,
        candidates: importer.parse(files)?,
    };
    if checked.candidates.len() > MAX_CANDIDATES {
        return Err(too_large("too many conversations or notes in one import"));
    }
    let mut seen = HashSet::new();
    for (index, candidate) in checked.candidates.iter().enumerate() {
        check(checked.kind(), candidate).map_err(|e| e.at(index))?;
        if !seen.insert(candidate.external_id.as_ref()) {
            return Err(invalid("two items have the same external ID").at(index));
        }
    }
    Ok(checked)
}

fn invalid(reason: &'static str) -> ImportError {
    ImportError::new(ImportErrorCode::InvalidCandidate, reason)
}

fn too_large(reason: &'static str) -> ImportError {
    ImportError::new(ImportErrorCode::TooLarge, reason)
}

fn check(kind: SourceKind, candidate: &Candidate<'_>) -> Result<(), ImportError> {
    if candidate.external_id.is_empty() {
        return Err(invalid("an item has no external ID"));
    }
    if candidate.external_id.len() > MAX_EXTERNAL_ID_BYTES {
        return Err(too_large("an external ID is too long"));
    }
    if candidate.title.as_deref().is_some_and(|t| !is_title(t)) {
        return Err(invalid("a title is empty or too long"));
    }
    if candidate.original.len() > MAX_TEXT_BYTES {
        return Err(too_large("one conversation or note is too large"));
    }
    match &candidate.body {
        Body::Conversation(messages) if kind.is_conversation() => check_messages(messages),
        Body::Note if !kind.is_conversation() => Ok(()),
        _ => Err(invalid("an item is not of the importer's kind")),
    }
}

fn check_messages(messages: &[CandidateMessage<'_>]) -> Result<(), ImportError> {
    if messages.len() > MAX_MESSAGES {
        return Err(too_large("a conversation has too many messages"));
    }
    for (index, message) in messages.iter().enumerate() {
        if message.parent.is_some_and(|parent| parent >= index) {
            return Err(invalid("a message comes before the one it follows"));
        }
        if message.text.len() > MAX_TEXT_BYTES {
            return Err(too_large("a message is too large"));
        }
    }
    Ok(())
}
