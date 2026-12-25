//! The pages of what Rikuri was given: one for each chat and each note that
//! was not forgotten, with its words as they were captured.
//!
//! Each page is about one source only, and no other page names it: when it is
//! forgotten, its page is all there is to remove.

use std::collections::BTreeMap;

use rikuri_domain::{MessageId, MessageRole, PrivacyClass, SpaceId};
use rikuri_sources::{self as sources, Message, Reader, Source, SourceError, SourceVersion};

use crate::error::ProjectionError;
use crate::folder::MAX_PAGE_BYTES;
use crate::markdown::{excerpt, file_name, inline, original, property, time};
use crate::pages::{CHATS, MadeFrom, NOTES, Page, Tags, page};

/// The pages of chats and notes, and what has none.
pub(crate) struct Given {
    pub(crate) pages: Vec<Page>,
    /// Those that are secret.
    pub(crate) withheld: usize,
}

pub(crate) fn render(reader: &Reader<'_, '_>, space: SpaceId) -> Result<Given, ProjectionError> {
    let mut all = sources::list_sources(reader.tx, reader.scope, None, u32::MAX)?;
    all.retain(|s| s.space_id == space && s.forgotten_at.is_none());
    let tags = Tags::of(all.iter().map(|s| s.id.ulid().to_string()));
    let mut given = Given {
        pages: vec![],
        withheld: 0,
    };
    for source in &all {
        match source.privacy_class {
            PrivacyClass::Secret => given.withheld += 1,
            _ => given.pages.push(source_page(reader, source, &tags)?),
        }
    }
    Ok(given)
}

/// The title and the words of a page, still as they were stored.
struct Words {
    title: String,
    body: String,
    /// The day in its file's name, if it has one.
    day: Option<String>,
    messages: Option<usize>,
}

fn source_page(
    reader: &Reader<'_, '_>,
    source: &Source,
    tags: &Tags,
) -> Result<Page, ProjectionError> {
    let versions = sources::versions(reader.tx, reader.scope, source.id)?;
    let latest = versions
        .last()
        .ok_or_else(|| SourceError::Corrupt(format!("{} has no version", source.id)))?;
    let title = reader.read_title(latest.id)?;
    let title = title.map(|t| text(t.bytes()));
    let is_chat = source.kind.is_conversation();
    let words = match is_chat {
        true => chat(reader, source, latest, title)?,
        false => note(reader, latest, title)?,
    };
    let folder = if is_chat { CHATS } else { NOTES };
    let day = words.day.map(|d| format!("{d} ")).unwrap_or_default();
    let tag = tags.tag(source.id.ulid().to_string());
    let path = format!("{folder}/{day}{} {tag}.md", file_name(&words.title));

    let mut properties = vec![
        ("kind", if is_chat { "chat" } else { "note" }.to_owned()),
        ("id", source.id.to_string()),
        ("title", property(&words.title)),
        ("source", source.kind.to_string()),
        ("version", latest.ordinal.to_string()),
        ("captured_at", time(latest.captured_at)),
    ];
    properties.extend(latest.importer.as_ref().map(|i| ("importer", property(i))));
    properties.extend(words.messages.map(|n| ("messages", n.to_string())));
    let made_from = MadeFrom::of(
        source.id.into(),
        Some(source.deletion_unit_id),
        source.privacy_class,
    );
    let heading = format!("# {}\n\n", inline(&words.title));
    let written = |body: &str| {
        page(
            path.clone(),
            Some(source.id.into()),
            &properties,
            format!("{heading}{body}"),
            false,
            made_from.clone(),
        )
    };
    let whole = written(&words.body);
    // one that could not be read again could not be replaced or removed
    Ok(match whole.text.len() > MAX_PAGE_BYTES {
        true => written(TOO_LONG),
        false => whole,
    })
}

const TOO_LONG: &str = "*This is too long for a page and is not written out. Rikuri has all of \
                        it.*\n";

fn note(
    reader: &Reader<'_, '_>,
    latest: &SourceVersion,
    title: Option<String>,
) -> Result<Words, ProjectionError> {
    let whole = text(reader.read_original(latest.id)?.bytes());
    Ok(Words {
        title: named(title, &whole),
        body: words_or_none(&whole),
        day: None,
        messages: None,
    })
}

fn chat(
    reader: &Reader<'_, '_>,
    source: &Source,
    latest: &SourceVersion,
    title: Option<String>,
) -> Result<Words, ProjectionError> {
    let chat = sources::conversation_of(reader.tx, reader.scope, source.id)?;
    let messages = sources::list_messages(reader.tx, reader.scope, chat.id, 0, u32::MAX)?;
    let places: BTreeMap<MessageId, u32> = messages.iter().map(|m| (m.id, m.ordinal)).collect();
    let mut body = String::new();
    let mut first = String::new();
    for m in &messages {
        let whole = text(reader.read_message(m.id)?.bytes());
        if first.is_empty() && m.role == MessageRole::User {
            first = excerpt(&whole);
        }
        let when = m.sent_at.map(|t| format!(", {}", time(t)));
        body.push_str(&format!(
            "## {}. {}{}\n\n",
            m.ordinal,
            speaker(m.role),
            when.unwrap_or_default()
        ));
        body.push_str(&follows(m, &places));
        body.push_str(&words_or_none(&whole));
        body.push('\n');
    }
    if messages.is_empty() {
        body.push_str("*No messages.*\n");
    }
    let began = messages.iter().find_map(|m| m.sent_at);
    let day = time(began.unwrap_or(latest.captured_at));
    Ok(Words {
        title: named(title, &first),
        body,
        day: day.split('T').next().map(str::to_owned),
        messages: Some(messages.len()),
    })
}

/// Where a message belongs, if not after the one above it.
fn follows(m: &Message, places: &BTreeMap<MessageId, u32>) -> String {
    let after = m.parent.and_then(|p| places.get(&p)).copied();
    match after {
        Some(n) if n + 1 != m.ordinal => format!("*Follows message {n}.*\n\n"),
        None if m.ordinal != 1 => "*Follows no other message.*\n\n".into(),
        _ => String::new(),
    }
}

fn speaker(role: MessageRole) -> &'static str {
    match role {
        MessageRole::User => "You",
        MessageRole::Assistant => "Assistant",
        MessageRole::System => "System",
        MessageRole::Tool => "Tool",
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn named(title: Option<String>, words: &str) -> String {
    let title = title.filter(|t| !t.trim().is_empty());
    match title.unwrap_or_else(|| excerpt(words)) {
        t if t.is_empty() => "Untitled".into(),
        t => t,
    }
}

fn words_or_none(words: &str) -> String {
    match words.trim().is_empty() {
        true => "*Empty.*\n".into(),
        false => original(words),
    }
}
