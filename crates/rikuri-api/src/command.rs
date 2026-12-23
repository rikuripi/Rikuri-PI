//! The kernel's commands and their parameters: Stage 00, then knowledge
//! (Stage Plan S01.14) and encrypted content (S01.01). Every parameter struct refuses
//! unknown fields, so a misspelled or injected field is an error rather than
//! silently ignored.
//!
//! | Command | Consequential | Parameters |
//! |---|---|---|
//! | `system.init` | yes (built-in key) | none |
//! | `system.health` | no | none |
//! | `task.create` | yes | [`TaskCreate`] |
//! | `task.start` | yes | [`TaskStart`] |
//! | `task.step` | yes | [`TaskStep`] |
//! | `task.complete` | yes | [`TaskComplete`] |
//! | `state.show` | no | none |
//! | `ledger.tail` | no | [`LedgerTail`] |
//! | `space.create` | yes | [`SpaceCreate`] |
//! | `space.show` | no | none |
//! | `concept.create` | yes | [`ConceptCreate`] |
//! | `concept.accept` | yes | [`ConceptRef`] |
//! | `concept.alias` | yes | [`ConceptAlias`] |
//! | `concept.merge` | yes | [`ConceptMerge`] |
//! | `concept.unmerge` | yes | [`ConceptRef`] |
//! | `concept.show` | no | [`ConceptRef`] |
//! | `concept.find` | no | [`ConceptFind`] |
//! | `concept.list` | no | [`ListLimit`] |
//! | `claim.create` | yes | [`ClaimCreate`] |
//! | `claim.supersede` | yes | [`ClaimSupersede`] |
//! | `claim.show` | no | [`ClaimRef`] |
//! | `claim.list` | no | [`ClaimList`] |
//! | `relation.create` | yes | [`RelationCreate`] |
//! | `relation.review` | yes | [`RelationReview`] |
//! | `relation.correct` | yes | [`RelationCorrect`] |
//! | `relation.show` | no | [`RelationRef`] |
//! | `relation.list` | no | [`RelationList`] |
//! | `content.put` | yes | [`ContentPut`] |
//! | `content.show` | no | [`ContentShow`] |
//! | `content.forget` | yes | [`ContentForget`] |

use rikuri_domain::{
    AnyId, ClaimId, ConceptId, ContentId, DeletionUnitId, PrivacyClass, RelationId, RunId, TaskId,
    Timestamp, wire_enum,
};
use serde::{Deserialize, Serialize};

pub const SYSTEM_INIT: &str = "system.init";
pub const SYSTEM_HEALTH: &str = "system.health";
pub const TASK_CREATE: &str = "task.create";
pub const TASK_START: &str = "task.start";
pub const TASK_STEP: &str = "task.step";
pub const TASK_COMPLETE: &str = "task.complete";
pub const STATE_SHOW: &str = "state.show";
pub const LEDGER_TAIL: &str = "ledger.tail";
pub const SPACE_CREATE: &str = "space.create";
pub const SPACE_SHOW: &str = "space.show";
pub const CONCEPT_CREATE: &str = "concept.create";
pub const CONCEPT_ACCEPT: &str = "concept.accept";
pub const CONCEPT_ALIAS: &str = "concept.alias";
pub const CONCEPT_MERGE: &str = "concept.merge";
pub const CONCEPT_UNMERGE: &str = "concept.unmerge";
pub const CONCEPT_SHOW: &str = "concept.show";
pub const CONCEPT_FIND: &str = "concept.find";
pub const CONCEPT_LIST: &str = "concept.list";
pub const CLAIM_CREATE: &str = "claim.create";
pub const CLAIM_SUPERSEDE: &str = "claim.supersede";
pub const CLAIM_SHOW: &str = "claim.show";
pub const CLAIM_LIST: &str = "claim.list";
pub const RELATION_CREATE: &str = "relation.create";
pub const RELATION_REVIEW: &str = "relation.review";
pub const RELATION_CORRECT: &str = "relation.correct";
pub const RELATION_SHOW: &str = "relation.show";
pub const RELATION_LIST: &str = "relation.list";
pub const CONTENT_PUT: &str = "content.put";
pub const CONTENT_SHOW: &str = "content.show";
pub const CONTENT_FORGET: &str = "content.forget";

