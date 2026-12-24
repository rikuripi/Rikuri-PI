//! What a source is and who wrote its messages: the words an importer
//! (`rikuri-import`) and the store of sources (`rikuri-sources`) share.

use crate::{Origin, wire_enum};

/// Longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 1000;
/// Longest importer tag, in characters.
pub const MAX_IMPORTER_CHARS: usize = 100;

wire_enum! {
    /// What a source is, and where it came from.
    pub enum SourceKind {
        /// One conversation of a ChatGPT export.
        ChatgptConversation => "chatgpt_conversation",
        /// One note of a Markdown or Obsidian vault.
        MarkdownNote => "markdown_note",
    }
}

impl SourceKind {
    /// Whether a source of this kind holds a conversation.
    pub fn is_conversation(self) -> bool {
        matches!(self, SourceKind::ChatgptConversation)
    }
}

wire_enum! {
    /// Who wrote a message, as the source says.
    pub enum MessageRole {
        User => "user",
        Assistant => "assistant",
        System => "system",
        Tool => "tool",
    }
}

impl MessageRole {
    /// Where the message's text came from. Never the live user: a stored
    /// message has no instruction authority, whoever wrote it and whatever it
    /// says (Architecture §19.1).
    pub fn origin(self) -> Origin {
        match self {
            MessageRole::User => Origin::UserAuthored,
            MessageRole::Assistant => Origin::ModelOutput,
            MessageRole::System => Origin::Imported,
            MessageRole::Tool => Origin::ToolOutput,
        }
    }
}

/// Whether `tag` can name an importer and its version, such as `chatgpt/1`:
/// 1 to [`MAX_IMPORTER_CHARS`] letters, digits and `. _ : @ / -`.
pub fn is_importer_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= MAX_IMPORTER_CHARS
        && tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:_@/-".contains(&b))
}

/// Whether `title` has 1 to [`MAX_TITLE_CHARS`] characters.
pub fn is_title(title: &str) -> bool {
    (1..=MAX_TITLE_CHARS).contains(&title.chars().count())
}

/// The path of a Markdown note without its ending, or `None` if `path` does
/// not name one: `.md` or `.markdown`, in capitals or not, after a name.
pub fn note_path(path: &str) -> Option<&str> {
    let (stem, ending) = path.rsplit_once('.')?;
    let is_note = ["md", "markdown"]
        .iter()
        .any(|e| ending.eq_ignore_ascii_case(e));
    (is_note && !stem.is_empty() && !stem.ends_with('/')).then_some(stem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::tests::assert_wire_roundtrip;

    #[test]
    fn wire_names_are_stable() {
        assert_wire_roundtrip(SourceKind::ALL, SourceKind::as_str);
        assert_wire_roundtrip(MessageRole::ALL, MessageRole::as_str);
    }

    #[test]
    fn tags_and_titles_have_limits() {
        for (tag, ok) in [
            ("chatgpt/1", true),
            ("a.b_c:d@e/f-9", true),
            ("", false),
            ("two words", false),
            ("é", false),
        ] {
            assert_eq!(is_importer_tag(tag), ok, "{tag}");
        }
        assert!(is_importer_tag(&"a".repeat(MAX_IMPORTER_CHARS)));
        assert!(!is_importer_tag(&"a".repeat(MAX_IMPORTER_CHARS + 1)));
        assert!(!is_title(""));
        assert!(is_title(&"é".repeat(MAX_TITLE_CHARS)));
        assert!(!is_title(&"é".repeat(MAX_TITLE_CHARS + 1)));
    }

    #[test]
    fn a_note_is_told_by_its_ending() {
        for (path, stem) in [
            ("Home/a.b/Plan.md", Some("Home/a.b/Plan")),
            ("計画.MD", Some("計画")),
            ("v1.2.markdown", Some("v1.2")),
            ("Plan.md.txt", None),
            ("Plan.mdx", None),
            ("md", None),
            ("Home.md/Plan", None),
            (".md", None),
            ("Home/.md", None),
        ] {
            assert_eq!(note_path(path), stem, "{path}");
        }
    }
}
