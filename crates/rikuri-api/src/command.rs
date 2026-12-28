//! The kernel's commands and their parameters: Stage 00, then knowledge
//! (Stage Plan S01.14), encrypted content (S01.01), sources, ideas and artifacts (S01.02),
//! imports (S01.03), projects (S01.06), search (S01.07), the Markdown
//! projection (S01.08) and inert grants (S01.15). Every parameter struct refuses unknown fields, so a
//! misspelled or injected field is an error rather than silently ignored.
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
//! | `concept.deprecate` | yes | [`ConceptRef`] |
//! | `concept.alias` | yes | [`ConceptAlias`] |
//! | `concept.merge` | yes | [`ConceptMerge`] |
//! | `concept.unmerge` | yes | [`ConceptRef`] |
//! | `concept.forget` | yes | [`ConceptRef`] |
//! | `concept.show` | no | [`ConceptRef`] |
//! | `concept.find` | no | [`ConceptFind`] |
//! | `concept.list` | no | [`ListLimit`] |
//! | `claim.create` | yes | [`ClaimCreate`] |
//! | `claim.supersede` | yes | [`ClaimSupersede`] |
//! | `claim.forget` | yes | [`ClaimRef`] |
//! | `claim.show` | no | [`ClaimRef`] |
//! | `claim.list` | no | [`ClaimList`] |
//! | `relation.create` | yes | [`RelationCreate`] |
//! | `relation.review` | yes | [`RelationReview`] |
//! | `relation.correct` | yes | [`RelationCorrect`] |
//! | `relation.show` | no | [`RelationRef`] |
//! | `relation.list` | no | [`RelationList`] |
//! | `grant.create` | yes | [`GrantCreate`] |
//! | `grant.revoke` | yes | [`GrantRef`] |
//! | `grant.list` | no | [`GrantList`] |
//! | `content.put` | yes | [`ContentPut`] |
//! | `content.show` | no | [`ContentShow`] |
//! | `content.forget` | yes | [`ContentForget`] |
//! | `idea.capture` | yes | [`IdeaCapture`] |
//! | `idea.mark` | yes | [`IdeaMark`] |
//! | `idea.show` | no | [`IdeaRef`] |
//! | `idea.list` | no | [`IdeaList`] |
//! | `artifact.save` | yes, with a [`crate::payload`] | [`ArtifactSave`] |
//! | `artifact.list` | no | [`ArtifactList`] |
//! | `artifact.read` | no | [`ArtifactRef`] |
//! | `source.capture` | yes | [`SourceCapture`] |
//! | `source.update` | yes | [`SourceUpdate`] |
//! | `source.list` | no | [`SourceList`] |
//! | `source.show` | no | [`SourceRef`] |
//! | `source.read` | no | [`SourceRead`] |
//! | `message.add` | yes | [`MessageAdd`] |
//! | `message.list` | no | [`MessageList`] |
//! | `message.show` | no | [`MessageRef`] |
//! | `span.create` | yes | [`SpanCreate`] |
//! | `span.show` | no | [`SpanRef`] |
//! | `import.run` | yes, with a [`crate::payload`] | [`ImportRun`] |
//! | `project.create` | yes | [`ProjectCreate`] |
//! | `project.list` | no | [`ListLimit`] |
//! | `project.show` | no | [`ProjectRef`] |
//! | `project.resolve` | no | [`ProjectResolve`] |
//! | `location.add` | yes | [`LocationAdd`] |
//! | `location.choose` | yes | [`LocationRef`] |
//! | `location.retire` | yes | [`LocationRef`] |
//! | `search.run` | no | [`SearchRun`] |
//! | `projection.build` | yes (its own keys) | none |
//! | `projection.status` | no | none |
//! | `projection.edits` | no | [`ListLimit`] |
//! | `projection.edit` | no | [`ProjectionEditRef`] |

use std::collections::BTreeSet;

