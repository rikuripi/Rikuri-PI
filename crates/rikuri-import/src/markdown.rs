//! A folder of Markdown notes, such as an Obsidian vault (Stage Plan S01.05,
//! ADR 0021 §7). Each file is one note, kept as it is: its links and its
//! frontmatter are part of its text, and nothing here interprets them, but
//! for the mark of a page that Rikuri generated: such a page is refused.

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
                let text = std::str::from_utf8(file.bytes).map_err(|_| {
                    ImportError::new(Malformed, "a note is not UTF-8 text").at(index)
                })?;
                if is_generated(text) {
                    return Err(ImportError::new(NotRecognized, GENERATED).at(index));
                }
                Ok(note(file))
            })
            .collect()
    }
}

const GENERATED: &str = "a page that Rikuri generated is not a note: move it out of the folder, \
                         or, if you made it a note of your own, take the line \"generator\" out \
                         of its properties";

/// Whether `text` is a page of `rikuri-projection`, of any version, as its
/// properties say (ADR 0022 §4). An editor may have written them anew, so
/// they are read as lines, wherever the mark is among them.
fn is_generated(text: &str) -> bool {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    let mut marked = false;
    for line in lines {
        if line.trim_end() == "---" {
            return marked;
        }
        marked |= line.strip_prefix("generator:").is_some_and(|value| {
            let value = value.trim().trim_matches(['"', '\'']);
            value.starts_with("rikuri-projection/")
        });
    }
    // never closed, so these are no properties
    false
}

fn note<'a>(file: &SnapshotFile<'a>) -> Candidate<'a> {
    // `inspect` saw that it is one
    let name = note_path(file.path).unwrap_or(file.path);
    // of a longer one the end, which says most
    let start = name.char_indices().rev().nth(MAX_TITLE_CHARS - 1);
    Candidate {
        external_id: file.path.into(),
        title: Some(name[start.map_or(0, |(at, _)| at)..].into()),
        original: file.bytes.into(),
        body: Body::Note,
        left_out: LeftOut::default(),
    }
}
