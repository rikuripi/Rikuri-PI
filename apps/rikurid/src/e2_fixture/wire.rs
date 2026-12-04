//! Closed, fixture-only wire vocabulary. No Pi SDK or arbitrary JSON payloads.
use serde::{Deserialize, Serialize};

/// First-party fixture tool behavior, not a production tool capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolMode {
    Normal,
    Block,
}

/// Only the two fixed fixture correlation IDs exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallId {
    #[serde(rename = "e2-normal")]
    Normal,
    #[serde(rename = "e2-cancel")]
    Cancel,
}

/// The fixture never names a built-in/kernel tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolName {
    #[serde(rename = "rikuri_e2")]
    Fixture,
}

/// The entire fixture input vocabulary; not user content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Canary {
    #[serde(rename = "e2-canary")]
    Value,
}

/// Only the fixed result marker can be returned as model text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResultText {
    #[serde(rename = "E2_RESULT_OK")]
    Verified,
}

/// Typed fixture arguments; unknown fields are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolArguments {
    pub mode: ToolMode,
    pub value: Canary,
}

/// Neutral fixture response, exported only by an opt-in Linux test build.
/// A Pi adapter must translate this itself; Pi RPC/session types do not enter it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FixtureReply {
    Tool {
        id: CallId,
        name: ToolName,
        arguments: ToolArguments,
    },
    Text {
        text: ResultText,
    },
    Ack {},
    Refused {},
}