use rikuri_domain::{
    AnyId, ArtifactId, ClaimId, ConceptId, ContentId, ConversationId, DeletionUnitId, GrantId,
    IdeaId, LocationId, MessageId, PrivacyClass, ProjectId, ProjectionEditId, RelationId, RunId,
    SourceId, SourceSpanId, SourceVersionId, TaskId, Timestamp, wire_enum,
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
pub const CONCEPT_DEPRECATE: &str = "concept.deprecate";
pub const CONCEPT_ALIAS: &str = "concept.alias";
pub const CONCEPT_MERGE: &str = "concept.merge";
pub const CONCEPT_UNMERGE: &str = "concept.unmerge";
pub const CONCEPT_FORGET: &str = "concept.forget";
pub const CONCEPT_SHOW: &str = "concept.show";
pub const CONCEPT_FIND: &str = "concept.find";
pub const CONCEPT_LIST: &str = "concept.list";
pub const CLAIM_CREATE: &str = "claim.create";
pub const CLAIM_SUPERSEDE: &str = "claim.supersede";
pub const CLAIM_FORGET: &str = "claim.forget";
pub const CLAIM_SHOW: &str = "claim.show";
pub const CLAIM_LIST: &str = "claim.list";
pub const RELATION_CREATE: &str = "relation.create";
pub const RELATION_REVIEW: &str = "relation.review";
pub const RELATION_CORRECT: &str = "relation.correct";
pub const RELATION_SHOW: &str = "relation.show";
pub const RELATION_LIST: &str = "relation.list";
pub const GRANT_CREATE: &str = "grant.create";
pub const GRANT_REVOKE: &str = "grant.revoke";
pub const GRANT_LIST: &str = "grant.list";
pub const CONTENT_PUT: &str = "content.put";
pub const CONTENT_SHOW: &str = "content.show";
pub const CONTENT_FORGET: &str = "content.forget";
pub const IDEA_CAPTURE: &str = "idea.capture";
pub const IDEA_MARK: &str = "idea.mark";
pub const IDEA_SHOW: &str = "idea.show";
pub const IDEA_LIST: &str = "idea.list";
pub const ARTIFACT_SAVE: &str = "artifact.save";
pub const ARTIFACT_LIST: &str = "artifact.list";
pub const ARTIFACT_READ: &str = "artifact.read";
pub const SOURCE_CAPTURE: &str = "source.capture";
pub const SOURCE_UPDATE: &str = "source.update";
pub const SOURCE_LIST: &str = "source.list";
pub const SOURCE_SHOW: &str = "source.show";
pub const SOURCE_READ: &str = "source.read";
pub const MESSAGE_ADD: &str = "message.add";
pub const MESSAGE_LIST: &str = "message.list";
pub const MESSAGE_SHOW: &str = "message.show";
pub const SPAN_CREATE: &str = "span.create";
pub const SPAN_SHOW: &str = "span.show";
pub const IMPORT_RUN: &str = "import.run";
pub const PROJECT_CREATE: &str = "project.create";
pub const PROJECT_LIST: &str = "project.list";
pub const PROJECT_SHOW: &str = "project.show";
pub const PROJECT_RESOLVE: &str = "project.resolve";
pub const LOCATION_ADD: &str = "location.add";
pub const LOCATION_CHOOSE: &str = "location.choose";
pub const LOCATION_RETIRE: &str = "location.retire";
pub const SEARCH_RUN: &str = "search.run";
pub const PROJECTION_BUILD: &str = "projection.build";
pub const PROJECTION_STATUS: &str = "projection.status";
pub const PROJECTION_EDITS: &str = "projection.edits";
pub const PROJECTION_EDIT: &str = "projection.edit";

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
    CONCEPT_DEPRECATE,
    CONCEPT_ALIAS,
    CONCEPT_MERGE,
    CONCEPT_UNMERGE,
    CONCEPT_FORGET,
    CONCEPT_SHOW,
    CONCEPT_FIND,
    CONCEPT_LIST,
    CLAIM_CREATE,
    CLAIM_SUPERSEDE,
    CLAIM_FORGET,
    CLAIM_SHOW,
    CLAIM_LIST,
    RELATION_CREATE,
    RELATION_REVIEW,
    RELATION_CORRECT,
    RELATION_SHOW,
    RELATION_LIST,
    GRANT_CREATE,
    GRANT_REVOKE,
    GRANT_LIST,
    CONTENT_PUT,
    CONTENT_SHOW,
    CONTENT_FORGET,
    IDEA_CAPTURE,
    IDEA_MARK,
    IDEA_SHOW,
    IDEA_LIST,
    ARTIFACT_SAVE,
    ARTIFACT_LIST,
    ARTIFACT_READ,
    SOURCE_CAPTURE,
    SOURCE_UPDATE,
    SOURCE_LIST,
    SOURCE_SHOW,
    SOURCE_READ,
    MESSAGE_ADD,
    MESSAGE_LIST,
    MESSAGE_SHOW,
    SPAN_CREATE,
    SPAN_SHOW,
    IMPORT_RUN,
    PROJECT_CREATE,
    PROJECT_LIST,
    PROJECT_SHOW,
    PROJECT_RESOLVE,
    LOCATION_ADD,
    LOCATION_CHOOSE,
    LOCATION_RETIRE,
    SEARCH_RUN,
    PROJECTION_BUILD,
    PROJECTION_STATUS,
    PROJECTION_EDITS,
    PROJECTION_EDIT,
];

