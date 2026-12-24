//! S01.03: only candidates that keep every rule of the contract come out,
//! nothing imported shows in errors or debug output, and an importer has
//! nothing to write with.

use std::borrow::Cow;

use rikuri_domain::{MAX_TITLE_CHARS, MessageRole, SourceKind};
use rikuri_import::*;

/// Returns what it is told to.
struct Fixed {
    tag: &'static str,
    kind: SourceKind,
    inspect: Result<(), ImportError>,
    parse: Result<Vec<Candidate<'static>>, ImportError>,
}

impl Importer for Fixed {
    fn tag(&self) -> &'static str {
        self.tag
    }
    fn kind(&self) -> SourceKind {
        self.kind
    }
    fn inspect(&self, _: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        self.inspect
    }
    fn parse<'a>(&self, _: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        self.parse.clone()
    }
}

fn returning(kind: SourceKind, candidates: Vec<Candidate<'static>>) -> Fixed {
    Fixed {
        tag: "fixed/1",
        kind,
        inspect: Ok(()),
        parse: Ok(candidates),
    }
}

fn note(id: &str) -> Candidate<'static> {
    Candidate {
        external_id: Cow::Owned(id.to_owned()),
        title: None,
        original: Cow::Borrowed(b"SECRET-WORDS"),
        body: Body::Note,
        left_out: LeftOut::default(),
    }
}

fn message(parent: Option<usize>) -> CandidateMessage<'static> {
    CandidateMessage {
        parent,
        role: MessageRole::User,
        sent_at: None,
        text: Cow::Borrowed("SECRET-WORDS"),
    }
}

