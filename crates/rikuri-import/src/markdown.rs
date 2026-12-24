//! A folder of Markdown notes, such as an Obsidian vault (Stage Plan S01.05,
//! ADR 0021 §7). Each file is one note, kept as it is: its links and its
//! frontmatter are part of its text, and nothing here interprets them.

use rikuri_domain::{MAX_TITLE_CHARS, SourceKind, note_path};

use crate::ImportErrorCode::{Malformed, NotRecognized};
use crate::{Body, Candidate, ImportError, Importer, LeftOut, SnapshotFile};

/// Reads notes whose paths begin with the name of their folder, such as
/// `Home/Plans/Garden.md`. That path is what a note is known by.
pub struct Markdown;

impl Importer for Markdown {
    fn tag(&self) -> &'static str {
        "markdown/1"
    }

    fn kind(&self) -> SourceKind {
        SourceKind::MarkdownNote
    }

    fn inspect(&self, files: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        if files.is_empty() {
            return Err(ImportError::new(NotRecognized, "no note"));
        }
        for (index, file) in files.iter().enumerate() {
            let refused = |why| Err(ImportError::new(NotRecognized, why).at(index));
            if note_path(file.path).is_none() {
                return refused("not a Markdown note (.md)");
            }
            // without it, the notes of two folders could not be told apart
            if !file.path.contains('/') {
                return refused("a note without its folder: import the folder");
            }
        }
        Ok(())
    }

    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        files
            .iter()
            .enumerate()
            .map(|(index, file)| {
                note(file).ok_or_else(|| {
                    ImportError::new(Malformed, "a note is not UTF-8 text").at(index)
                })
            })
            .collect()
    }
}

fn note<'a>(file: &SnapshotFile<'a>) -> Option<Candidate<'a>> {
    std::str::from_utf8(file.bytes).ok()?;
    let name = note_path(file.path)?;
    // of a longer one the end, which says most
    let start = name.char_indices().rev().nth(MAX_TITLE_CHARS - 1);
    Some(Candidate {
        external_id: file.path.into(),
        title: Some(name[start.map_or(0, |(at, _)| at)..].into()),
        original: file.bytes.into(),
        body: Body::Note,
        left_out: LeftOut::default(),
    })
}