/// Commands that change canonical state and therefore need an idempotency
/// key. `system.init` uses a fixed built-in key: initialization happens once.
/// `projection.build` gives each edit it keeps a key of its own.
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
            | CONCEPT_DEPRECATE
            | CONCEPT_ALIAS
            | CONCEPT_MERGE
            | CONCEPT_UNMERGE
            | CONCEPT_FORGET
            | CLAIM_CREATE
            | CLAIM_SUPERSEDE
            | CLAIM_FORGET
            | RELATION_CREATE
            | RELATION_REVIEW
            | RELATION_CORRECT
            | GRANT_CREATE
            | GRANT_REVOKE
            | CONTENT_PUT
            | CONTENT_FORGET
            | IDEA_CAPTURE
            | IDEA_MARK
            | ARTIFACT_SAVE
            | SOURCE_CAPTURE
            | SOURCE_UPDATE
            | MESSAGE_ADD
            | SPAN_CREATE
            | IMPORT_RUN
            | PROJECT_CREATE
            | LOCATION_ADD
            | LOCATION_CHOOSE
            | LOCATION_RETIRE
            | PROJECTION_BUILD
    )
}

/// Whether bytes may follow the request line (see [`crate::payload`]).
pub fn takes_payload(command: &str) -> bool {
    matches!(command, IMPORT_RUN | ARTIFACT_SAVE)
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

/// Commands about one concept: `concept.accept`, `concept.deprecate`,
/// `concept.unmerge`, `concept.forget`, `concept.show`.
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

/// `claim.show`: one claim and the claims set against it. `claim.forget`:
/// erases it for good.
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

/// `relation.create`: the owner's own link between two concepts or claims, or
/// between one of those and its evidence: a source, or a passage of one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationCreate {
    /// For example `supports`, `contradicts` or `part_of`.
    pub relation_type: String,
    /// A concept or claim ID; for `supports`, `contradicts` and `qualifies` a
    /// claim, span or source ID.
    pub from: AnyId,
    /// A concept or claim ID; for `cites` and `derived_from` a span or source
    /// ID.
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

/// `relation.list`: the relations of one concept, claim, span or source. A
/// source's include those of its spans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelationList {
    /// A concept, claim, span or source ID.
    pub of: AnyId,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// `grant.create`: write down a permission to share. It is a record only:
/// nothing reads it, and nothing is shared by it (ADR 0017 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantCreate {
    /// `person`, `agent`, `space` or `project_space`.
    pub recipient_kind: String,
    /// An actor ID for a person or an agent, else a space ID. Not checked
    /// against anything: there is no register of others yet.
    pub recipient: AnyId,
    /// 1–100 concept, claim, relation, span or source IDs. Only these: the
    /// evidence of a claim, or the claims about a concept, are not included.
    pub objects: Vec<AnyId>,
    /// Of `read`, `suggest`, `history`, `export`, `reshare`; at least one.
    /// None includes another.
    pub uses: Vec<String>,
    /// When it ends. Either this or `until_revoked` is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    #[serde(default)]
    pub until_revoked: bool,
}

/// `grant.revoke`: take a grant back, for good. It stays in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantRef {
    pub grant_id: GrantId,
}

/// `grant.list`: the owner's grants, oldest first, revoked and expired ones
/// too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantList {
    /// Start after this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<GrantId>,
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

// --------------------------------------------------------------- ideas

/// `idea.capture`: an idea in the owner's words, stored encrypted in the
/// owner's space with a deletion unit of its own. `content.forget` of that
/// unit forgets it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdeaCapture {
    /// Something other than spaces; stored exactly as given. Nothing else is
    /// asked for (PRD IDEA-001).
    pub text: String,
    /// Defaults to `local_only`, the class of content nobody has classified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// Never shows the words.
impl std::fmt::Debug for IdeaCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdeaCapture")
            .field("bytes", &self.text.len())
            .field("privacy_class", &self.privacy_class)
            .finish_non_exhaustive()
    }
}