/// Every command, in the order above.
pub const ALL: &[&str] = &[
    SYSTEM_INIT,
    SYSTEM_HEALTH,
    TASK_CREATE,
    TASK_START,
    TASK_STEP,
    TASK_COMPLETE,
    STATE_SHOW,
    LEDGER_TAIL,
    SPACE_CREATE,
    SPACE_SHOW,
    CONCEPT_CREATE,
    CONCEPT_ACCEPT,
    CONCEPT_ALIAS,
    CONCEPT_MERGE,
    CONCEPT_UNMERGE,
    CONCEPT_SHOW,
    CONCEPT_FIND,
    CONCEPT_LIST,
    CLAIM_CREATE,
    CLAIM_SUPERSEDE,
    CLAIM_SHOW,
    CLAIM_LIST,
    RELATION_CREATE,
    RELATION_REVIEW,
    RELATION_CORRECT,
    RELATION_SHOW,
    RELATION_LIST,
    CONTENT_PUT,
    CONTENT_SHOW,
    CONTENT_FORGET,
];

/// Commands that change canonical state and therefore need an idempotency
/// key. `system.init` uses a fixed built-in key: initialization happens once.
pub fn is_consequential(command: &str) -> bool {
    matches!(
        command,
        SYSTEM_INIT
            | TASK_CREATE
            | TASK_START
            | TASK_STEP
            | TASK_COMPLETE
            | SPACE_CREATE
            | CONCEPT_CREATE
            | CONCEPT_ACCEPT
            | CONCEPT_ALIAS
            | CONCEPT_MERGE
            | CONCEPT_UNMERGE
            | CLAIM_CREATE
            | CLAIM_SUPERSEDE
            | RELATION_CREATE
            | RELATION_REVIEW
            | RELATION_CORRECT
            | CONTENT_PUT
            | CONTENT_FORGET
    )
}

/// Parameters of commands that take none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// `task.create`: a sample task in the owner's default project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCreate {
    /// 1–200 characters. Stored as task content, never copied into events.
    pub title: String,
    /// Defaults to `normal` for this owner-entered sample task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// `task.start`: begin a new run (attempt) of a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskStart {
    pub task_id: TaskId,
    pub expected_version: u64,
}

/// `task.step`: record one unit of work on the running run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskStep {
    pub task_id: TaskId,
    pub run_id: RunId,
    pub expected_version: u64,
}

wire_enum! {
    /// How a run ended. Completion, not proof of success.
    pub enum Outcome {
        Succeeded => "succeeded",
        Failed => "failed",
        Cancelled => "cancelled",
    }
}

wire_enum! {
    /// What independent verification found. Separate from the outcome: a
    /// run can report success that verification did not confirm
    /// (Architecture §4 invariant 10).
    pub enum VerificationStatus {
        Passed => "passed",
        Failed => "failed",
        NotRun => "not_run",
    }
}

/// `task.complete`: end the run with an outcome and a verification result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskComplete {
    pub task_id: TaskId,
    pub run_id: RunId,
    pub expected_version: u64,
    pub outcome: Outcome,
    pub verification: VerificationStatus,
}

/// `ledger.tail`: the most recent events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerTail {
    /// 1–1000; default 20.
    #[serde(default = "default_tail")]
    pub limit: u32,
}

fn default_tail() -> u32 {
    20
}

// ----------------------------------------------------------- knowledge
//
// Names from a fixed list (a claim's type, a relation's type, a decision)
// are plain text here; the kernel checks them against the knowledge layer's
// own list. The words a person writes (names, labels, aliases, claim text)
// are stored in the knowledge tables and never copied into events.

/// `space.create`: the owner's personal knowledge space, once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceCreate {
    /// 1–200 characters.
    pub name: String,
}

/// `concept.create`: one idea, in the owner's space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptCreate {
    /// 1–200 characters.
    pub label: String,
    /// A tag such as `en` or `zh-Hant`; default `und` (undetermined).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// True for an idea still to be confirmed; default false (accepted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<bool>,
    /// Defaults to `normal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// Commands about one concept: `concept.accept`, `concept.unmerge`,
/// `concept.show`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptRef {
    pub concept_id: ConceptId,
}

/// `concept.alias`: another name for the same concept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptAlias {
    pub concept_id: ConceptId,
    pub alias: String,
    /// As in [`ConceptCreate`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// `concept.merge`: `from` is the same idea as `into`. Reversible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptMerge {
    pub from: ConceptId,
    pub into: ConceptId,
}

/// `concept.find`: concepts whose label or alias is exactly `text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConceptFind {
    pub text: String,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// `concept.list`: the owner's concepts, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListLimit {
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// `claim.create`: a statement by the owner, about zero or more concepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimCreate {
    /// 1–4000 characters.
    pub text: String,
    /// `fact`, `hypothesis`, `definition`, `result`, `position` or `question`.
    pub claim_type: String,
    /// The concepts it is about.
    #[serde(default)]
    pub subjects: Vec<ConceptId>,
    /// The owner's confidence, 0–1000 (1000 is certain).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence_permille: Option<u16>,
    /// When the statement holds; either end may be unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<Timestamp>,
    /// When it was observed; default now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<Timestamp>,
    /// Defaults to the strictest class of its subjects, and may not be
    /// less strict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// `claim.supersede`: `new_claim_id` replaces `old_claim_id`, which stays
/// readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimSupersede {
    pub old_claim_id: ClaimId,
    pub new_claim_id: ClaimId,
}

/// `claim.show`: one claim and the claims set against it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimRef {
    pub claim_id: ClaimId,
}

/// `claim.list`: the owner's claims, or those about one concept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimList {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept_id: Option<ConceptId>,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// `relation.create`: the owner's own link between two concepts or claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationCreate {
    /// For example `supports`, `contradicts` or `part_of`.
    pub relation_type: String,
    /// A concept or claim ID.
    pub from: AnyId,
    /// A concept or claim ID.
    pub to: AnyId,
    /// 0–1000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength_permille: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_to: Option<Timestamp>,
    /// Defaults to the strictest class of its two ends, and may not be less
    /// strict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// `relation.review`: accept or reject a relation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationReview {
    pub relation_id: RelationId,
    /// `accept` or `reject`.
    pub decision: String,
}

/// `relation.correct`: cross a relation out and store the owner's version
/// beside it. What is absent or `null` here stays as it was; only `clear`
/// removes a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationCorrect {
    pub relation_id: RelationId,
    /// 0–1000.
    #[serde(default)]
    pub strength_permille: Option<u16>,
    #[serde(default)]
    pub valid_from: Option<Timestamp>,
    #[serde(default)]
    pub valid_to: Option<Timestamp>,
    /// Which of the three to remove, by name.
    #[serde(default)]
    pub clear: Vec<String>,
}

/// `relation.show`: one relation, and the ID of the one that corrected it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationRef {
    pub relation_id: RelationId,
}

/// `relation.list`: the relations of one concept or claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationList {
    /// A concept or claim ID.
    pub of: AnyId,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

// ------------------------------------------------------------- content

/// `content.put`: a private text, stored encrypted in the owner's space with
/// a deletion unit of its own.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentPut {
    /// Not empty; stored exactly as given. The whole request must fit in
    /// [`crate::MAX_REQUEST_BYTES`].
    pub text: String,
    /// Defaults to `local_only`, the class of content nobody has classified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// Never shows the text.
impl std::fmt::Debug for ContentPut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentPut")
            .field("bytes", &self.text.len())
            .field("privacy_class", &self.privacy_class)
            .finish_non_exhaustive()
    }
}

/// `content.show`: one stored text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentShow {
    pub content_id: ContentId,
}

/// `content.forget`: make everything in a deletion unit unreadable for good.
/// It must hold content; other kinds of unit are refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentForget {
    pub deletion_unit_id: DeletionUnitId,
}

fn default_limit() -> u32 {
    50
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parameters_refuse_unknown_fields() {
        assert!(serde_json::from_value::<TaskCreate>(json!({"title": "t"})).is_ok());
        assert!(
            serde_json::from_value::<TaskCreate>(json!({"title": "t", "approve": true})).is_err()
        );
        assert!(serde_json::from_value::<NoParams>(json!({"x": 1})).is_err());
        assert_eq!(
            serde_json::from_value::<LedgerTail>(json!({}))
                .unwrap()
                .limit,
            20
        );
    }

    #[test]
    fn only_state_changing_commands_are_consequential() {
        let consequential: Vec<_> = ALL.iter().filter(|c| is_consequential(c)).collect();
        assert_eq!(
            consequential,
            [
                &SYSTEM_INIT,
                &TASK_CREATE,
                &TASK_START,
                &TASK_STEP,
                &TASK_COMPLETE,
                &SPACE_CREATE,
                &CONCEPT_CREATE,
                &CONCEPT_ACCEPT,
                &CONCEPT_ALIAS,
                &CONCEPT_MERGE,
                &CONCEPT_UNMERGE,
                &CLAIM_CREATE,
                &CLAIM_SUPERSEDE,
                &RELATION_CREATE,
                &RELATION_REVIEW,
                &RELATION_CORRECT,
                &CONTENT_PUT,
                &CONTENT_FORGET
            ]
        );
    }

    #[test]
    fn outcome_and_verification_are_distinct_vocabularies() {
        assert_eq!(
            serde_json::to_value(Outcome::Succeeded).unwrap(),
            json!("succeeded")
        );
        assert_eq!(
            serde_json::to_value(VerificationStatus::NotRun).unwrap(),
            json!("not_run")
        );
        assert!("passed".parse::<Outcome>().is_err());
    }

    #[test]
    fn printing_a_content_put_never_shows_the_text() {
        let p = ContentPut {
            text: "secret".into(),
            privacy_class: None,
        };
        assert_eq!(
            format!("{p:?}"),
            "ContentPut { bytes: 6, privacy_class: None, .. }"
        );
    }
}
