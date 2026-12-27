//! The kernel's own entities: the owner, projects and their locations, ideas,
//! artifacts, kept edits of generated pages, sample tasks and their runs. They live in the object registry
//! (`rikuri-storage`); their history lives in the ledger.

use rikuri_api::command::{Outcome, VerificationStatus};
use rikuri_domain::{
    ActorId, AnyId, ArtifactId, ContentId, DeletionUnitId, EventId, ExecutionIntent, IdeaId,
    LocationId, PrivacyClass, ProjectId, ProjectTrust, ProjectionEditId, RunId, SchemaVersion,
    SpaceId, TaskId, Timestamp, wire_enum,
};
use rikuri_projects::Place;
use rikuri_storage::Entity;
use serde::{Deserialize, Serialize};

/// The Personal Intelligence owner, created once by `system.init`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Owner {
    pub id: ActorId,
    pub project_id: ProjectId,
    pub initialized_at: Timestamp,
}

impl Entity for Owner {
    type Id = ActorId;
    const KIND: &'static str = "actor";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> ActorId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        PrivacyClass::Normal
    }
}

/// A project; the first is the owner's Inbox. New projects are untrusted for execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub trust: ProjectTrust,
    pub intent: ExecutionIntent,
}

impl Entity for Project {
    type Id = ProjectId;
    const KIND: &'static str = "project";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> ProjectId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        PrivacyClass::Normal
    }
}

wire_enum! {
    pub enum LocationStatus {
        Current => "current",
        /// The project is not there any more. Kept, and never resolved.
        Retired => "retired",
    }
}

/// One place a project is. At most one of a project's is authoritative, and
/// that one is current.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub id: LocationId,
    pub project_id: ProjectId,
    pub place: Place,
    pub status: LocationStatus,
    pub authoritative: bool,
    pub deletion_unit_id: DeletionUnitId,
}

impl Entity for Location {
    type Id = LocationId;
    const KIND: &'static str = "location";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> LocationId {
        self.id
    }
    /// A path says much about its owner, and nobody has classified it.
    fn privacy_class(&self) -> PrivacyClass {
        PrivacyClass::UNCLASSIFIED
    }
    fn deletion_unit(&self) -> Option<DeletionUnitId> {
        Some(self.deletion_unit_id)
    }
}

wire_enum! {
    /// How far an idea has come (Architecture §20.2). None of them makes it a
    /// decision or a fact. "Attached" comes with `idea.attach` (S05.03).
    pub enum IdeaState {
        Captured => "captured",
        Exploring => "exploring",
        Promising => "promising",
        Adopted => "adopted",
        Implemented => "implemented",
        Rejected => "rejected",
        Superseded => "superseded",
    }
}

/// An idea in the owner's words, which never change and are encrypted
/// content in a deletion unit of its own. Forgetting that unit leaves this
/// row, without a word of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Idea {
    pub id: IdeaId,
    pub space_id: SpaceId,
    pub content_id: ContentId,
    pub state: IdeaState,
    pub created_by: ActorId,
    pub privacy_class: PrivacyClass,
    pub deletion_unit_id: DeletionUnitId,
}

impl Entity for Idea {
    type Id = IdeaId;
    const KIND: &'static str = "idea";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> IdeaId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        self.privacy_class
    }
    fn deletion_unit(&self) -> Option<DeletionUnitId> {
        Some(self.deletion_unit_id)
    }
}

/// A finished file, kept exactly as it was. Its name and its bytes are
/// encrypted content in one deletion unit of its own. Forgetting that unit
/// leaves this row, without either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub id: ArtifactId,
    pub space_id: SpaceId,
    pub name_content_id: ContentId,
    pub content_id: ContentId,
    pub created_by: ActorId,
    pub privacy_class: PrivacyClass,
    pub deletion_unit_id: DeletionUnitId,
}

impl Entity for Artifact {
    type Id = ArtifactId;
    const KIND: &'static str = "artifact";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> ArtifactId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        self.privacy_class
    }
    fn deletion_unit(&self) -> Option<DeletionUnitId> {
        Some(self.deletion_unit_id)
    }
}

/// An edit the owner made in a generated page, kept before the page was
/// replaced. The words, and where they were, are encrypted content in a
/// deletion unit of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionEdit {
    pub id: ProjectionEditId,
    pub space_id: SpaceId,
    /// The concept or claim the page is about; none for the index.
    pub page: Option<AnyId>,
    /// The page as it was found.
    pub edited: ContentId,
    /// Its path, and the generated text it was made from with its sources.
    pub base: ContentId,
    pub privacy_class: PrivacyClass,
    pub deletion_unit_id: DeletionUnitId,
}

impl Entity for ProjectionEdit {
    type Id = ProjectionEditId;
    const KIND: &'static str = "pedit";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> ProjectionEditId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        self.privacy_class
    }
    fn deletion_unit(&self) -> Option<DeletionUnitId> {
        Some(self.deletion_unit_id)
    }
}

wire_enum! {
    pub enum TaskStatus {
        Created => "created",
        Running => "running",
        Completed => "completed",
    }
}

/// A sample task. Its title is owner content: it carries a privacy class
/// and its own deletion unit, and no event ever copies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: TaskId,
    pub project_id: ProjectId,
    pub title: String,
    pub privacy_class: PrivacyClass,
    pub deletion_unit_id: DeletionUnitId,
    pub status: TaskStatus,
    pub steps_completed: u32,
    pub runs: u32,
    pub current_run: Option<RunId>,
    pub last_run: Option<RunId>,
}

impl Entity for Task {
    type Id = TaskId;
    const KIND: &'static str = "task";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> TaskId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        self.privacy_class
    }
    fn deletion_unit(&self) -> Option<DeletionUnitId> {
        Some(self.deletion_unit_id)
    }
}

wire_enum! {
    pub enum RunStatus {
        Running => "running",
        Completed => "completed",
    }
}

/// One attempt at a task. Completion (the outcome) and verification are
/// recorded separately, each linked to its own ledger event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id: RunId,
    pub task_id: TaskId,
    pub attempt: u32,
    pub status: RunStatus,
    pub steps: u32,
    pub outcome: Option<Outcome>,
    pub verification: Option<VerificationStatus>,
    pub started_event_id: EventId,
    pub completion_event_id: Option<EventId>,
    pub verification_event_id: Option<EventId>,
}

impl Entity for Run {
    type Id = RunId;
    const KIND: &'static str = "run";
    const SCHEMA: SchemaVersion = SchemaVersion::V1;
    fn id(&self) -> RunId {
        self.id
    }
    fn privacy_class(&self) -> PrivacyClass {
        PrivacyClass::Normal
    }
}
