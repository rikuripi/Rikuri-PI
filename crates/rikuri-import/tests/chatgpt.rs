//! S01.04: what the ChatGPT importer reads, what it leaves out and says so,
//! and what it refuses.

use rikuri_domain::{MAX_TITLE_CHARS, MessageRole, Timestamp};
use rikuri_import::*;
use rikuri_testkit::chatgpt::{CHANGED_SCHEMA, LATER, MINIMUM, REPRESENTATIVE};
use serde_json::{Value, json};

#[cfg(test)]
mod support {
    use super::*;

    pub fn files(texts: &[&'static str]) -> Vec<SnapshotFile<'static>> {
        let file = |t: &&'static str| SnapshotFile {
            path: "any name",
            bytes: t.as_bytes(),
        };
        texts.iter().map(file).collect()
    }

    pub fn import(text: &str) -> Result<Vec<Candidate<'static>>, ImportError> {
        // a test's text may live as long as the test program
        let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
        read(&ChatGpt, &files(&[text])).map(|c| c.candidates().to_vec())
    }

    pub fn messages<'a, 'b>(c: &'b Candidate<'a>) -> &'b [CandidateMessage<'a>] {
        match &c.body {
            Body::Conversation(m) => m,
            Body::Note => panic!("a note"),
        }
    }

    pub fn words(c: &Candidate<'_>) -> Vec<String> {
        messages(c).iter().map(|m| m.text.to_string()).collect()
    }

    /// A chat with these places: ID, the one it follows, and its message.
    pub fn chat(nodes: &[(&str, Option<&str>, Value)]) -> Value {
        let mapping: serde_json::Map<String, Value> = nodes
            .iter()
            .map(|(id, parent, message)| {
                let node = json!({"id": id, "parent": parent, "message": message});
                ((*id).to_owned(), node)
            })
            .collect();
        json!({"conversation_id": "c", "id": "c", "title": "T", "update_time": 5.0,
               "mapping": mapping})
    }

    pub fn said(role: &str, content: Value) -> Value {
        json!({"author": {"role": role}, "create_time": 1.5, "content": content, "metadata": {}})
    }

    pub fn text(words: &str) -> Value {
        said("user", json!({"content_type": "text", "parts": [words]}))
    }

    pub fn one(chat: &Value) -> Candidate<'static> {
        import(&json!([chat]).to_string()).unwrap().remove(0)
    }

    /// The words and what is left out of a chat with one message, in an
    /// export with others.
    pub fn of(message: Value) -> (Vec<String>, [u64; 3]) {
        let mut fine = chat(&[("a", None, text("x")), ("b", Some("a"), text("y"))]);
        fine["conversation_id"] = json!("fine");
        let export = json!([fine, chat(&[("a", None, message)])]);
        let c = import(&export.to_string()).unwrap().remove(1);
        let l = c.left_out;
        (words(&c), [l.files, l.hidden, l.unknown])
    }

    pub fn refused(chat: &Value) -> ImportErrorCode {
        let mut fine = self::chat(&[]);
        fine["conversation_id"] = json!("fine");
        let e = import(&json!([fine, chat]).to_string()).unwrap_err();
        assert_eq!(e.item, Some(1));
        e.code
    }
}
use support::*;

const NONE: LeftOut = LeftOut {
    files: 0,
    hidden: 0,
    unknown: 0,
};

#[test]
fn a_small_export_is_read_exactly() {
    let c = import(MINIMUM).unwrap().remove(0);
    assert_eq!(c.external_id, "chat-min");
    assert_eq!(c.title.as_deref(), Some("Hello"));
    let original = MINIMUM.trim().trim_matches(['[', ']']).trim();
    assert_eq!(c.original, original.as_bytes(), "byte for byte");
    assert_eq!(c.left_out, NONE);
    let message = |parent, role, ms, text: &'static str| CandidateMessage {
        parent,
        role,
        sent_at: Some(Timestamp(ms)),
        text: text.into(),
    };
    assert_eq!(
        messages(&c),
        [
            message(None, MessageRole::User, 1_700_000_001_123, "Hi"),
            message(Some(0), MessageRole::Assistant, 1_700_000_002_000, "Hello!"),
        ]
    );
}

