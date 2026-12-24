//! ChatGPT's own export (Stage Plan S01.04, ADR 0021 §6): one or more JSON
//! files, each a list of chats. OpenAI does not document the format and
//! changes it, so what is not needed is not read, and a chat of another
//! shape is refused. A message this importer cannot read is counted instead,
//! and the chat's original still has it; if most of them are such, the format
//! has changed, and the export is refused.

use std::collections::BTreeMap;
use std::fmt;

use rikuri_domain::{MAX_TITLE_CHARS, MessageRole, SourceKind, Timestamp};
use serde::de::{self, Deserialize, Deserializer, IgnoredAny, Visitor};
use serde_json::value::RawValue;

use crate::ImportErrorCode::{Malformed, NotRecognized, UnsupportedFormat};
use crate::{Body, Candidate, CandidateMessage, ImportError, Importer, LeftOut, SnapshotFile};

/// Reads the `conversations.json` of an export, or its
/// `conversations-000.json`, `conversations-001.json` and so on. Their names
/// do not matter.
pub struct ChatGpt;

impl Importer for ChatGpt {
    fn tag(&self) -> &'static str {
        "chatgpt/1"
    }

    fn kind(&self) -> SourceKind {
        SourceKind::ChatgptConversation
    }

    fn inspect(&self, files: &[SnapshotFile<'_>]) -> Result<(), ImportError> {
        if files.is_empty() {
            return Err(ImportError::new(NotRecognized, "no file"));
        }
        for file in files {
            if file.bytes.starts_with(b"PK\x03\x04") {
                return Err(ImportError::new(
                    UnsupportedFormat,
                    "a zip file: unpack it, and import the conversations files in it",
                ));
            }
            if !file.bytes.trim_ascii_start().starts_with(b"[") {
                return Err(ImportError::new(
                    NotRecognized,
                    "not a conversations file of a ChatGPT export",
                ));
            }
        }
        Ok(())
    }

    fn parse<'a>(&self, files: &[SnapshotFile<'a>]) -> Result<Vec<Candidate<'a>>, ImportError> {
        let mut out = vec![];
        let mut tally = Tally::default();
        for file in files {
            let chats: Vec<&'a RawValue> = serde_json::from_slice(file.bytes)
                .map_err(|_| ImportError::new(Malformed, "damaged or cut short"))?;
            for raw in chats {
                out.push(chat(raw, &mut tally).map_err(|e| e.at(out.len()))?);
            }
        }
        if tally.unreadable > tally.messages / 2 {
            return Err(unsupported(
                "most messages are not in a form this importer knows",
            ));
        }
        Ok(out)
    }

    fn updated_at(&self, original: &[u8]) -> Option<Timestamp> {
        let chat: Updated = serde_json::from_slice(original).ok()?;
        time(chat.update_time).ok()?
    }
}

/// The messages of a whole export.
#[derive(Default)]
struct Tally {
    messages: usize,
    /// Those with something in them, of which no word could be read.
    unreadable: usize,
}

/// Text as the export has it. A half of a surrogate pair, which JSON can
/// hold and text cannot, becomes U+FFFD.
struct Text(String);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Text, D::Error> {
        struct Lossy;
        impl Visitor<'_> for Lossy {
            type Value = Text;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("text")
            }
            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Text, E> {
                Ok(Text(String::from_utf8_lossy(bytes).into_owned()))
            }
        }
        d.deserialize_bytes(Lossy)
    }
}

#[derive(serde::Deserialize)]
struct Updated {
    update_time: Option<f64>,
}

#[derive(serde::Deserialize)]
struct Chat<'a> {
    conversation_id: Option<String>,
    id: Option<String>,
    title: Option<Text>,
    update_time: Option<f64>,
    #[serde(borrow)]
    mapping: BTreeMap<String, Node<'a>>,
}

#[derive(serde::Deserialize)]
struct Node<'a> {
    parent: Option<String>,
    #[serde(borrow)]
    message: Option<&'a RawValue>,
}

#[derive(serde::Deserialize)]
struct Message<'a> {
    author: Author,
    create_time: Option<f64>,
    #[serde(borrow)]
    content: Content<'a>,
    #[serde(borrow)]
    metadata: Option<Metadata<'a>>,
}

