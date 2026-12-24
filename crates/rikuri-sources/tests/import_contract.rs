//! S01.03: the contract suite every importer passes, and what an import
//! does to the store. A repeated import adds nothing, a failed one leaves
//! nothing, and a forgotten conversation stays forgotten.

use proptest::prelude::*;
use rikuri_content::{ContentStore, SecretKey};
use rikuri_domain::{
    ActorId, InstructionAuthority, MessageRole, PrivacyClass, SourceId, SourceKind, SpaceId,
    Timestamp,
};
use rikuri_import::*;
use rikuri_knowledge::{KnowledgeError, SpaceScope, create_personal_space};
use rikuri_sources::*;
use rikuri_storage::Store;
use rikuri_storage::rusqlite::Connection;
use rikuri_testkit::chatgpt;
use rikuri_testkit::importers::{ToyChat, ToyNotes};
use rikuri_testkit::markdown;
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        pub dir: tempfile::TempDir,
        pub store: Store,
        pub content: ContentStore,
        pub ids: FixtureIds,
        pub owner: ActorId,
        pub space: SpaceId,
        pub scope: SpaceScope,
        pub other: ActorId,
        pub other_space: SpaceId,
        pub other_scope: SpaceScope,
    }

    pub fn open(dir: &tempfile::TempDir) -> (Store, ContentStore) {
        let store = Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[
                &rikuri_knowledge::MIGRATIONS,
                &rikuri_content::MIGRATIONS,
                &rikuri_sources::MIGRATIONS,
                &rikuri_sources::IMPORT_MIGRATIONS,
            ],
        )
        .unwrap();
        let content = ContentStore::open(
            &dir.path().join("content/encrypted-blobs"),
            SecretKey::from_bytes([7; 32]),
        )
        .unwrap();
        (store, content)
    }

    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let (store, content) = open(&dir);
        let ids = FixtureIds::sequential(T0);
        let make = |name| {
            let owner = ActorId::generate(&ids).unwrap();
            let (space, scope) = store
                .write(|tx| {
                    let space = create_personal_space(tx, &ids, T0_TIME, owner, name)?;
                    Ok::<_, KnowledgeError>((space.id, SpaceScope::for_owner(tx, owner)?))
                })
                .unwrap();
            (owner, space, scope)
        };
        let (owner, space, scope) = make("mine");
        let (other, other_space, other_scope) = make("theirs");
        World {
            dir,
            store,
            content,
            ids,
            owner,
            space,
            scope,
            other,
            other_space,
            other_scope,
        }
    }

    pub const TABLES: [&str; 7] = [
        "source",
        "source_version",
        "conversation",
        "message",
        "source_identity",
        "content_item",
        "content_unit",
    ];

    impl World {
        pub fn request(&self) -> ImportRequest {
            ImportRequest {
                space_id: self.space,
                privacy_class: PrivacyClass::Private,
                created_by: self.owner,
                captured_at: Timestamp(1_000),
                bring_back: [].into(),
            }
        }

        pub fn store_as(
            &self,
            scope: &SpaceScope,
            request: &ImportRequest,
            checked: &Checked<'_>,
        ) -> Result<Vec<Imported>, SourceError> {
            self.store.write(|tx| {
                Writer {
                    tx,
                    scope,
                    content: &self.content,
                    ids: &self.ids,
                    now: T0_TIME,
                }
                .import(request, checked)
            })
        }

        pub fn import_with(
            &self,
            request: &ImportRequest,
            importer: &dyn Importer,
            files: &[SnapshotFile<'_>],
        ) -> Vec<Imported> {
            let checked = read(importer, files).unwrap();
            self.store_as(&self.scope, request, &checked).unwrap()
        }

        pub fn import(&self, importer: &dyn Importer, files: &[SnapshotFile<'_>]) -> Vec<Imported> {
            self.import_with(&self.request(), importer, files)
        }

        pub fn chats(&self, text: &str) -> Vec<Imported> {
            self.import(&ToyChat, &chat_file(text))
        }

        pub fn read<T>(
            &self,
            f: impl FnOnce(&Reader<'_, '_>) -> Result<T, SourceError>,
        ) -> Result<T, SourceError> {
            self.store.read(|tx| {
                f(&Reader {
                    tx,
                    scope: &self.scope,
                    content: &self.content,
                })
            })
        }

        /// A note captured by hand, not imported.
        pub fn typed(&self) -> Captured {
            let new = NewSource {
                space_id: self.space,
                kind: SourceKind::MarkdownNote,
                privacy_class: PrivacyClass::Private,
            };
            let version = NewVersion {
                original: b"typed",
                title: None,
                importer: None,
                captured_at: T0_TIME,
                created_by: self.owner,
            };
            self.store
                .write(|tx| {
                    Writer {
                        tx,
                        scope: &self.scope,
                        content: &self.content,
                        ids: &self.ids,
                        now: T0_TIME,
                    }
                    .capture_source(&new, &version)
                })
                .unwrap()
        }

        /// Every version of a source, oldest first: title and original.
        pub fn captured(&self, id: SourceId) -> Vec<(Option<String>, String)> {
            self.read(|r| {
                versions(r.tx, r.scope, id)?
                    .iter()
                    .map(|v| {
                        let title = r.read_title(v.id)?;
                        Ok((title.as_ref().map(text), text(&r.read_original(v.id)?)))
                    })
                    .collect()
            })
            .unwrap()
        }

        /// Every message: its text, and that of the one it follows.
        pub fn thread(&self, id: SourceId) -> Vec<(String, Option<String>)> {
            self.read(|r| {
                let c = conversation_of(r.tx, r.scope, id)?;
                list_messages(r.tx, r.scope, c.id, 0, u32::MAX)?
                    .iter()
                    .map(|m| {
                        let parent = m.parent.map(|p| r.read_message(p)).transpose()?;
                        Ok((text(&r.read_message(m.id)?), parent.as_ref().map(text)))
                    })
                    .collect()
            })
            .unwrap()
        }

        /// When each message was sent, in stored order.
        pub fn times(&self, id: SourceId) -> Vec<Option<i64>> {
            self.read(|r| {
                let c = conversation_of(r.tx, r.scope, id)?;
                let messages = list_messages(r.tx, r.scope, c.id, 0, u32::MAX)?;
                Ok(messages
                    .iter()
                    .map(|m| m.sent_at.map(Timestamp::millis))
                    .collect())
            })
            .unwrap()
        }

        pub fn forget(&self, id: SourceId) {
            let source = self.read(|r| get_source(r.tx, r.scope, id)).unwrap();
            self.store
                .write(|tx| {
                    self.content
                        .forget(tx, T0_TIME, source.space_id, source.deletion_unit_id)
                })
                .unwrap();
            assert!(self.content.purge(&self.store).unwrap().failed.is_empty());
        }

        /// How many rows each table has.
        pub fn counts(&self) -> Vec<i64> {
            TABLES
                .iter()
                .map(|t| {
                    self.store
                        .read(|tx| {
                            let sql = format!("SELECT count(*) FROM {t}");
                            Ok::<_, SourceError>(tx.query_row(&sql, [], |r| r.get(0))?)
                        })
                        .unwrap()
                })
                .collect()
        }

        /// The database as another program sees it, with no settings that
        /// help the rules.
        pub fn raw(&self) -> Connection {
            let db = Connection::open(self.dir.path().join("state/rikuri.db")).unwrap();
            db.execute_batch("PRAGMA foreign_keys = OFF; PRAGMA recursive_triggers = OFF")
                .unwrap();
            db
        }
    }

    pub fn text(opened: &Opened) -> String {
        String::from_utf8(opened.bytes().to_vec()).unwrap()
    }

    pub fn file<'a>(path: &'a str, text: &'a str) -> SnapshotFile<'a> {
        SnapshotFile {
            path,
            bytes: text.as_bytes(),
        }
    }

    pub fn chat_file(text: &str) -> [SnapshotFile<'_>; 1] {
        [file("chats.txt", text)]
    }
}
use support::*;

const CHATS: &str = "toychat 1\n\
    chat c-1\tHoliday plans\n\
    msg - user 100\tWhere is the blue suitcase?\n\
    msg 0 assistant 200\tBehind the piano.\n\
    chat c-2\t\n\
    msg - user -\t日本語のメモ 🧳\n\
    end\n";
/// `CHATS` a month later: c-1 has a new title, an edited question with an
/// answer, and one more message; c-2 is as it was; c-3 is new.
const CHATS_LATER: &str = "toychat 1\n\
    chat c-1\tHoliday plans, final\n\
    msg - user 100\tWhere is the blue suitcase?\n\
    msg 0 assistant 200\tBehind the piano.\n\
    msg 1 user 300\tThanks.\n\
    msg - user 400\tWhere is the red suitcase?\n\
    msg 3 assistant 500\tBehind the piano.\n\
    chat c-2\t\n\
    msg - user -\t日本語のメモ 🧳\n\
    chat c-3\tNew\n\
    end\n";

// ------------------------------------------------------ the shared suite

#[cfg(test)]
mod suite {
    use super::*;

    /// Files that show an importer keeping the contract.
    pub struct Case<'a> {
        pub importer: &'a dyn Importer,
        pub export: Vec<SnapshotFile<'a>>,
        /// The same source later: its first item changed, nothing gone.
        pub later: Vec<SnapshotFile<'a>>,
        pub refused: Vec<(Vec<SnapshotFile<'a>>, ImportErrorCode)>,
    }

    pub fn keeps_the_contract(case: &Case<'_>) {
        let tag = case.importer.tag();
        let w = world();
        let empty = w.counts();

        // inspect and parse: refusals have their code
        for (files, code) in &case.refused {
            let e = read(case.importer, files).expect_err(tag);
            assert_eq!(e.code, *code, "{tag}: {e}");
        }

        // any one file cut short anywhere: refused, or read as a smaller
        // export; never a panic
        for (which, file) in case.export.iter().enumerate() {
            for end in 0..file.bytes.len() {
                let mut files = case.export.clone();
                files[which].bytes = &file.bytes[..end];
                let _ = read(case.importer, &files);
            }
        }
        assert_eq!(w.counts(), empty, "{tag}: reading writes nothing");

        // the same files give the same candidates
        let checked = read(case.importer, &case.export).unwrap();
        let again = read(case.importer, &case.export).unwrap();
        assert_eq!(checked.candidates(), again.candidates(), "{tag}");
        assert!(!checked.candidates().is_empty(), "{tag}");

        // stored as given, with provenance and no authority
        let first = w.import(case.importer, &case.export);
        assert_eq!(first.len(), checked.candidates().len());
        for (item, candidate) in first.iter().zip(checked.candidates()) {
            assert!(matches!(item.outcome, ImportOutcome::Created { .. }));
            w.read(|r| {
                let id = r.read_external_id(item.source_id)?.unwrap();
                assert_eq!(id.bytes(), candidate.external_id.as_bytes());
                let version = &versions(r.tx, r.scope, item.source_id)?[0];
                assert_eq!(version.importer.as_deref(), Some(tag));
                assert_eq!(version.captured_at, Timestamp(1_000));
                let original = r.read_original(version.id)?;
                assert_eq!(original.bytes(), candidate.original.as_ref());
                for opened in [&id, &original] {
                    let authority = opened.provenance().instruction_authority();
                    assert_eq!(authority, InstructionAuthority::None);
                }
                Ok(())
            })
            .unwrap();
        }

        // again: nothing at all is written
        let stored = w.counts();
        let repeated = w.import(case.importer, &case.export);
        for (item, before) in repeated.iter().zip(&first) {
            assert_eq!(item.source_id, before.source_id, "{tag}");
            assert_eq!(item.outcome, ImportOutcome::Unchanged, "{tag}");
        }
        assert_eq!(w.counts(), stored, "{tag}");

        // later: the changed item gains a version and keeps the first
        let later = w.import(case.importer, &case.later);
        let changed = later
            .iter()
            .find(|i| i.source_id == first[0].source_id)
            .unwrap();
        assert!(matches!(changed.outcome, ImportOutcome::Updated { .. }));
        let kept = w.captured(changed.source_id);
        assert_eq!(kept.len(), 2, "{tag}");
        assert_eq!(
            kept[0].1.as_bytes(),
            checked.candidates()[0].original.as_ref()
        );
        let stored = w.counts();
        let repeated = w.import(case.importer, &case.later);
        assert!(
            repeated
                .iter()
                .all(|i| i.outcome == ImportOutcome::Unchanged)
        );
        assert_eq!(w.counts(), stored, "{tag}");
    }
}
use suite::*;

#[test]
fn every_importer_keeps_the_contract() {
    use ImportErrorCode::{InvalidCandidate, Malformed, NotRecognized, UnsupportedFormat};
    keeps_the_contract(&Case {
        importer: &ToyChat,
        export: chat_file(CHATS).to_vec(),
        later: chat_file(CHATS_LATER).to_vec(),
        refused: vec![
            (chat_file("a letter").to_vec(), NotRecognized),
            (chat_file("toychat 2\nend\n").to_vec(), UnsupportedFormat),
            (chat_file(&CHATS[..CHATS.len() - 1]).to_vec(), Malformed),
            (
                chat_file("toychat 1\nchat a\t\nchat a\t\nend\n").to_vec(),
                InvalidCandidate,
            ),
        ],
    });
    keeps_the_contract(&Case {
        importer: &ChatGpt,
        export: vec![
            file("conversations-000.json", chatgpt::REPRESENTATIVE),
            file("conversations-001.json", chatgpt::MINIMUM),
        ],
        later: chat_file(chatgpt::LATER).to_vec(),
        refused: vec![
            (vec![], NotRecognized),
            (chat_file("<html>").to_vec(), NotRecognized),
            (chat_file("PK\x03\x04").to_vec(), UnsupportedFormat),
            (
                chat_file(chatgpt::CHANGED_SCHEMA).to_vec(),
                UnsupportedFormat,
            ),
            (
                chat_file(chatgpt::MINIMUM.trim_end_matches("]\n")).to_vec(),
                Malformed,
            ),
            (
                vec![
                    file("1", chatgpt::REPRESENTATIVE),
                    file("2", chatgpt::REPRESENTATIVE),
                ],
                InvalidCandidate,
            ),
        ],
    });
    keeps_the_contract(&Case {
        importer: &ToyNotes,
        export: vec![file("a/Plan.md", "Plan A 日本語"), file("b/Plan.md", "")],
        later: vec![file("a/Plan.md", "Plan B"), file("b/Plan.md", "")],
        refused: vec![
            (vec![file("photo.jpg", "")], NotRecognized),
            (vec![file("board.canvas", "")], UnsupportedFormat),
            (
                vec![SnapshotFile {
                    path: "a.md",
                    bytes: b"\xff",
                }],
                Malformed,
            ),
        ],
    });
    keeps_the_contract(&Case {
        importer: &Markdown,
        export: folder(markdown::VAULT),
        later: folder(markdown::LATER),
        refused: vec![
            (vec![], NotRecognized),
            (vec![file("Home/photo.jpg", "")], NotRecognized),
            (vec![file("Plan.md", "no folder")], NotRecognized),
            (
                vec![
                    file("Home/a.md", "a"),
                    SnapshotFile {
                        path: "Home/b.md",
                        bytes: b"\xff",
                    },
                ],
                Malformed,
            ),
            (
                vec![file("Home/a.md", "a"), file("Home/a.md", "b")],
                InvalidCandidate,
            ),
        ],
    });
}

fn folder<'a>(notes: &[(&'a str, &'a str)]) -> Vec<SnapshotFile<'a>> {
    notes.iter().map(|(path, text)| file(path, text)).collect()
}

// --------------------------------------------------- what an import does

/// S01.05: the folder's name is part of what a note is known by.
#[test]
fn two_vaults_with_the_same_paths_stay_apart() {
    let w = world();
    let home = w.import(&Markdown, &folder(&[("Home/Plan.md", "dig")]));
    let work = w.import(&Markdown, &folder(&[("Work/Plan.md", "ship")]));
    assert!(matches!(work[0].outcome, ImportOutcome::Created { .. }));
    assert_eq!(w.captured(home[0].source_id).len(), 1);
    // a note that left the folder stays, and one under another name is new
    let moved = w.import(&Markdown, &folder(&[("Home/Old/Plan.md", "dig")]));
    assert!(matches!(moved[0].outcome, ImportOutcome::Created { .. }));
    assert_eq!(w.captured(home[0].source_id).len(), 1);
}

/// F2, T01.05: whatever is imported again, and in whatever order, nothing is
/// added but what was never there.
#[test]
fn an_older_export_adds_only_chats_that_are_new() {
    let w = world();
    let gpt = |text: &str| w.import(&ChatGpt, &chat_file(text));
    let later = gpt(chatgpt::LATER);
    let stored = w.counts();
    let older = gpt(chatgpt::REPRESENTATIVE);
    assert_eq!(older[0].source_id, later[0].source_id);
    assert_eq!(older[0].outcome, ImportOutcome::Older);
    assert_eq!(older[1].outcome, ImportOutcome::Unchanged);
    assert_eq!(w.counts(), stored);
    let last = w.captured(later[0].source_id);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].0.as_deref(), Some("Holiday plans, final"));
    // a chat that only the old export has
    let more = gpt(chatgpt::MINIMUM);
    assert!(matches!(more[0].outcome, ImportOutcome::Created { .. }));

    // a chat changed without a new time is not older
    let renamed = chatgpt::LATER.replace("plans, final", "plans, finally");
    assert!(matches!(
        gpt(&renamed)[0].outcome,
        ImportOutcome::Updated { messages: 0, .. }
    ));
    let stored = w.counts();
    for text in [
        chatgpt::REPRESENTATIVE,
        chatgpt::MINIMUM,
        &renamed,
        chatgpt::REPRESENTATIVE,
    ] {
        gpt(text);
        assert_eq!(w.counts(), stored);
    }

    // one that was forgotten is that, however old the export is
    w.forget(later[0].source_id);
    assert_eq!(
        gpt(chatgpt::REPRESENTATIVE)[0].outcome,
        ImportOutcome::SkippedForgotten
    );
}