/// `idea.mark`: how far an idea has come. Any other state may follow any, as
/// people change their minds; the history has them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdeaMark {
    pub idea_id: IdeaId,
    /// `captured`, `exploring`, `promising`, `adopted`, `implemented`,
    /// `rejected` or `superseded`.
    pub state: String,
}

/// `idea.show`: one idea with its words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdeaRef {
    pub idea_id: IdeaId,
}

/// `idea.list`: the owner's ideas with how each begins, oldest first,
/// forgotten ones too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdeaList {
    /// Only those in this state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Start after this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<IdeaId>,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

// ----------------------------------------------------------- artifacts

/// `artifact.save`: a finished file, kept encrypted exactly as it is. The
/// file is the request's payload, and its path there its name, without
/// folders. `content.forget` of its deletion unit forgets both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactSave {
    /// Defaults to `local_only`, the class of content nobody has classified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// `artifact.read`: one artifact, with its bytes as [`crate::base64`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactRef {
    pub artifact_id: ArtifactId,
}

/// `artifact.list`: the owner's artifacts by name, oldest first, forgotten
/// ones too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactList {
    /// Start after this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<ArtifactId>,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

// ------------------------------------------------------------- sources
//
// A source is one chat or one note. Its text and titles are encrypted under
// one deletion unit; `content.forget` of that unit forgets all of it.

/// `source.capture`: a chat or note as captured, in a deletion unit of its
/// own. A chat gets its conversation with it, still without messages.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceCapture {
    /// `chatgpt_conversation` or `markdown_note`.
    pub kind: String,
    /// The original, exactly as captured; may be empty.
    pub text: String,
    /// 1–1000 characters. Encrypted like the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What captured it, for example `chatgpt/1`. Stored and logged in the
    /// clear, and kept after a forget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importer: Option<String>,
    /// When the original was observed; default now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<Timestamp>,
    /// Defaults to `local_only`. Everything in the source has this class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
}

/// `source.update`: a later capture of the same source. Earlier ones stay.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceUpdate {
    pub source_id: SourceId,
    /// As in [`SourceCapture`], like the three below.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<Timestamp>,
}

/// `source.list`: the owner's sources, oldest first, with their latest title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceList {
    /// Start after this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<SourceId>,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// `search.run`: the owner's messages, notes, titles, stored texts, concepts
/// and claims that hold every word of the query, best match first.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchRun {
    /// Words, and phrases in `"quotes"`; at most 200 characters. There is no
    /// other syntax.
    pub query: String,
    /// 1–200; default 20.
    #[serde(default = "default_hits")]
    pub limit: u32,
}

fn default_hits() -> u32 {
    20
}

/// `source.show`: one source, its versions and its conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub source_id: SourceId,
}

/// `source.read`: the original of one version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRead {
    pub source_version_id: SourceVersionId,
}

/// `message.add`: the next message of a conversation.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageAdd {
    pub conversation_id: ConversationId,
    /// The version of the source it was found in.
    pub source_version_id: SourceVersionId,
    /// The message it follows; none for a first message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<MessageId>,
    /// `user`, `assistant`, `system` or `tool`: who wrote it, as the source
    /// says. No role gives the text authority to instruct.
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<Timestamp>,
    /// May be empty: a message that held only an image has no text.
    pub text: String,
}

/// `message.list`: the messages of a conversation, in order, without their
/// text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageList {
    pub conversation_id: ConversationId,
    /// Start after the message with this ordinal; default 0, from the first.
    #[serde(default)]
    pub after: u32,
    /// 1–200; default 50.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// `message.show`: one message with its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageRef {
    pub message_id: MessageId,
}

/// `span.create`: an exact passage of a message or of a captured version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpanCreate {
    /// A message or source version ID.
    pub of: AnyId,
    /// Characters `start` up to but not including `end`, counted from 0.
    pub start: u64,
    pub end: u64,
}

/// `span.show`: one passage, with the words it points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpanRef {
    pub source_span_id: SourceSpanId,
}

// ------------------------------------------------------------- imports

/// `import.run`: every chat or note of an export, or none of it. The files
/// of the export are the request's payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRun {
    /// The importer's name, for example `chatgpt`, without its version.
    pub importer: String,
    /// When the export was observed; default now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<Timestamp>,
    /// For new sources; defaults to `local_only`. A known source keeps its
    /// class, and the import is refused if that is less restrictive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy_class: Option<PrivacyClass>,
    /// Forgotten sources to bring back, by the IDs an import listed.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub bring_back: BTreeSet<SourceId>,
}