fn chat(messages: Vec<CandidateMessage<'static>>) -> Candidate<'static> {
    Candidate {
        body: Body::Conversation(messages),
        ..note("chat")
    }
}

/// `MAX_TEXT_BYTES` and one more, as text.
fn oversized() -> String {
    "x".repeat(MAX_TEXT_BYTES + 1)
}

#[test]
fn what_keeps_the_rules_comes_out_unchanged() {
    let notes = vec![
        Candidate {
            title: Some("é".repeat(MAX_TITLE_CHARS).into()),
            original: Cow::Borrowed(b""),
            ..note("a")
        },
        note(&"i".repeat(MAX_EXTERNAL_ID_BYTES)),
    ];
    let importer = returning(SourceKind::MarkdownNote, notes.clone());
    let checked = read(&importer, &[]).unwrap();
    assert_eq!(checked.candidates(), notes);
    assert_eq!(checked.tag(), "fixed/1");
    assert_eq!(checked.kind(), SourceKind::MarkdownNote);

    let chats = vec![chat(vec![
        message(None),
        message(Some(0)),
        message(Some(0)),
    ])];
    let importer = returning(SourceKind::ChatgptConversation, chats.clone());
    assert_eq!(read(&importer, &[]).unwrap().candidates(), chats);
}

#[test]
fn every_broken_rule_is_refused_with_its_code_and_place() {
    use ImportErrorCode::{InvalidCandidate, TooLarge};
    let ok = note("ok");
    let cases = [
        ("no ID", note(""), InvalidCandidate),
        (
            "long ID",
            note(&"i".repeat(MAX_EXTERNAL_ID_BYTES + 1)),
            TooLarge,
        ),
        ("same ID", note("ok"), InvalidCandidate),
        (
            "empty title",
            Candidate {
                title: Some("".into()),
                ..note("b")
            },
            InvalidCandidate,
        ),
        (
            "large original",
            Candidate {
                original: Cow::Owned(oversized().into_bytes()),
                ..note("b")
            },
            TooLarge,
        ),
        ("a chat among notes", chat(vec![]), InvalidCandidate),
    ];
    for (what, bad, code) in cases {
        let importer = returning(SourceKind::MarkdownNote, vec![ok.clone(), bad]);
        let e = read(&importer, &[]).expect_err(what);
        assert_eq!((e.code, e.item), (code, Some(1)), "{what}");
    }

    let large = CandidateMessage {
        text: oversized().into(),
        ..message(None)
    };
    let cases = [
        ("itself", chat(vec![message(Some(0))]), InvalidCandidate),
        (
            "a later one",
            chat(vec![message(None), message(Some(2)), message(None)]),
            InvalidCandidate,
        ),
        ("large message", chat(vec![large]), TooLarge),
        (
            "many messages",
            chat(vec![message(None); MAX_MESSAGES + 1]),
            TooLarge,
        ),
        ("a note among chats", note("n"), InvalidCandidate),
    ];
    for (what, bad, code) in cases {
        let importer = returning(SourceKind::ChatgptConversation, vec![bad]);
        let e = read(&importer, &[]).expect_err(what);
        assert_eq!((e.code, e.item), (code, Some(0)), "{what}");
    }
}

#[test]
fn the_limits_themselves_are_allowed() {
    assert_eq!(MAX_TEXT_BYTES, 67_108_864);
    let at_limit = Candidate {
        original: Cow::Owned(vec![b'x'; MAX_TEXT_BYTES]),
        ..note("n")
    };
    assert!(read(&returning(SourceKind::MarkdownNote, vec![at_limit]), &[]).is_ok());
    let mut messages = vec![message(None); MAX_MESSAGES];
    messages[0].text = "x".repeat(MAX_TEXT_BYTES).into();
    let kind = SourceKind::ChatgptConversation;
    assert!(read(&returning(kind, vec![chat(messages)]), &[]).is_ok());

    let many = |n: usize| (0..n).map(|i| note(&i.to_string())).collect::<Vec<_>>();
    let notes = |n| returning(SourceKind::MarkdownNote, many(n));
    assert!(read(&notes(MAX_CANDIDATES), &[]).is_ok());
    let e = read(&notes(MAX_CANDIDATES + 1), &[]).unwrap_err();
    assert_eq!(e.code, ImportErrorCode::TooLarge);
}

#[test]
fn an_importers_own_refusal_is_passed_on() {
    let no = ImportError::new(ImportErrorCode::NotRecognized, "not this format");
    let cut = ImportError::new(ImportErrorCode::Malformed, "cut short").at(3);
    let mut importer = returning(SourceKind::MarkdownNote, vec![note("a")]);
    importer.parse = Err(cut);
    assert_eq!(read(&importer, &[]).unwrap_err(), cut);
    // inspected first
    importer.inspect = Err(no);
    assert_eq!(read(&importer, &[]).unwrap_err(), no);
    assert_eq!(no.to_string(), "not_recognized: not this format");
    assert_eq!(cut.to_string(), "malformed: cut short (item 3)");

    let mut importer = returning(SourceKind::MarkdownNote, vec![]);
    importer.tag = "two words";
    let e = read(&importer, &[]).unwrap_err();
    assert_eq!(e.code, ImportErrorCode::InvalidCandidate);
}

#[test]
fn debug_output_never_shows_what_was_imported() {
    let file = SnapshotFile {
        path: "SECRET-PATH",
        bytes: b"SECRET-WORDS",
    };
    let mut secret = chat(vec![message(None)]);
    secret.external_id = "SECRET-ID".into();
    secret.title = Some("SECRET-TITLE".into());
    let importer = returning(SourceKind::ChatgptConversation, vec![secret]);
    let checked = read(&importer, &[file]).unwrap();
    let shown = format!("{file:?} {checked:?}");
    for part in ["SnapshotFile { len: 12", "Candidate { len: 12", "len: 12"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(shown.contains("CandidateMessage { parent: None"), "{shown}");
    assert!(!shown.contains("SECRET"), "{shown}");
}

/// "A parser cannot write the canonical database": this crate is where
/// importers live, and it can reach no crate that could.
#[test]
fn an_importer_has_nothing_to_write_with() {
    let manifest = include_str!("../Cargo.toml");
    let (_, dependencies) = manifest.split_once("[dependencies]\n").unwrap();
    let ours: Vec<&str> = dependencies
        .lines()
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split(['.', ' ', '=']).next())
        .filter(|name| !name.is_empty())
        .collect();
    assert_eq!(ours, ["rikuri-domain", "serde", "serde_json", "thiserror"]);
    assert!(!manifest.contains("dependencies.") && !manifest.contains("build-dependencies"));
}
