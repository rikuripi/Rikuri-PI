//! What goes into an importer and what comes out. `Debug` never shows
//! imported text, names or paths.

use std::borrow::Cow;
use std::fmt;

use rikuri_domain::{MessageRole, Timestamp};
use serde::Serialize;

/// One file of an export.
#[derive(Clone, Copy)]
pub struct SnapshotFile<'a> {
    /// Where it was, relative to the export, with `/` between names.
    pub path: &'a str,
    pub bytes: &'a [u8],
}

impl fmt::Debug for SnapshotFile<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SnapshotFile")
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// What could become one source: one conversation or one note.
#[derive(Clone, PartialEq, Eq)]
pub struct Candidate<'a> {
    /// What the other program calls it. The same conversation or note has
    /// the same one in every export, and no other has it: this is how a
    /// repeated import is recognised (ADR 0021).
    pub external_id: Cow<'a, str>,
    pub title: Option<Cow<'a, str>>,
    /// Its part of the export, byte for byte.
    pub original: Cow<'a, [u8]>,
    pub body: Body<'a>,
    pub left_out: LeftOut,
}

/// What a conversation or note has that its text here does not, in numbers.
/// The original still has all of it but the files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    /// Pictures, sound and other files that belong to a message.
    pub files: u64,
    /// Messages its own program does not show, such as a model's working.
    pub hidden: u64,
    /// Messages, or parts of one, that the importer cannot read.
    pub unknown: u64,
}

impl LeftOut {
    pub fn add(&mut self, more: LeftOut) {
        self.files += more.files;
        self.hidden += more.hidden;
        self.unknown += more.unknown;
    }
}

impl fmt::Debug for Candidate<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Candidate")
            .field("len", &self.original.len())
            .field("body", &self.body)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body<'a> {
    /// The messages, each after the one it follows.
    Conversation(Vec<CandidateMessage<'a>>),
    /// The original is the note.
    Note,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CandidateMessage<'a> {
    /// The place in this list, counted from 0, of the message it follows.
    pub parent: Option<usize>,
    pub role: MessageRole,
    /// When it was sent. Part of what makes it the same message in a later
    /// export, so the importer must read the same time the same way.
    pub sent_at: Option<Timestamp>,
    /// May be empty: a message that held only an image has no text.
    pub text: Cow<'a, str>,
}

impl fmt::Debug for CandidateMessage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CandidateMessage")
            .field("parent", &self.parent)
            .field("role", &self.role)
            .field("len", &self.text.len())
            .finish_non_exhaustive()
    }
}