#[test]
fn a_later_export_adds_only_what_is_new() {
    let w = world();
    let first = w.chats(CHATS);
    let later = w.chats(CHATS_LATER);
    let (chat, same, new) = (later[0], later[1], later[2]);
    assert_eq!(chat.source_id, first[0].source_id);
    assert!(matches!(
        chat.outcome,
        ImportOutcome::Updated { messages: 3, .. }
    ));
    assert_eq!(same.outcome, ImportOutcome::Unchanged);
    assert!(matches!(
        new.outcome,
        ImportOutcome::Created { messages: 0, .. }
    ));
    let titles: Vec<_> = w
        .captured(chat.source_id)
        .into_iter()
        .map(|v| v.0)
        .collect();
    assert_eq!(
        titles,
        [
            Some("Holiday plans".to_owned()),
            Some("Holiday plans, final".to_owned())
        ]
    );
    let said = |text: &str, after: Option<&str>| (text.to_owned(), after.map(str::to_owned));
    assert_eq!(
        w.thread(chat.source_id),
        [
            said("Where is the blue suitcase?", None),
            said("Behind the piano.", Some("Where is the blue suitcase?")),
            said("Thanks.", Some("Behind the piano.")),
            said("Where is the red suitcase?", None),
            said("Behind the piano.", Some("Where is the red suitcase?")),
        ]
    );
    // each message says which version it was first seen in, and when it was
    // sent
    w.read(|r| {
        let ImportOutcome::Updated {
            source_version_id, ..
        } = chat.outcome
        else {
            panic!("updated");
        };
        let c = conversation_of(r.tx, r.scope, chat.source_id)?;
        let messages = list_messages(r.tx, r.scope, c.id, 0, 10)?;
        for (i, m) in messages.iter().enumerate() {
            assert_eq!(m.source_version_id == source_version_id, i >= 2);
            assert_eq!(m.sent_at, Some(Timestamp(100 * (i as i64 + 1))));
        }
        assert_eq!(messages[1].role, MessageRole::Assistant);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_rename_is_a_version_and_a_message_that_left_the_export_stays() {
    let w = world();
    let id = w.chats(CHATS)[0].source_id;
    let renamed = w.chats(&CHATS.replace("Holiday plans", "Trip"));
    assert!(matches!(
        renamed[0].outcome,
        ImportOutcome::Updated { messages: 0, .. }
    ));
    let shorter = "toychat 1\nchat c-1\tTrip\nend\n";
    assert!(matches!(
        w.chats(shorter)[0].outcome,
        ImportOutcome::Updated { messages: 0, .. }
    ));
    assert_eq!(w.captured(id).len(), 3);
    assert_eq!(w.thread(id).len(), 2);

    // only the title differs, not the original
    let note = |title: Option<&'static str>| Titled(title);
    let files = [file("n.md", "text")];
    let id = w.import(&note(Some("One")), &files)[0].source_id;
    for (title, versions) in [(Some("One"), 1), (Some("Two"), 2), (None, 3), (None, 3)] {
        w.import(&note(title), &files);
        assert_eq!(w.captured(id).len(), versions, "{title:?}");
    }
}

/// `ToyNotes` with a title from elsewhere.
struct Titled(Option<&'static str>);

impl Importer for Titled {
    fn tag(&self) -> &'static str {
        "titled/1"
    }
    fn kind(&self) -> SourceKind {
        SourceKind::MarkdownNote
    }
    fn inspect(&self, _: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        Ok(())
    }
    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        let mut out = ToyNotes.parse(files)?;
        for c in &mut out {
            c.title = self.0.map(Into::into);
        }
        Ok(out)
    }
}

#[test]
fn messages_are_told_apart_by_time_and_role_and_counted() {
    let w = world();
    let before = "toychat 1\nchat c\t\n\
        msg - user 1\tAgain?\nmsg - user 2\tAgain?\nmsg 1 assistant 3\tYes.\nend\n";
    let id = w.chats(before)[0].source_id;
    assert_eq!(w.thread(id).len(), 3, "both are kept");
    // the same two, the other way round, and a third
    let after = "toychat 1\nchat c\t\n\
        msg - user 2\tAgain?\nmsg 0 assistant 3\tYes.\nmsg - user 1\tAgain?\n\
        msg - user 4\tAgain?\nend\n";
    assert!(matches!(
        w.chats(after)[0].outcome,
        ImportOutcome::Updated { messages: 1, .. }
    ));
    // another time, no time or another role is another message; the same
    // one twice is two
    let after = "toychat 1\nchat c\t\nmsg - user 4\tAgain?\nmsg - user 4\tAgain?\n\
        msg - user 9\tAgain?\nmsg - user -\tAgain?\nmsg - tool 4\tAgain?\nend\n";
    assert!(matches!(
        w.chats(after)[0].outcome,
        ImportOutcome::Updated { messages: 4, .. }
    ));
}

/// The same question sent twice: whichever the export lists first, the
/// reply is stored once and each question keeps its own time.
#[test]
fn a_question_sent_again_is_one_new_message_in_any_order() {
    let before = "toychat 1\nchat c\t\nmsg - user 1\tAgain?\nmsg 0 assistant 2\tYes.\nend\n";
    for after in [
        "msg - user 1\tAgain?\nmsg 0 assistant 2\tYes.\nmsg - user 5\tAgain?\n",
        "msg - user 5\tAgain?\nmsg - user 1\tAgain?\nmsg 1 assistant 2\tYes.\n",
    ] {
        let w = world();
        let id = w.chats(before)[0].source_id;
        w.chats(&format!("toychat 1\nchat c\t\n{after}end\n"));
        assert_eq!(w.times(id), [Some(1), Some(2), Some(5)], "{after}");
    }
}

#[test]
fn what_was_forgotten_stays_forgotten_until_asked_for() {
    let w = world();
    let first = w.chats(CHATS);
    let gone = first[0].source_id;
    w.forget(gone);
    let stored = w.counts();
    for later in [CHATS, CHATS_LATER] {
        let again = w.chats(later);
        assert_eq!(again[0].source_id, gone);
        assert_eq!(again[0].outcome, ImportOutcome::SkippedForgotten);
        assert_eq!(again[1].outcome, ImportOutcome::Unchanged);
        if later == CHATS {
            assert_eq!(w.counts(), stored);
        }
    }

    // asked for: a new source, and the old one stays forgotten
    let mut request = w.request();
    request.bring_back = [gone].into();
    let back = w.import_with(&request, &ToyChat, &chat_file(CHATS));
    assert_ne!(back[0].source_id, gone);
    assert!(matches!(
        back[0].outcome,
        ImportOutcome::Created { messages: 2, .. }
    ));
    let old = w.read(|r| get_source(r.tx, r.scope, gone)).unwrap();
    assert!(old.forgotten_at.is_some());
    // from now on that one is the known one
    let again = w.chats(CHATS);
    assert_eq!(again[0].source_id, back[0].source_id);
    assert!(again.iter().all(|i| i.outcome == ImportOutcome::Unchanged));
    // forgotten twice: skipped again, naming the later one
    w.forget(back[0].source_id);
    let again = w.chats(CHATS);
    assert_eq!(again[0].source_id, back[0].source_id);
    assert_eq!(again[0].outcome, ImportOutcome::SkippedForgotten);
}

#[test]
fn bringing_one_back_leaves_the_others_forgotten() {
    let w = world();
    let first = w.chats(CHATS);
    let [a, b] = [first[0].source_id, first[1].source_id];
    w.forget(a);
    w.forget(b);
    let mut request = w.request();
    // asked for as normal: it was private, and stays so
    request.privacy_class = PrivacyClass::Normal;
    request.bring_back = [a].into();
    let back = w.import_with(&request, &ToyChat, &chat_file(CHATS));
    assert!(matches!(back[0].outcome, ImportOutcome::Created { .. }));
    assert_eq!(back[1].source_id, b);
    assert_eq!(back[1].outcome, ImportOutcome::SkippedForgotten);
    let new = back[0].source_id;
    let class = w.read(|r| Ok(get_source(r.tx, r.scope, new)?.privacy_class));
    assert_eq!(class.unwrap(), PrivacyClass::Private);
    // one asked for more strictly gets that
    request.privacy_class = PrivacyClass::Secret;
    request.bring_back = [b].into();
    let only_b = "toychat 1\nchat c-2\t\nend\n";
    let back = w.import_with(&request, &ToyChat, &chat_file(only_b));
    let class = w.read(|r| Ok(get_source(r.tx, r.scope, back[0].source_id)?.privacy_class));
    assert_eq!(class.unwrap(), PrivacyClass::Secret);

    // one that is live, brought back already, or not in the export: refused,
    // and nothing is stored
    let typed = w.typed().source.id;
    w.forget(typed);
    let stored = w.counts();
    for wrong in [new, a, typed] {
        let mut request = w.request();
        request.bring_back = [wrong].into();
        let files = chat_file(CHATS_LATER);
        let checked = read(&ToyChat, &files).unwrap();
        let e = w.store_as(&w.scope, &request, &checked).unwrap_err();
        assert!(e.to_string().contains("can bring back"), "{e}");
        assert_eq!(w.counts(), stored);
    }
}

#[test]
fn a_failed_import_leaves_no_row() {
    let w = world();
    let checked = read(&ToyChat, &chat_file(CHATS)).unwrap();
    let empty = w.counts();
    // the IDs run out after 0, 1, 2, … of them, until there are enough
    let mut failures = 0;
    loop {
        let limited = LimitedIds {
            ids: &w.ids,
            left: std::sync::atomic::AtomicU32::new(failures),
        };
        let result = w.store.write(|tx| {
            Writer {
                tx,
                scope: &w.scope,
                content: &w.content,
                ids: &limited,
                now: T0_TIME,
            }
            .import(&w.request(), &checked)
        });
        if result.is_ok() {
            break;
        }
        assert_eq!(w.counts(), empty, "after {failures} IDs");
        failures += 1;
        assert!(failures < 100, "never stored: {:?}", result.err());
    }
    assert!(failures > 15, "{failures}");

    // a later item is refused: the earlier ones are not stored either
    let mut stricter = w.request();
    stricter.privacy_class = PrivacyClass::LocalOnly;
    let mixed = "toychat 1\nchat new\t\nchat c-2\t\nend\n";
    let checked = read(&ToyChat, &chat_file(mixed)).unwrap();
    let before = w.counts();
    let e = w.store_as(&w.scope, &stricter, &checked).unwrap_err();
    assert!(e.to_string().contains("less restrictive"), "{e}");
    assert_eq!(w.counts(), before);
}

/// Gives a number of IDs, then fails.
struct LimitedIds<'a> {
    ids: &'a FixtureIds,
    left: std::sync::atomic::AtomicU32,
}

impl rikuri_domain::IdSource for LimitedIds<'_> {
    fn next_ulid(&self) -> Result<ulid::Ulid, rikuri_domain::IdError> {
        use std::sync::atomic::Ordering::SeqCst;
        self.left
            .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
            .map_err(|_| rikuri_domain::IdError::SourceUnavailable("none left".into()))?;
        self.ids.next_ulid()
    }
}