#[test]
fn every_branch_arrives_and_what_is_not_text_is_counted() {
    let all = files(&[REPRESENTATIVE, MINIMUM]);
    let checked = read(&ChatGpt, &all).unwrap();
    let [plans, files, small] = checked.candidates() else {
        panic!("three chats");
    };
    assert_eq!(small.external_id, "chat-min");
    assert_eq!(
        words(plans),
        [
            "Where is the blue suitcase?",
            "Behind the piano.",
            "Where is the red suitcase?",
            "In the attic."
        ]
    );
    // the model's working stood between the first two
    let parents: Vec<_> = messages(plans).iter().map(|m| m.parent).collect();
    assert_eq!(parents, [None, Some(0), None, Some(2)]);
    assert_eq!(plans.left_out, LeftOut { hidden: 3, ..NONE });

    assert_eq!(files.title, None);
    use MessageRole::{Assistant, Tool, User};
    let said: Vec<_> = messages(files)
        .iter()
        .map(|m| (m.role, m.text.as_ref()))
        .collect();
    assert_eq!(
        said,
        [
            (User, "What is this? 日本語のメモ 🧳"),
            (Assistant, "print(6 * 7)"),
            (Tool, "42"),
            (Tool, "L0: a page"),
            (Tool, ""),
            (User, "and by voice"),
            (Assistant, ""),
            (Assistant, "Done.\nReally."),
        ]
    );
    let left_out = LeftOut {
        files: 4,
        hidden: 0,
        unknown: 2,
    };
    assert_eq!(files.left_out, left_out);
    assert_eq!(
        checked.left_out(),
        LeftOut {
            hidden: 3,
            ..left_out
        }
    );
}

#[test]
fn the_order_does_not_depend_on_the_file() {
    let at = |time: Value| {
        let mut m = text("x");
        m["create_time"] = time;
        m
    };
    let mut second = at(json!(2.0));
    second["content"]["parts"] = json!(["second"]);
    let c = one(&chat(&[
        ("a", None, second),
        ("z", None, at(json!(1.0))),
        // the same time: by ID
        ("m", Some("a"), at(json!(9))),
        ("k", Some("a"), text("k")),
        ("b", Some("a"), at(Value::Null)),
    ]));
    let order: Vec<_> = messages(&c)
        .iter()
        .map(|m| (m.parent, m.sent_at.map(Timestamp::millis)))
        .collect();
    assert_eq!(
        order,
        [
            (None, Some(1000)),
            (None, Some(2000)),
            (Some(1), None),
            (Some(1), Some(1500)),
            (Some(1), Some(9000)),
        ]
    );
    let linked = chat(&[
        ("r", None, Value::Null),
        ("b", Some("r"), text("b")),
        ("a", Some("r"), text("a")),
    ]);
    assert_eq!(words(&one(&linked)), ["a", "b"]);
}

#[test]
fn one_that_follows_a_missing_message_is_a_first_one() {
    let c = one(&chat(&[("a", Some("gone"), text("still here"))]));
    assert_eq!(words(&c), ["still here"]);
    assert_eq!(messages(&c)[0].parent, None);
}

#[test]
fn a_message_that_cannot_be_read_is_counted_and_stops_nothing() {
    let none: Vec<String> = vec![];
    let content = |c: Value| of(said("assistant", c));
    // nothing there, nothing left out
    for empty in [
        json!({"content_type": "text", "parts": [""]}),
        json!({"content_type": "text", "parts": []}),
        json!({"content_type": "text", "parts": [null]}),
        json!({"content_type": "code", "text": ""}),
    ] {
        assert_eq!(content(empty.clone()), (none.clone(), [0, 0, 0]), "{empty}");
    }
    let kept = |words: &str, left_out| (vec![words.to_owned()], left_out);
    for (strange, expected) in [
        (json!({"content_type": "new"}), kept("", [0, 0, 1])),
        (
            json!({"content_type": "text", "parts": "p"}),
            kept("", [0, 0, 1]),
        ),
        (
            json!({"content_type": "text", "parts": ["a", 7, {"b": 1}, ["c"], "d"]}),
            kept("a\nd", [0, 0, 3]),
        ),
        (
            json!({"content_type": "text", "parts": ["a", {"content_type": "new"}]}),
            kept("a", [0, 0, 1]),
        ),
        (
            json!({"content_type": "code", "text": {"x": 1}}),
            kept("", [0, 0, 1]),
        ),
        (
            json!({"content_type": "new", "text": "words"}),
            kept("words", [0, 0, 0]),
        ),
        (
            json!({"content_type": "text", "parts": [{"content_type": "x_asset_pointer"}, "a"]}),
            kept("a", [1, 0, 0]),
        ),
        (
            json!({"content_type": "text",
                   "parts": [{"content_type": "x_asset_pointer", "text": "a"}]}),
            kept("a", [1, 0, 0]),
        ),
        (
            json!({"content_type": "text", "parts": [], "text": "words"}),
            kept("words", [0, 0, 0]),
        ),
    ] {
        assert_eq!(content(strange.clone()), expected, "{strange}");
    }
    for aside in [
        "thoughts",
        "reasoning_recap",
        "user_editable_context",
        "model_editable_context",
    ] {
        let c = json!({"content_type": aside, "text": "x"});
        assert_eq!(content(c), (none.clone(), [0, 1, 0]), "{aside}");
    }
    let mut hidden = text("x");
    hidden["metadata"]["is_visually_hidden_from_conversation"] = json!(true);
    assert_eq!(of(hidden.clone()), (none.clone(), [0, 1, 0]));
    hidden["metadata"]["is_visually_hidden_from_conversation"] = json!(false);
    assert_eq!(of(hidden), kept("x", [0, 0, 0]));
    let narrator = said("narrator", json!({"content_type": "text", "parts": ["x"]}));
    assert_eq!(of(narrator), (none, [0, 0, 1]));

    let mut attached = text("see this");
    attached["metadata"]["attachments"] = json!([{"id": 1}, {"id": 2}]);
    assert_eq!(of(attached.clone()), kept("see this", [2, 0, 0]));
    attached["metadata"]["attachments"] = json!("none");
    assert_eq!(of(attached.clone()), kept("see this", [0, 0, 0]));
    attached["metadata"] = Value::Null;
    assert_eq!(of(attached), kept("see this", [0, 0, 0]));
}