#[derive(serde::Deserialize)]
struct Author {
    role: String,
}

/// Which field has the words depends on the type of the content.
#[derive(serde::Deserialize)]
struct Content<'a> {
    content_type: String,
    #[serde(borrow)]
    parts: Option<&'a RawValue>,
    #[serde(borrow)]
    text: Option<&'a RawValue>,
    #[serde(borrow)]
    result: Option<&'a RawValue>,
}

#[derive(serde::Deserialize)]
struct Metadata<'a> {
    is_visually_hidden_from_conversation: Option<bool>,
    #[serde(borrow)]
    attachments: Option<&'a RawValue>,
}

/// A part of a message that is more than text.
#[derive(serde::Deserialize)]
struct Part {
    content_type: Option<String>,
    text: Option<Text>,
}

fn unsupported(reason: &'static str) -> ImportError {
    ImportError::new(UnsupportedFormat, reason)
}

/// Seconds since 1970 to milliseconds. The export writes the same time with
/// the same digits every time, so it is always read the same way.
fn time(seconds: Option<f64>) -> Result<Option<Timestamp>, ImportError> {
    const YEAR_10000: f64 = 253_402_300_800.0;
    match seconds {
        None => Ok(None),
        // in range, so nothing is cut off
        Some(s) if s.abs() < YEAR_10000 => Ok(Some(Timestamp((s * 1000.0).round() as i64))),
        // such as milliseconds
        Some(_) => Err(unsupported("a time is not in seconds since 1970")),
    }
}

fn chat<'a>(raw: &'a RawValue, tally: &mut Tally) -> Result<Candidate<'a>, ImportError> {
    // the JSON itself was read once already, so this is about its shape
    let chat: Chat<'_> = serde_json::from_str(raw.get())
        .map_err(|_| unsupported("a chat is not in the form this importer knows"))?;
    let id = chat.conversation_id.or(chat.id);
    let external_id = id.ok_or_else(|| unsupported("a chat has no ID"))?;
    // or an older export could not be told from a newer one
    time(chat.update_time)?;
    let nodes = &chat.mapping;
    // one place alone is an empty chat; more of them without a link or a
    // message mean that the fields have other names now
    if nodes.len() > 1
        && (nodes.values().all(|n| n.parent.is_none())
            || nodes.values().all(|n| n.message.is_none()))
    {
        return Err(unsupported("a chat's messages are not where they were"));
    }
    let mut left_out = LeftOut::default();
    let messages = messages(nodes, &mut left_out, tally)?;
    let title = chat.title.map(|t| t.0).filter(|t| !t.is_empty());
    Ok(Candidate {
        external_id: external_id.into(),
        // the original has all of a longer one
        title: title.map(|t| t.chars().take(MAX_TITLE_CHARS).collect::<String>().into()),
        original: raw.get().as_bytes().into(),
        body: Body::Conversation(messages),
        left_out,
    })
}

/// Every message of every branch, each after the one it follows. Branches
/// come in the order of their time and ID, not of the file, so that the
/// next export gives the same order.
fn messages<'a>(
    nodes: &BTreeMap<String, Node<'_>>,
    left_out: &mut LeftOut,
    tally: &mut Tally,
) -> Result<Vec<CandidateMessage<'a>>, ImportError> {
    type Sent<'n> = (Option<Timestamp>, &'n str, Option<(MessageRole, String)>);
    let mut after: BTreeMap<Option<&str>, Vec<Sent<'_>>> = BTreeMap::new();
    for (id, node) in nodes {
        let mut here = LeftOut::default();
        let (sent, said) = match node.message {
            Some(raw) => {
                tally.messages += 1;
                read(raw, &mut here)
            }
            None => (None, None),
        };
        if here.unknown > 0 && said.as_ref().is_none_or(|(_, text)| text.is_empty()) {
            tally.unreadable += 1;
        }
        left_out.add(here);
        // one that follows a message the export does not have is a first one
        let parent = node.parent.as_deref().filter(|p| nodes.contains_key(*p));
        after.entry(parent).or_default().push((sent, id, said));
    }
    for siblings in after.values_mut() {
        // the last is taken first
        siblings.sort_by_key(|(sent, id, _)| std::cmp::Reverse((*sent, *id)));
    }
    let first = after.remove(&None).unwrap_or_default();
    let mut waiting: Vec<_> = first.into_iter().map(|n| (None, n)).collect();
    let mut out = vec![];
    while let Some((parent, (sent_at, id, said))) = waiting.pop() {
        let mut last = parent;
        if let Some((role, text)) = said {
            last = Some(out.len());
            out.push(CandidateMessage {
                parent,
                role,
                sent_at,
                text: text.into(),
            });
        }
        // what follows one that is left out follows the one before it
        let next = after.remove(&Some(id)).unwrap_or_default();
        waiting.extend(next.into_iter().map(|n| (last, n)));
    }
    if !after.is_empty() {
        let circle = "messages follow each other in a circle";
        return Err(ImportError::new(Malformed, circle));
    }
    Ok(out)
}