// ------------------------------------------------------------- projects

/// `project.create`: a project to keep track of. It starts `untrusted_read`:
/// reading it never means running it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectCreate {
    /// 1–200 characters. No two projects may have the same name, whatever
    /// the capitals. Never copied into events.
    pub name: String,
}

/// `project.show`: a project and its locations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRef {
    pub project_id: ProjectId,
}

/// `project.resolve`: the authoritative location of a project, by its ID or
/// its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectResolve {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `location.add`: one more place where a project is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationAdd {
    pub project_id: ProjectId,
    /// `folder`, `git_remote` or `storage`.
    pub kind: String,
    /// The device a folder is on; not for the other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// An absolute path or a URL, without credentials. Never copied into
    /// events.
    pub address: String,
    /// Whether this is now the place that counts; default false.
    #[serde(default)]
    pub authoritative: bool,
}

/// `location.choose`: this is the place that counts. `location.retire`: the
/// project is no longer there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationRef {
    pub location_id: LocationId,
}

// ----------------------------------------------------------- projection

/// `projection.edit`: one kept edit of a generated page, with the page it
/// was made on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionEditRef {
    pub projection_edit_id: ProjectionEditId,
}

/// Never shows the text or the title.
impl std::fmt::Debug for SourceCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceCapture")
            .field("bytes", &self.text.len())
            .finish_non_exhaustive()
    }
}

/// Never shows the text or the title.
impl std::fmt::Debug for SourceUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceUpdate")
            .field("source_id", &self.source_id)
            .field("bytes", &self.text.len())
            .finish_non_exhaustive()
    }
}

/// Never shows the text.
impl std::fmt::Debug for MessageAdd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageAdd")
            .field("conversation_id", &self.conversation_id)
            .field("bytes", &self.text.len())
            .finish_non_exhaustive()
    }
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
                &CONCEPT_DEPRECATE,
                &CONCEPT_ALIAS,
                &CONCEPT_MERGE,
                &CONCEPT_UNMERGE,
                &CONCEPT_FORGET,
                &CLAIM_CREATE,
                &CLAIM_SUPERSEDE,
                &CLAIM_FORGET,
                &RELATION_CREATE,
                &RELATION_REVIEW,
                &RELATION_CORRECT,
                &GRANT_CREATE,
                &GRANT_REVOKE,
                &CONTENT_PUT,
                &CONTENT_FORGET,
                &IDEA_CAPTURE,
                &IDEA_MARK,
                &ARTIFACT_SAVE,
                &SOURCE_CAPTURE,
                &SOURCE_UPDATE,
                &MESSAGE_ADD,
                &SPAN_CREATE,
                &IMPORT_RUN,
                &PROJECT_CREATE,
                &LOCATION_ADD,
                &LOCATION_CHOOSE,
                &LOCATION_RETIRE,
                &PROJECTION_BUILD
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

    #[test]
    fn printing_an_idea_never_shows_its_words() {
        let idea = IdeaCapture {
            text: "secret".into(),
            privacy_class: None,
        };
        assert_eq!(
            format!("{idea:?}"),
            "IdeaCapture { bytes: 6, privacy_class: None, .. }"
        );
    }

    #[test]
    fn printing_a_source_or_message_never_shows_its_words() {
        let words = json!("secret");
        let capture: SourceCapture =
            serde_json::from_value(json!({"kind": "markdown_note", "text": words, "title": words}))
                .unwrap();
        assert_eq!(format!("{capture:?}"), "SourceCapture { bytes: 6, .. }");
        let id = |prefix: &str| format!("{prefix}_01ARZ3NDEKTSV4RRFFQ69G5FAV");
        let update: SourceUpdate = serde_json::from_value(
            json!({"source_id": id("source"), "text": words, "title": words}),
        )
        .unwrap();
        let add: MessageAdd = serde_json::from_value(
            json!({"conversation_id": id("conv"), "source_version_id": id("srcver"),
                   "role": "user", "text": words}),
        )
        .unwrap();
        for (shown, id) in [
            (format!("{update:?}"), "source_id: SourceId("),
            (format!("{add:?}"), "conversation_id: ConversationId("),
        ] {
            assert!(shown.contains("bytes: 6") && shown.contains(id), "{shown}");
            assert!(!shown.contains("secret"), "{shown}");
        }
    }
}