#[test]
fn half_a_character_does_not_stop_an_import() {
    let export = json!([chat(&[("a", None, text("cut HERE"))])])
        .to_string()
        .replace("HERE", "\\ud83d")
        .replace("\"T\"", "\"T \\ud83d\"");
    let c = import(&export).unwrap().remove(0);
    let title = c.title.clone().unwrap();
    assert!(title.starts_with("T \u{fffd}"), "{title}");
    assert!(words(&c)[0].starts_with("cut \u{fffd}"));
    // the original has it as it was
    assert!(String::from_utf8_lossy(&c.original).contains("\\ud83d"));
}

#[test]
fn a_title_fits_or_is_none() {
    let mut c = chat(&[]);
    for (title, expected) in [
        (Value::Null, None),
        (json!(""), None),
        (
            json!("é".repeat(MAX_TITLE_CHARS + 1)),
            Some("é".repeat(MAX_TITLE_CHARS)),
        ),
    ] {
        c["title"] = title;
        assert_eq!(one(&c).title.as_deref(), expected.as_deref());
    }
    c.as_object_mut().unwrap().remove("title");
    assert_eq!(one(&c).title, None);
}

#[test]
fn a_chat_is_known_by_its_conversation_id() {
    let mut c = chat(&[]);
    c["id"] = json!("other");
    assert_eq!(one(&c).external_id, "c");
    c.as_object_mut().unwrap().remove("conversation_id");
    assert_eq!(one(&c).external_id, "other");
    c.as_object_mut().unwrap().remove("id");
    assert_eq!(refused(&c), ImportErrorCode::UnsupportedFormat);
}

/// T01.03: a form this importer does not know is refused, not half read.
#[test]
fn a_changed_format_is_refused_with_its_place() {
    use ImportErrorCode::{Malformed, UnsupportedFormat};
    let e = import(CHANGED_SCHEMA).unwrap_err();
    assert_eq!((e.code, e.item), (UnsupportedFormat, Some(0)));

    let two = [("a", None, text("x")), ("b", Some("a"), text("y"))];
    let changed = |change: fn(&mut Value)| {
        let mut c = chat(&two);
        change(&mut c);
        refused(&c)
    };
    let cases: [fn(&mut Value); 7] = [
        |c| *c = json!("a chat"),
        |c| c["mapping"] = json!([]),
        |c| c["mapping"]["a"]["parent"] = json!(1),
        // the time that tells an older export: as text, in milliseconds
        |c| c["update_time"] = json!("2026-01-01T00:00:00Z"),
        |c| c["update_time"] = json!(1_700_000_000_000_i64),
        // the links, or the messages, under another name
        |c| {
            c["mapping"]["b"].as_object_mut().unwrap().remove("parent");
        },
        |c| {
            for n in ["a", "b"] {
                c["mapping"][n].as_object_mut().unwrap().remove("message");
            }
        },
    ];
    for (n, change) in cases.into_iter().enumerate() {
        assert_eq!(changed(change), UnsupportedFormat, "case {n}");
    }
    let circle = chat(&[
        ("r", None, text("x")),
        ("a", Some("b"), text("x")),
        ("b", Some("a"), text("y")),
    ]);
    assert_eq!(refused(&circle), Malformed);
    // an empty chat has one place and no message
    assert_eq!(words(&one(&chat(&[("r", None, Value::Null)]))).len(), 0);
}