/// When a message was sent, who wrote it and its words, if it can be read.
fn read(
    raw: &RawValue,
    left_out: &mut LeftOut,
) -> (Option<Timestamp>, Option<(MessageRole, String)>) {
    let message = serde_json::from_str::<Message<'_>>(raw.get()).ok();
    let sent = message.map(|m| time(m.create_time).map(|sent| (sent, m)));
    let Some(Ok((sent, message))) = sent else {
        left_out.unknown += 1;
        return (None, None);
    };
    (sent, words(&message, left_out))
}

/// Who wrote a message and its words; `None` for one that is not kept as a
/// message.
fn words(message: &Message<'_>, left_out: &mut LeftOut) -> Option<(MessageRole, String)> {
    let content = &message.content;
    let metadata = message.metadata.as_ref();
    let hidden = metadata.and_then(|m| m.is_visually_hidden_from_conversation) == Some(true);
    // a model's working, and the settings ChatGPT repeats in every chat
    let aside = [
        "thoughts",
        "reasoning_recap",
        "user_editable_context",
        "model_editable_context",
    ];
    if aside.contains(&content.content_type.as_str()) {
        left_out.hidden += 1;
        return None;
    }
    let mut here = LeftOut::default();
    let text = text_of(content, &mut here);
    // an uploaded picture is both a part and an attachment
    let attached = metadata.and_then(|m| list(m.attachments?));
    here.files = here
        .files
        .max(attached.map_or(0, |a: Vec<IgnoredAny>| count(a.len())));
    if text.is_empty() && here == LeftOut::default() {
        return None;
    }
    if hidden {
        left_out.hidden += 1;
        return None;
    }
    let Ok(role) = message.author.role.parse() else {
        left_out.unknown += 1;
        return None;
    };
    left_out.add(here);
    Some((role, text))
}

fn text_of(content: &Content<'_>, left_out: &mut LeftOut) -> String {
    let parts = content.parts.map(list::<Option<&RawValue>>);
    let parts = match parts {
        Some(Some(parts)) if !parts.is_empty() => parts,
        // no parts, or not a list of them
        other => {
            let text = [content.text, content.result].into_iter().flatten().next();
            return text.and_then(string).unwrap_or_else(|| {
                // an empty list has nothing to leave out
                left_out.unknown += u64::from(!matches!(other, Some(Some(_))));
                String::new()
            });
        }
    };
    let mut texts = vec![];
    for part in parts.into_iter().flatten() {
        if let Some(text) = string(part) {
            texts.push(text);
            continue;
        }
        let Ok(part) = serde_json::from_str::<Part>(part.get()) else {
            left_out.unknown += 1;
            continue;
        };
        // such as image_asset_pointer
        let is_file = part
            .content_type
            .is_some_and(|t| t.ends_with("asset_pointer"));
        left_out.files += u64::from(is_file);
        match part.text {
            // speech, as text
            Some(text) => texts.push(text.0),
            None if is_file => {}
            None => left_out.unknown += 1,
        }
    }
    texts.retain(|t| !t.is_empty());
    texts.join("\n")
}

fn string(raw: &RawValue) -> Option<String> {
    serde_json::from_str(raw.get()).ok().map(|t: Text| t.0)
}

fn list<'a, T: Deserialize<'a>>(raw: &'a RawValue) -> Option<Vec<T>> {
    serde_json::from_str(raw.get()).ok()
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}