#[test]
fn a_known_source_keeps_its_class_and_never_takes_stricter_content() {
    let w = world();
    let id = w.chats(CHATS)[0].source_id;
    let mut request = w.request();
    request.privacy_class = PrivacyClass::Normal;
    let later = w.import_with(&request, &ToyChat, &chat_file(CHATS_LATER));
    let class = |id| {
        w.read(|r| Ok(get_source(r.tx, r.scope, id)?.privacy_class))
            .unwrap()
    };
    assert_eq!(class(id), PrivacyClass::Private);
    assert_eq!(class(later[2].source_id), PrivacyClass::Normal);
    // even when nothing changed: the owner must not think it is protected
    request.privacy_class = PrivacyClass::Secret;
    let checked = read(&ToyChat, &chat_file(CHATS)).unwrap();
    assert!(matches!(
        w.store_as(&w.scope, &request, &checked),
        Err(SourceError::Invalid(_))
    ));
}

#[test]
fn another_space_neither_sees_nor_blocks() {
    let w = world();
    let mine = w.chats(CHATS);
    let mut request = w.request();
    request.space_id = w.other_space;
    request.created_by = w.other;
    let checked = read(&ToyChat, &chat_file(CHATS)).unwrap();
    // not into a space outside the scope
    assert!(matches!(
        w.store_as(&w.scope, &request, &checked),
        Err(SourceError::NotFound { kind: "space" })
    ));
    w.forget(mine[0].source_id);
    let theirs = w.store_as(&w.other_scope, &request, &checked).unwrap();
    for item in &theirs {
        assert!(matches!(item.outcome, ImportOutcome::Created { .. }));
        let e = w.read(|r| r.read_external_id(item.source_id)).unwrap_err();
        assert!(matches!(e, SourceError::NotFound { .. }), "{e}");
    }
    let marks: i64 = w
        .raw()
        .query_row(
            "SELECT count(DISTINCT mark) FROM source_identity",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(marks, 4, "the same ID has another mark in another space");
}

#[test]
fn the_same_id_in_another_program_is_another_source() {
    let w = world();
    let chat = w.chats("toychat 1\nchat a.md\t\nend\n");
    let note = w.import(&ToyNotes, &[file("a.md", "")]);
    assert_ne!(chat[0].source_id, note[0].source_id);
}

#[test]
fn a_source_that_was_not_imported_has_no_external_id() {
    let w = world();
    let source = w.typed().source;
    assert!(w.read(|r| r.read_external_id(source.id)).unwrap().is_none());
}

#[test]
fn no_external_id_is_readable_on_disk_or_after_a_forget() {
    let w = world();
    let export = CHATS.replace("c-1", "chat-id-0123456789");
    let id = w.chats(&export)[0].source_id;
    let on_disk = |needle: &[u8]| {
        ["state", "content/encrypted-blobs"]
            .iter()
            .flat_map(|d| std::fs::read_dir(w.dir.path().join(d)).unwrap())
            .map(|f| std::fs::read(f.unwrap().path()).unwrap())
            .any(|bytes| bytes.windows(needle.len()).any(|part| part == needle))
    };
    assert!(on_disk(id.to_string().as_bytes()), "the search works");
    let marked = "chatgpt_conversation\nchat-id-0123456789";
    for forgotten in [false, true] {
        if forgotten {
            w.forget(id);
            assert!(w.read(|r| r.read_external_id(id)).is_err());
        }
        assert!(!on_disk(b"chat-id-0123456789"));
        assert!(!on_disk(b"blue suitcase"));
        // the mark is not a hash anyone could make from a guess
        for guess in ["chat-id-0123456789", marked] {
            let hash = blake3::hash(guess.as_bytes());
            assert!(!on_disk(hash.as_bytes()));
            assert!(!on_disk(hash.to_hex().as_bytes()));
        }
    }
}

#[test]
fn a_mark_moved_to_another_source_is_damage() {
    let w = world();
    let first = w.chats(CHATS);
    let db = w.raw();
    db.execute_batch(&format!(
        "DROP TRIGGER source_identity_no_update;
         CREATE TEMP TABLE m AS SELECT source_id, mark FROM source_identity;
         UPDATE source_identity SET mark =
             (SELECT mark FROM m WHERE m.source_id <> source_identity.source_id)
         WHERE source_id IN ('{}', '{}');",
        first[0].source_id, first[1].source_id
    ))
    .unwrap();
    let checked = read(&ToyChat, &chat_file(CHATS)).unwrap();
    let e = w.store_as(&w.scope, &w.request(), &checked).unwrap_err();
    assert!(matches!(e, SourceError::Corrupt(_)), "{e}");
}

#[test]
fn the_schema_keeps_the_identities_on_any_connection() {
    let w = world();
    let first = w.chats(CHATS);
    let [a, b] = [first[0].source_id, first[1].source_id];
    let db = w.raw();
    let refused = |sql: &str, message: &str| {
        let e = db.execute_batch(sql).expect_err(sql).to_string();
        assert!(e.contains(message), "{sql}: {e}");
    };
    refused("DELETE FROM source_identity", "never deleted");
    refused(
        "UPDATE source_identity SET mark = zeroblob(32)",
        "never changes",
    );
    for verb in ["INSERT", "INSERT OR REPLACE"] {
        // the same source again, with another mark
        refused(
            &format!(
                "{verb} INTO source_identity SELECT source_id, space_id, zeroblob(32),
                     (SELECT content_id FROM source_version WHERE source_id = '{a}')
                 FROM source_identity WHERE source_id = '{a}'"
            ),
            "already has its external ID",
        );
        // another source's external ID
        refused(
            &format!(
                "{verb} INTO source_identity SELECT '{b}', space_id, zeroblob(32),
                     external_content_id FROM source_identity WHERE source_id = '{a}'"
            ),
            "already has its external ID",
        );
    }
    // no hidden row number, through which REPLACE would miss the rules
    refused(
        "INSERT OR REPLACE INTO source_identity (rowid, source_id, space_id, mark,
             external_content_id)
         SELECT 1, source_id, space_id, zeroblob(32), external_content_id FROM source_identity",
        "no column named rowid",
    );
    // a source without one, to reach the other rules
    let source = w.typed();
    let with_content = |space: &str, mark: &str, content: &str| {
        format!(
            "INSERT INTO source_identity VALUES ('{}', {space}, {mark}, {content})",
            source.source.id
        )
    };
    let own = format!("'{}'", source.version.content_id);
    let insert = |space: &str, mark: &str| with_content(space, mark, &own);
    let mine = format!("'{}'", w.space);
    let taken = format!("(SELECT mark FROM source_identity WHERE source_id = '{a}')");
    refused(&insert(&mine, &taken), "already a source");
    let theirs = format!("(SELECT content_id FROM source_version WHERE source_id = '{a}')");
    refused(
        &with_content(&mine, "zeroblob(32)", &theirs),
        "content of its source",
    );
    refused(&insert(&mine, "zeroblob(31)"), "CHECK");
    db.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    refused(
        &insert(&format!("'{}'", w.other_space), "zeroblob(32)"),
        "FOREIGN KEY",
    );
    // once the other is forgotten, its mark may be used again
    w.forget(a);
    db.execute_batch(&insert(&mine, &taken)).unwrap();
}

