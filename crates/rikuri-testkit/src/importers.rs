//! Two small importers (S01.03): one for chats in one file, one for a folder
//! of notes. They stand in for ChatGPT (S01.04) and Markdown (S01.05).

use rikuri_domain::{SourceKind, Timestamp};
use rikuri_import::ImportErrorCode::{Malformed, NotRecognized, UnsupportedFormat};
use rikuri_import::{
    Body, Candidate, CandidateMessage, ImportError, Importer, LeftOut, SnapshotFile,
};

/// `toychat 1`, then `chat ID<TAB>TITLE` and
/// `msg PARENT ROLE TIME<TAB>TEXT` lines, then `end`.
pub struct ToyChat;

fn bad(reason: &'static str) -> ImportError {
    ImportError::new(Malformed, reason)
}

fn number<T: std::str::FromStr>(word: Option<&str>) -> Result<Option<T>, ImportError> {
    match word {
        Some("-") => Ok(None),
        Some(n) => n.parse().map(Some).map_err(|_| bad("not a number")),
        None => Err(bad("a field is missing")),
    }
}

impl Importer for ToyChat {
    fn tag(&self) -> &'static str {
        "toychat/1"
    }
    fn kind(&self) -> SourceKind {
        SourceKind::ChatgptConversation
    }
    fn inspect(&self, files: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        let [file] = files else {
            return Err(ImportError::new(NotRecognized, "not one file"));
        };
        match file.bytes.strip_prefix(b"toychat ") {
            Some(rest) if rest.starts_with(b"1\n") => Ok(()),
            Some(_) => Err(ImportError::new(UnsupportedFormat, "another version")),
            None => Err(ImportError::new(NotRecognized, "not a toy chat")),
        }
    }
    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        let file = files.first().ok_or_else(|| bad("no file"))?;
        let text = std::str::from_utf8(file.bytes).map_err(|_| bad("not text"))?;
        let body = text
            .strip_prefix("toychat 1\n")
            .and_then(|t| t.strip_suffix("end\n"))
            .ok_or_else(|| bad("cut short"))?;
        let mut out: Vec<Candidate<'a>> = Vec::new();
        for part in body.split_inclusive("chat ").filter(|p| *p != "chat ") {
            let part = part.strip_suffix("chat ").unwrap_or(part);
            let (head, lines) = part.split_once('\n').ok_or_else(|| bad("no line"))?;
            let (id, title) = head.split_once('\t').ok_or_else(|| bad("no title"))?;
            let mut messages = Vec::new();
            for line in lines.lines() {
                let (fields, text) = line.split_once('\t').ok_or_else(|| bad("no text"))?;
                let mut words = fields.split(' ');
                if words.next() != Some("msg") {
                    return Err(bad("an unknown line"));
                }
                messages.push(CandidateMessage {
                    parent: number(words.next())?,
                    role: words
                        .next()
                        .and_then(|r| r.parse().ok())
                        .ok_or_else(|| bad("an unknown role"))?,
                    sent_at: number(words.next())?.map(Timestamp),
                    text: text.into(),
                });
            }
            out.push(Candidate {
                external_id: id.into(),
                title: (!title.is_empty()).then(|| title.into()),
                original: part.as_bytes().into(),
                body: Body::Conversation(messages),
                left_out: LeftOut::default(),
            });
        }
        Ok(out)
    }
}

/// Every file is a note, called by its path. A note must be text.
pub struct ToyNotes;

impl Importer for ToyNotes {
    fn tag(&self) -> &'static str {
        "toynotes/1"
    }
    fn kind(&self) -> SourceKind {
        SourceKind::MarkdownNote
    }
    fn inspect(&self, files: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        if files.iter().any(|f| f.path.ends_with(".canvas")) {
            return Err(ImportError::new(UnsupportedFormat, "a canvas"));
        }
        if files.iter().any(|f| !f.path.ends_with(".md")) {
            return Err(ImportError::new(NotRecognized, "not a note"));
        }
        Ok(())
    }
    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                std::str::from_utf8(f.bytes).map_err(|_| bad("not text").at(i))?;
                Ok(Candidate {
                    external_id: f.path.into(),
                    title: Some(f.path.trim_end_matches(".md").into()),
                    original: f.bytes.into(),
                    body: Body::Note,
                    left_out: LeftOut::default(),
                })
            })
            .collect()
    }
}