/// One message of a shape nobody knows is counted. If most are, the format
/// has changed.
#[test]
fn a_strange_message_is_counted_and_a_strange_export_refused() {
    let strange: [fn(&mut Value); 14] = [
        |m| *m = json!("words"),
        |m| m["content"] = Value::Null,
        |m| m["content"] = json!("words"),
        |m| m["content"] = json!({"parts": ["words"]}),
        |m| m["content"]["content_type"] = Value::Null,
        |m| m["content"]["words"] = m["content"]["parts"].take(),
        |m| m["author"] = Value::Null,
        |m| m["author"]["role"] = Value::Null,
        |m| m["author"]["role"] = json!("narrator"),
        |m| m["metadata"] = json!([1, 2, 3]),
        |m| m["metadata"]["is_visually_hidden_from_conversation"] = json!("yes"),
        |m| m["create_time"] = json!("2026-01-01T00:00:00Z"),
        // milliseconds, and the first time that is too late
        |m| m["create_time"] = json!(1_700_000_000_000_i64),
        |m| m["create_time"] = json!(253_402_300_800_i64),
    ];
    for (n, change) in strange.into_iter().enumerate() {
        let mut m = text("odd");
        change(&mut m);
        let thread = |second: &Value, third: &Value| {
            chat(&[
                ("a", None, text("first")),
                ("b", Some("a"), second.clone()),
                ("c", Some("b"), third.clone()),
                ("d", Some("c"), text("last")),
            ])
        };
        // half of them is not most
        let c = one(&thread(&m, &m));
        assert_eq!(c.left_out, LeftOut { unknown: 2, ..NONE }, "case {n}");
        let read: Vec<_> = words(&c).into_iter().filter(|w| !w.is_empty()).collect();
        assert_eq!(read, ["first", "last"], "case {n}");
        let last = messages(&c).len() - 1;
        assert_eq!(messages(&c)[last].parent, Some(last - 1), "case {n}");

        let mut most = thread(&m, &m);
        most["mapping"]["d"]["message"] = m;
        let e = import(&json!([most]).to_string()).unwrap_err();
        assert_eq!((e.code, e.item), (ImportErrorCode::UnsupportedFormat, None));
    }
}

/// T01.04.
#[test]
fn a_damaged_or_other_file_is_refused() {
    use ImportErrorCode::{InvalidCandidate, Malformed, NotRecognized, UnsupportedFormat};
    let cut = &REPRESENTATIVE[..REPRESENTATIVE.len() - 3];
    let more = format!("{MINIMUM}]");
    for (text, code) in [
        ("", NotRecognized),
        ("{\"user\": 1}", NotRecognized),
        ("<!DOCTYPE html>", NotRecognized),
        ("PK\u{3}\u{4}...", UnsupportedFormat),
        ("[", Malformed),
        (cut, Malformed),
        (&more, Malformed),
        ("[{}]", UnsupportedFormat),
    ] {
        assert_eq!(import(text).unwrap_err().code, code, "{text:.20}");
    }
    assert_eq!(import(" \n[]").unwrap(), []);
    let code = |texts: &[&'static str]| read(&ChatGpt, &files(texts)).unwrap_err().code;
    assert_eq!(code(&[]), NotRecognized);
    assert_eq!(code(&[MINIMUM, "<html>"]), NotRecognized);
    assert_eq!(code(&[MINIMUM, REPRESENTATIVE, "[{}]"]), UnsupportedFormat);
    assert_eq!(code(&[MINIMUM, MINIMUM]), InvalidCandidate);
    let place = read(&ChatGpt, &files(&[REPRESENTATIVE, "[{}]"])).unwrap_err();
    assert_eq!(place.item, Some(2), "counted over all files");
}

#[test]
fn an_older_chat_is_told_by_its_own_time() {
    let old_files = files(&[REPRESENTATIVE]);
    let new_files = files(&[LATER]);
    let old = read(&ChatGpt, &old_files).unwrap();
    let new = read(&ChatGpt, &new_files).unwrap();
    let (a, b) = (&old.candidates()[0], &new.candidates()[0]);
    assert_eq!(a.external_id, b.external_id);
    assert!(old.is_older(a, &b.original));
    assert!(!old.is_older(b, &a.original));
    assert!(!old.is_older(a, &a.original), "the same time");
    for no_time in ["typed by hand", "{}", "{\"update_time\": 1e99}"] {
        assert!(!old.is_older(a, no_time.as_bytes()), "{no_time}");
    }
    assert_eq!(
        ChatGpt.updated_at(b"{\"update_time\": 1.5}"),
        Some(Timestamp(1500))
    );
}