#[test]
fn an_import_is_recognised_after_a_restart() {
    let mut w = world();
    let first = w.chats(CHATS);
    drop((w.store, w.content));
    (w.store, w.content) = open(&w.dir);
    let again = w.chats(CHATS);
    assert_eq!(again[0].source_id, first[0].source_id);
    assert!(again.iter().all(|i| i.outcome == ImportOutcome::Unchanged));
}

// ---------------------------------------------------------- properties

/// One export: up to three chats of a few short messages each, from few
/// words, so that exports repeat and contradict each other.
fn exports() -> impl Strategy<Value = String> {
    let message = (0usize..4, 0usize..2, 0i64..3, 0usize..3);
    let chat = prop::collection::vec(message, 0..5);
    prop::collection::btree_map(0..3, chat, 0..3).prop_map(|chats| {
        let mut out = "toychat 1\n".to_owned();
        for (id, messages) in chats {
            out.push_str(&format!("chat c{id}\t\n"));
            for (i, (parent, role, at, word)) in messages.into_iter().enumerate() {
                let parent = if parent < i {
                    parent.to_string()
                } else {
                    "-".into()
                };
                let role = ["user", "assistant"][role];
                let word = ["yes", "いいえ", ""][word];
                out.push_str(&format!("msg {parent} {role} {at}\t{word}\n"));
            }
        }
        out + "end\n"
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// T01.05: whatever came before, an export imported twice adds nothing
    /// the second time; and everything it holds is there.
    #[test]
    fn a_repeated_import_never_adds_anything(
        history in prop::collection::vec(exports(), 1..5)
    ) {
        let w = world();
        for export in &history {
            let items = w.chats(export);
            let files = chat_file(export);
            let checked = read(&ToyChat, &files).unwrap();
            for (item, candidate) in items.iter().zip(checked.candidates()) {
                let last = w.captured(item.source_id).pop().unwrap();
                prop_assert_eq!(last.1.as_bytes(), candidate.original.as_ref());
                let Body::Conversation(messages) = &candidate.body else {
                    panic!("a chat");
                };
                let mut stored = w.thread(item.source_id);
                for m in messages {
                    let parent = m.parent.map(|p| messages[p].text.to_string());
                    let at = stored
                        .iter()
                        .position(|s| *s == (m.text.to_string(), parent.clone()));
                    prop_assert!(at.is_some(), "{:?} is missing", m);
                    stored.remove(at.unwrap());
                }
            }
            let counts = w.counts();
            prop_assert!(
                w.chats(export).iter().all(|i| i.outcome == ImportOutcome::Unchanged)
            );
            prop_assert_eq!(w.counts(), counts);
        }
    }

    /// T01.05 for folders of notes: each note has its last text and one
    /// version for each change, and a folder imported twice adds nothing.
    #[test]
    fn a_folder_imported_twice_adds_nothing(
        history in prop::collection::vec(
            prop::collection::btree_map(0usize..4, "[a\r\n日\u{3099}]{0,3}", 1..4), 1..5)
    ) {
        let paths = ["A/a.md", "A/b/a.md", "B/a.md", "B/日 é.md"];
        let w = world();
        let mut changes: [Vec<String>; 4] = Default::default();
        for snapshot in &history {
            let notes: Vec<_> = snapshot.iter().map(|(n, t)| (paths[*n], t.as_str())).collect();
            let stored = w.import(&Markdown, &folder(&notes));
            for (item, (n, text)) in stored.iter().zip(snapshot) {
                if changes[*n].last() != Some(text) {
                    changes[*n].push(text.clone());
                }
                let texts: Vec<_> = w.captured(item.source_id).into_iter().map(|v| v.1).collect();
                prop_assert_eq!(&texts, &changes[*n]);
            }
            let counts = w.counts();
            let again = w.import(&Markdown, &folder(&notes));
            prop_assert!(again.iter().all(|i| i.outcome == ImportOutcome::Unchanged));
            prop_assert_eq!(w.counts(), counts);
        }
    }

    /// Each message is stored once, with its own time, when a chat grows and
    /// the export lists its messages in another order.
    #[test]
    fn the_order_of_an_export_does_not_matter(
        messages in prop::collection::vec((0usize..6, 0usize..2), 1..7),
        first in 0usize..7,
    ) {
        // message i follows an earlier one or none, and is sent at i
        let parents: Vec<Option<usize>> = messages
            .iter()
            .enumerate()
            .map(|(i, (p, _))| (*p < i).then_some(*p))
            .collect();
        let export = |order: &[usize]| {
            let mut out = "toychat 1\nchat c\t\n".to_owned();
            for &i in order {
                let parent = parents[i]
                    .and_then(|p| order.iter().position(|&o| o == p))
                    .map_or("-".to_owned(), |at| at.to_string());
                let word = ["yes", "no"][messages[i].1];
                out.push_str(&format!("msg {parent} user {i}\t{word}\n"));
            }
            out + "end\n"
        };
        // the newest first, but every parent before its children
        let mut backwards: Vec<usize> = Vec::new();
        while backwards.len() < messages.len() {
            let next = (0..messages.len()).rev().find(|i| {
                !backwards.contains(i) && parents[*i].is_none_or(|p| backwards.contains(&p))
            });
            backwards.extend(next);
        }
        let earlier: Vec<usize> = (0..first.min(messages.len())).collect();
        let w = world();
        let id = w.chats(&export(&earlier))[0].source_id;
        w.chats(&export(&backwards));
        let mut times = w.times(id);
        times.sort_unstable();
        let expected: Vec<_> = (0..messages.len() as i64).map(Some).collect();
        prop_assert_eq!(times, expected);
    }
}
