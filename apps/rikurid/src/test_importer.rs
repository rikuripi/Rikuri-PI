//! The importer of `crash-injection` builds, for the crash matrix. Each line
//! of the one file is a chat: its ID, a tab, and its only message, which is
//! also its title.

use rikuri_domain::{MessageRole, SourceKind};
use rikuri_import::{
    Body, Candidate, CandidateMessage, ImportError, ImportErrorCode, Importer, LeftOut,
    SnapshotFile,
};

pub struct Lines;

impl Importer for Lines {
    fn tag(&self) -> &'static str {
        "lines/1"
    }

    fn kind(&self) -> SourceKind {
        SourceKind::ChatgptConversation
    }

    fn inspect(&self, files: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        match files {
            [_] => Ok(()),
            _ => Err(ImportError::new(
                ImportErrorCode::NotRecognized,
                "not one file",
            )),
        }
    }

    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        let bad = |reason| ImportError::new(ImportErrorCode::Malformed, reason);
        let file = files.first().ok_or_else(|| bad("no file"))?;
        let text = std::str::from_utf8(file.bytes).map_err(|_| bad("not text"))?;
        text.lines()
            .map(|line| {
                let (id, words) = line.split_once('\t').ok_or_else(|| bad("no tab"))?;
                Ok(Candidate {
                    external_id: id.into(),
                    title: Some(words.into()),
                    original: line.as_bytes().into(),
                    body: Body::Conversation(vec![CandidateMessage {
                        parent: None,
                        role: MessageRole::User,
                        sent_at: None,
                        text: words.into(),
                    }]),
                    left_out: LeftOut::default(),
                })
            })
            .collect()
    }
}
