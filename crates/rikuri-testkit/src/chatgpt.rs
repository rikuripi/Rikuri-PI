//! Made-up ChatGPT exports (S01.04). Their form follows public descriptions
//! of the export, since OpenAI does not document it. No real chat is here.

/// One chat with one question and one answer.
pub const MINIMUM: &str = include_str!("../fixtures/chatgpt/minimum.json");

/// Two chats. "Holiday plans" has an edited question, so two branches, and
/// what ChatGPT hides. The other has no title, and has pictures, a file,
/// code, a web page, speech, and two messages of a kind nobody knows.
pub const REPRESENTATIVE: &str = include_str!("../fixtures/chatgpt/representative.json");

/// [`REPRESENTATIVE`] later: "Holiday plans" has another title and one more
/// message, and there is a third chat.
pub const LATER: &str = include_str!("../fixtures/chatgpt/later.json");

/// [`REPRESENTATIVE`] as a new version of the format might have it, with
/// `nodes` instead of `mapping`.
pub const CHANGED_SCHEMA: &str = include_str!("../fixtures/chatgpt/changed-schema.json");
