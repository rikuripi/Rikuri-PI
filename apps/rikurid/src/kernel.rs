//! The kernel: every command, in-process. `Kernel::handle` is the
//! in-process adapter; the daemon's socket server passes each request to the
//! same function, so both adapters share all kernel code (T00.09).
//!
//! A consequential command is one transaction (Architecture §8):
//! idempotency check → state change → event append → idempotency record →
//! commit. A retry with the same key after any crash point returns the
//! stored response and changes nothing.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rikuri_api::command::{
    self, LedgerTail, NoParams, TaskComplete, TaskCreate, TaskStart, TaskStep,
};
use rikuri_api::{ApiError, ENVELOPE_VERSION, ErrorCode, Request, Response};
use rikuri_content::ContentStore;
use rikuri_domain::{
    ActorId, Clock, DeletionUnitId, EventId, ExecutionIntent, IdSource, PrivacyClass, ProjectId,
    ProjectTrust, RiskClass, RunId, TaskId, Timestamp, bounded,
};
use rikuri_import::{ChatGpt, Importer, Markdown};
use rikuri_ledger::{
    EventStatus, EventType, IdempotencyCheck, IdempotencyKey, IdempotencyRecord, LedgerError,
    NewEvent,
};
use rikuri_storage::{
    Migrations, Repository, SqliteRepository, StorageError, Store, StoreFailure, Tx,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::crash::{CrashHook, CrashPoint, Crashed, Progress};
use crate::entities::{Owner, Project, Run, RunStatus, Task, TaskStatus};
use crate::health::{self, ComponentHealth, ConsistencyReport};

pub(crate) mod artifacts;
pub(crate) mod backup;
pub(crate) mod content;
pub(crate) mod forget;
pub(crate) mod grants;
pub(crate) mod ideas;
pub(crate) mod imports;
pub(crate) mod knowledge;
pub(crate) mod projection;
pub(crate) mod projects;
mod search;
pub(crate) mod sources;
pub use content::{blob_dir, master_key_path};
use knowledge::Write;
use rikuri_knowledge::Forget;

/// Idempotency is always enforced in real use. Only the T00.08 regression
/// (which must show the crash gate fails without it) turns it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idempotency {
    Enforced,
    DisabledForRegressionTest,
}

/// The kernel's seams. Production: `SystemIdSource`, `SystemClock`,
/// `NoCrash`, `Idempotency::Enforced`.
pub struct KernelConfig {
    pub ids: Box<dyn IdSource>,
    pub clock: Box<dyn Clock>,
    pub crash: Box<dyn CrashHook>,
    pub idempotency: Idempotency,
}

/// Why the kernel could not open.
#[derive(Debug, thiserror::Error)]
pub enum KernelError {
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// The canonical database inside a Rikuri home directory.
pub fn database_path(home: &Path) -> PathBuf {
    home.join("state").join("rikuri.db")
}

/// Every component with tables in that database.
pub(crate) fn migrations() -> &'static [&'static Migrations] {
    &[
        &rikuri_ledger::MIGRATIONS,
        &rikuri_knowledge::MIGRATIONS,
        &rikuri_content::MIGRATIONS,
        &rikuri_sources::MIGRATIONS,
        &rikuri_sources::IMPORT_MIGRATIONS,
        &rikuri_backup::MIGRATIONS,
    ]
}

/// The fixed key `system.init` records: initialization happens once.
const INIT_KEY: &str = "rikuri-system-init-v1";
const MAX_TITLE_CHARS: usize = 200;
const MAX_REQUEST_ID_CHARS: usize = 64;

/// The most tasks `state.show` lists; `tasks_truncated` says when there are more.
const MAX_SHOWN_TASKS: u32 = 1000;

/// What a command's candidate check needs beyond the command itself: the
/// write it was asked for, when it writes typed tables.
#[derive(Clone, Copy)]
enum Asked<'a> {
    Task,
    Knowledge(&'a Write),
    Content(&'a ContentStore, &'a content::Write),
    Sources(&'a ContentStore, &'a sources::Write),
    Import(&'a ContentStore, &'a imports::Run<'a>),
    Projects(&'a projects::Write),
    Grants(&'a grants::Write),
    Ideas(&'a ContentStore, &'a ideas::Write),
    Artifact(&'a ContentStore, &'a artifacts::Save<'a>),
    Projection(&'a ContentStore, &'a projection::Keep),
}

/// The rows such a command names as they were before it ran, read here so its
/// spec does not depend on the plan.
enum Before<'a> {
    Task,
    Knowledge(&'a Write, Box<crate::candidate::Before>),
    Content(
        &'a ContentStore,
        &'a content::Write,
        crate::candidate::ContentBefore,
    ),
    Sources(
        &'a ContentStore,
        &'a sources::Write,
        Box<crate::candidate::SourceBefore>,
    ),
    Import(
        &'a ContentStore,
        &'a imports::Run<'a>,
        crate::candidate::ImportBefore,
    ),
    Projects(&'a projects::Write, crate::candidate::ProjectsBefore),
    Grants(&'a grants::Write, crate::candidate::GrantsBefore),
    Ideas(
        &'a ContentStore,
        &'a ideas::Write,
        crate::candidate::IdeasBefore,
    ),
    Artifact(
        &'a ContentStore,
        &'a artifacts::Save<'a>,
        crate::candidate::ArtifactBefore,
    ),
    Projection(
        &'a ContentStore,
        &'a projection::Keep,
        crate::candidate::ProjectionBefore,
    ),
}

impl<'a> Asked<'a> {
    fn before(self, tx: &Tx<'_>) -> Result<Before<'a>, StorageError> {
        Ok(match self {
            Asked::Task => Before::Task,
            Asked::Knowledge(w) => {
                Before::Knowledge(w, Box::new(crate::candidate::Before::read(tx, w)?))
            }
            Asked::Content(c, w) => {
                Before::Content(c, w, crate::candidate::ContentBefore::read(tx, w)?)
            }
            Asked::Sources(c, w) => {
                Before::Sources(c, w, Box::new(crate::candidate::SourceBefore::read(tx, w)?))
            }
            Asked::Import(c, run) => {
                Before::Import(c, run, crate::candidate::ImportBefore::read(tx, c, run)?)
            }
            Asked::Projects(w) => {
                Before::Projects(w, crate::candidate::ProjectsBefore::read(tx, w)?)
            }
            Asked::Grants(w) => Before::Grants(w, crate::candidate::GrantsBefore::read(tx, w)?),
            Asked::Ideas(c, w) => Before::Ideas(c, w, crate::candidate::IdeasBefore::read(tx, w)?),
            Asked::Artifact(c, w) => {
                Before::Artifact(c, w, crate::candidate::ArtifactBefore::read(tx)?)
            }
            Asked::Projection(c, w) => {
                Before::Projection(c, w, crate::candidate::ProjectionBefore::read(tx, w)?)
            }
        })
    }

    /// A stored answer is the answer to this request only if everything the
    /// request hash leaves out agrees too.
    fn replays(self, tx: &Tx<'_>, record: &IdempotencyRecord) -> Result<(), Fail> {
        match self {
            Asked::Content(c, content::Write::Put { text, .. })
            | Asked::Ideas(c, ideas::Write::Capture { text, .. })
                if !content::same_text(tx, c, record, text)? =>
            {
                Err(idempotency_conflict(record))
            }
            Asked::Sources(c, w) if !sources::same_words(tx, c, record, w)? => {
                Err(idempotency_conflict(record))
            }
            Asked::Knowledge(w) if !knowledge::same_words(tx, record, w)? => {
                Err(idempotency_conflict(record))
            }
            Asked::Import(c, run) if !imports::same_export(tx, c, record, run)? => {
                Err(idempotency_conflict(record))
            }
            Asked::Artifact(c, w) if !artifacts::same_file(tx, c, record, w)? => {
                Err(idempotency_conflict(record))
            }
            _ => Ok(()),
        }
    }

    /// The request's hash, without any private words: it is kept after a
    /// forget, and would confirm a guess (ADR 0020 §2).
    fn hash(self, command: &str, params: &Value) -> String {
        let words = match self {
            Asked::Content(..) | Asked::Ideas(..) => content::WORDS,
            Asked::Knowledge(_) => knowledge::WORDS,
            Asked::Sources(..) => sources::WORDS,
            // the words of an import and an artifact are their payload, which
            // is not a parameter, and a kept edit's are not in its request at all
            Asked::Task
            | Asked::Import(..)
            | Asked::Artifact(..)
            | Asked::Projects(_)
            | Asked::Grants(_)
            | Asked::Projection(..) => &[],
        };
        rikuri_ledger::request_hash(command, &content::without(words, params))
    }
}

fn idempotency_conflict(record: &IdempotencyRecord) -> Fail {
    Fail::Api(
        ApiError::new(
            ErrorCode::IdempotencyConflict,
            format!(
                "idempotency key was already used for a different {} request",
                record.command
            ),
        )
        .with_details(json!({"event_id": record.event_id})),
    )
}

pub struct Kernel {
    store: Store,
    content: content::Service,
    backup: backup::Service,
    search: search::Service,
    projection: projection::Service,
    importers: Vec<Box<dyn Importer>>,
    ids: Box<dyn IdSource>,
    crash: Box<dyn CrashHook>,
    idempotency: Idempotency,
    consistency: Mutex<ComponentHealth>,
    /// Set when current state and ledger history disagree (owner decision
    /// 2026-10-08): reads and health are served, every write is refused
    /// until the owner repairs the store. Sticky for the daemon's lifetime.
    quarantine: Mutex<Option<String>>,
}

/// Internal failure: a typed API error, or a simulated crash.
enum Fail {
    Api(ApiError),
    Crashed(Crashed),
}

/// A storage failure or an internal kernel failure counts against the
/// store's health; a refused request (validation, not found, conflict) or a
/// simulated crash does not.
impl StoreFailure for Fail {
    fn store_failure(&self) -> Option<String> {
        match self {
            Fail::Api(e) if matches!(e.code, ErrorCode::StorageFailure | ErrorCode::Internal) => {
                Some(bounded(&e.message))
            }
            _ => None,
        }
    }
}

impl From<ApiError> for Fail {
    fn from(e: ApiError) -> Fail {
        Fail::Api(e)
    }
}

impl From<Crashed> for Fail {
    fn from(c: Crashed) -> Fail {
        Fail::Crashed(c)
    }
}

impl From<StorageError> for Fail {
    fn from(e: StorageError) -> Fail {
        Fail::Api(storage_error(e))
    }
}

impl From<LedgerError> for Fail {
    fn from(e: LedgerError) -> Fail {
        match e {
            LedgerError::Storage(s) => Fail::Api(storage_error(s)),
            other => Fail::Api(ApiError::new(
                ErrorCode::Internal,
                format!("ledger refused the kernel's event: {other}"),
            )),
        }
    }
}

fn storage_error(e: StorageError) -> ApiError {
    match e {
        StorageError::VersionConflict {
            kind,
            id,
            expected,
            actual,
        } => ApiError::new(
            ErrorCode::VersionConflict,
            format!("{kind} {id} is at version {actual}, not {expected}"),
        )
        .with_details(json!({"id": id, "expected": expected, "actual": actual})),
        StorageError::NotFound { kind, id } => {
            ApiError::new(ErrorCode::NotFound, format!("{kind} {id} not found"))
                .with_details(json!({"id": id}))
        }
        other => ApiError::new(ErrorCode::StorageFailure, other.to_string()),
    }
}

/// What a consequential command's plan produced: the response result and
/// the events to append. State changes were already made in the
/// transaction.
pub(crate) struct Planned {
    pub(crate) result: Value,
    pub(crate) events: Vec<NewEvent>,
}

/// What a transaction has written so far (E1 M1). Any row write moves
/// SQLite's change count (inserts, updates and deletes, triggers included);
/// the ledger and idempotency marks are belt and braces that name what was
/// appended or recorded. Not covered: schema (DDL) and `PRAGMA` writes, and
/// rows REPLACE removes, which the change count does not see; no kernel
/// code makes them in a command's transaction. A savepoint rolled back
/// after the check would still be refused: `ROLLBACK TO` does not lower the
/// count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    changes: u64,
    newest_event: Option<u64>,
    newest_record: Option<i64>,
}

/// Refuses the command, so the transaction rolls back, if anything was
/// written since `closed`. `after` names what the window followed.
fn seal(closed: &Window, now: &Window, after: &str) -> Result<(), Fail> {
    if closed == now {
        return Ok(());
    }
    Err(Fail::Api(ApiError::new(
        ErrorCode::Internal,
        format!(
            "write outside the candidate check refused before promotion: something was \
             written, appended or recorded after {after} (marks {closed:?} → {now:?})"
        ),
    )))
}

struct Applied {
    result: Value,
    replayed: bool,
}

impl Kernel {
    /// Opens (or creates) the canonical store under `home` and the master
    /// key's file, then checks that state agrees with ledger history before
    /// serving anything.
    pub fn open(home: &Path, config: KernelConfig) -> Result<Kernel, KernelError> {
        let store = Store::open(&database_path(home), config.clock, migrations())?;
        let content = content::Service::open(home, &store);
        let kernel = Kernel {
            store,
            content,
            backup: backup::Service::default(),
            search: search::Service::default(),
            projection: projection::Service::new(home),
            importers: vec![Box::new(ChatGpt), Box::new(Markdown)],
            ids: config.ids,
            crash: config.crash,
            idempotency: config.idempotency,
            consistency: Mutex::new(ComponentHealth::new("ledger_consistency")),
            quarantine: Mutex::new(None),
        };
        kernel.check_consistency();
        // finishes a forget that a crash or a full disk interrupted
        kernel.purge_content();
        // and leaves nothing forgotten, and no kept edit, in the clear
        kernel.clear_projection();
        // and tells backups made earlier what must not come back
        kernel.tell_backups();
        Ok(kernel)
    }

    /// The in-process adapter: one request in, one response out.
    pub fn handle(&self, req: &Request) -> Response {
        self.handle_with(req, &[])
    }

    /// As [`Kernel::handle`], with the bytes that followed the request.
    pub fn handle_with(&self, req: &Request, payload: &[u8]) -> Response {
        let rid = req.request_id.clone();
        match self.dispatch(req, payload) {
            Ok(applied) => {
                let mut response = Response::success(rid, applied.result);
                response.replayed = applied.replayed;
                response
            }
            Err(Fail::Api(e)) => Response::failure(rid, e),
            Err(Fail::Crashed(c)) => Response::failure(
                rid,
                ApiError::new(
                    ErrorCode::DaemonUnavailable,
                    format!(
                        "simulated crash at {}; retry with the same idempotency key",
                        c.point
                    ),
                ),
            ),
        }
    }

    fn dispatch(&self, req: &Request, payload: &[u8]) -> Result<Applied, Fail> {
        if req.v != ENVELOPE_VERSION {
            return Err(ApiError::new(
                ErrorCode::UnsupportedEnvelopeVersion,
                format!(
                    "envelope version {} is not supported; this daemon speaks {ENVELOPE_VERSION}",
                    req.v
                ),
            )
            .into());
        }
        if req
            .request_id
            .as_deref()
            .is_some_and(|r| r.chars().count() > MAX_REQUEST_ID_CHARS)
        {
            return Err(invalid(format!(
                "request_id is longer than {MAX_REQUEST_ID_CHARS} characters"
            ))
            .into());
        }
        let announced = req.payload_len()?;
        if announced != payload.len() {
            return Err(invalid(format!(
                "the payload is {} bytes, not the {announced} announced",
                payload.len()
            ))
            .into());
        }
        match req.command.as_str() {
            command::SYSTEM_INIT => {
                let _: NoParams = params(req)?;
                no_client_key(req, "uses its own built-in key")?;
                let key = key(INIT_KEY)?;
                self.consequential(req, &key, Asked::Task, |tx, now| {
                    self.plan_init(tx, now, &key)
                })
            }
            command::SYSTEM_HEALTH => {
                let _: NoParams = params(req)?;
                no_client_key(req, "changes nothing")?;
                Ok(read_only(self.health()))
            }
            command::TASK_CREATE => {
                let p: TaskCreate = params(req)?;
                let key = client_key(req)?;
                self.consequential(req, &key, Asked::Task, |tx, now| {
                    self.plan_create(tx, now, &key, &p)
                })
            }
            command::TASK_START => {
                let p: TaskStart = params(req)?;
                let key = client_key(req)?;
                self.consequential(req, &key, Asked::Task, |tx, now| {
                    self.plan_start(tx, now, &key, &p)
                })
            }
            command::TASK_STEP => {
                let p: TaskStep = params(req)?;
                let key = client_key(req)?;
                self.consequential(req, &key, Asked::Task, |tx, now| {
                    self.plan_step(tx, now, &key, &p)
                })
            }
            command::TASK_COMPLETE => {
                let p: TaskComplete = params(req)?;
                let key = client_key(req)?;
                self.consequential(req, &key, Asked::Task, |tx, now| {
                    self.plan_complete(tx, now, &key, &p)
                })
            }
            command::STATE_SHOW => {
                let _: NoParams = params(req)?;
                no_client_key(req, "changes nothing")?;
                Ok(read_only(self.store.read(|tx| self.state(tx))?))
            }
            command::LEDGER_TAIL => {
                let p: LedgerTail = params(req)?;
                no_client_key(req, "changes nothing")?;
                if !(1..=1000).contains(&p.limit) {
                    return Err(invalid("limit must be 1–1000".into()).into());
                }
                let events = self
                    .store
                    .read(|tx| rikuri_ledger::tail(tx, p.limit).map_err(Fail::from))?;
                Ok(read_only(json!({ "events": events })))
            }
            command::SPACE_CREATE => self.write(req, |p: command::SpaceCreate| Ok(p.into())),
            command::CONCEPT_CREATE => self.write(req, |p: command::ConceptCreate| Ok(p.into())),
            command::CONCEPT_ACCEPT => self.write(req, |p: command::ConceptRef| {
                Ok(Write::AcceptConcept {
                    concept: p.concept_id,
                })
            }),
            command::CONCEPT_DEPRECATE => self.write(req, |p: command::ConceptRef| {
                Ok(Write::DeprecateConcept {
                    concept: p.concept_id,
                })
            }),
            command::CONCEPT_ALIAS => self.write(req, |p: command::ConceptAlias| Ok(p.into())),
            command::CONCEPT_MERGE => self.write(req, |p: command::ConceptMerge| Ok(p.into())),
            command::CONCEPT_UNMERGE => self.write(req, |p: command::ConceptRef| {
                Ok(Write::Unmerge {
                    concept: p.concept_id,
                })
            }),
            command::CONCEPT_FORGET => {
                let p: command::ConceptRef = params(req)?;
                self.forget_knowledge(req, Forget::Concept(p.concept_id))
            }
            command::CLAIM_FORGET => {
                let p: command::ClaimRef = params(req)?;
                self.forget_knowledge(req, Forget::Claim(p.claim_id))
            }
            command::CLAIM_CREATE => self.write(req, knowledge::claim),
            command::CLAIM_SUPERSEDE => self.write(req, |p: command::ClaimSupersede| Ok(p.into())),
            command::RELATION_CREATE => self.write(req, knowledge::relation),
            command::RELATION_REVIEW => self.write(req, knowledge::review),
            command::RELATION_CORRECT => self.write(req, knowledge::correct),
            command::CONTENT_PUT => self.write_content(req, content::put),
            command::CONTENT_FORGET => self.write_content(req, content::forget),
            command::CONTENT_SHOW => self.read_texts(req, content::show),
            command::IDEA_CAPTURE => self.write_ideas(req, ideas::capture),
            command::IDEA_MARK => self.write_ideas(req, ideas::mark),
            command::IDEA_SHOW => self.read_texts(req, ideas::show),
            command::IDEA_LIST => self.read_texts(req, ideas::list),
            command::ARTIFACT_SAVE => self.save_artifact(req, payload),
            command::ARTIFACT_LIST => self.read_texts(req, artifacts::list),
            command::ARTIFACT_READ => self.read_texts(req, artifacts::read),
            command::SOURCE_CAPTURE => self.write_sources(req, sources::capture),
            command::SOURCE_UPDATE => self.write_sources(req, sources::update),
            command::MESSAGE_ADD => self.write_sources(req, sources::message),
            command::SPAN_CREATE => self.write_sources(req, sources::span),
            command::SOURCE_LIST => self.read_texts(req, sources::list_sources),
            command::SOURCE_SHOW => self.read_texts(req, sources::show_source),
            command::SOURCE_READ => self.read_texts(req, sources::read_source),
            command::MESSAGE_LIST => self.read(req, sources::list_messages),
            command::MESSAGE_SHOW => self.read_texts(req, sources::show_message),
            command::SPAN_SHOW => self.read_texts(req, sources::show_span),
            command::IMPORT_RUN => self.import(req, payload),
            command::GRANT_CREATE => self.write_grants(req, grants::create),
            command::GRANT_REVOKE => self.write_grants(req, |p: command::GrantRef| {
                Ok(grants::Write::Revoke { grant: p.grant_id })
            }),
            command::GRANT_LIST => self.read(req, grants::list),
            command::PROJECT_CREATE => self.write_projects(req, projects::create),
            command::LOCATION_ADD => self.write_projects(req, projects::add),
            command::LOCATION_CHOOSE => self.write_projects(req, |p: command::LocationRef| {
                Ok(projects::Write::Choose {
                    location: p.location_id,
                })
            }),
            command::LOCATION_RETIRE => self.write_projects(req, |p: command::LocationRef| {
                Ok(projects::Write::Retire {
                    location: p.location_id,
                })
            }),
            command::PROJECT_LIST => self.read(req, projects::list),
            command::PROJECT_SHOW => self.read(req, projects::show),
            command::PROJECT_RESOLVE => self.read(req, projects::resolve),
            command::SEARCH_RUN => self.run_search(req),
            command::PROJECTION_BUILD => self.build_projection(req),
            command::PROJECTION_STATUS => self.projection_status(req),
            command::PROJECTION_EDITS => self.read_texts(req, projection::list),
            command::PROJECTION_EDIT => self.read_texts(req, projection::show),
            command::SPACE_SHOW => self.read(req, |tx, _: &NoParams| knowledge::show_space(tx)),
            command::CONCEPT_SHOW => self.read(req, knowledge::show_concept),
            command::CONCEPT_FIND => self.read(req, knowledge::find_concepts),
            command::CONCEPT_LIST => self.read(req, knowledge::list_concepts),
            command::CLAIM_SHOW => self.read(req, knowledge::show_claim),
            command::CLAIM_LIST => self.read(req, knowledge::list_claims),
            command::RELATION_SHOW => self.read(req, knowledge::show_relation),
            command::RELATION_LIST => self.read(req, knowledge::list_relations),
            other => Err(ApiError::new(
                ErrorCode::UnknownCommand,
                format!(
                    "unknown command {:?}; known: {}",
                    truncate(other),
                    command::ALL.join(", ")
                ),
            )
            .into()),
        }
    }

    /// A knowledge write: its parameters, parsed once, drive both the plan
    /// and the candidate spec.
    fn write<P: DeserializeOwned>(
        &self,
        req: &Request,
        parse: impl FnOnce(P) -> Result<Write, Fail>,
    ) -> Result<Applied, Fail> {
        let write = parse(params(req)?)?;
        let key = client_key(req)?;
        self.consequential(req, &key, Asked::Knowledge(&write), |tx, now| {
            self.plan_knowledge(tx, now, &key, &write)
        })
    }

    /// A content write, as [`Kernel::write`]. Refused before the transaction
    /// when content cannot be used, so the store is not blamed for it.
    fn write_content<P: DeserializeOwned>(
        &self,
        req: &Request,
        parse: impl FnOnce(P) -> Result<content::Write, Fail>,
    ) -> Result<Applied, Fail> {
        let write = parse(params(req)?)?;
        let key = client_key(req)?;
        let content = self
            .content
            .for_write(matches!(write, content::Write::Put { .. }))?;
        // read before: afterwards nobody can say what to look for
        let held = match write {
            content::Write::Forget { unit } => Some((unit, self.held_in(unit, content)?)),
            content::Write::Put { .. } => None,
        };
        if let Some((_, held)) = &held {
            self.forget_pages_first(held);
        }
        let asked = Asked::Content(content, &write);
        let mut applied = self.consequential(req, &key, asked, |tx, now| {
            self.plan_content(tx, now, &key, content, &write)
        })?;
        if let Some((unit, held)) = held {
            let rest = self.forget_pages(&held);
            let units = std::iter::once(unit).chain(held.units());
            applied.result = self.with_erased(units.collect(), &rest, applied.result);
            match self.store.read(|tx| knowledge::claims_resting_on(tx, unit)) {
                Ok(left) if left.is_empty() => {}
                Ok(left) => applied.result["claims_left"] = projection::some(&left),
                Err(_) => applied.result["claims_left"] = json!("not known"),
            }
            applied.result = self.with_backups_behind(applied.result);
        }
        Ok(applied)
    }

    /// A source write, as [`Kernel::write_content`].
    fn write_sources<P: DeserializeOwned>(
        &self,
        req: &Request,
        parse: impl FnOnce(P) -> Result<sources::Write, Fail>,
    ) -> Result<Applied, Fail> {
        let write = parse(params(req)?)?;
        let key = client_key(req)?;
        let content = self
            .content
            .for_write(!matches!(write, sources::Write::CreateSpan { .. }))?;
        self.consequential(req, &key, Asked::Sources(content, &write), |tx, now| {
            self.plan_sources(tx, now, &key, content, &write)
        })
    }

    /// A registry write, as [`Kernel::write`].
    fn write_projects<P: DeserializeOwned>(
        &self,
        req: &Request,
        parse: impl FnOnce(P) -> Result<projects::Write, Fail>,
    ) -> Result<Applied, Fail> {
        let write = parse(params(req)?)?;
        let key = client_key(req)?;
        self.consequential(req, &key, Asked::Projects(&write), |tx, now| {
            self.plan_projects(tx, now, &key, &write)
        })
    }

    /// A grant write, as [`Kernel::write`].
    fn write_grants<P: DeserializeOwned>(
        &self,
        req: &Request,
        parse: impl FnOnce(P) -> Result<grants::Write, Fail>,
    ) -> Result<Applied, Fail> {
        let write = parse(params(req)?)?;
        let key = client_key(req)?;
        self.consequential(req, &key, Asked::Grants(&write), |tx, now| {
            self.plan_grants(tx, now, &key, &write)
        })
    }

    /// An idea write, as [`Kernel::write_content`].
    fn write_ideas<P: DeserializeOwned>(
        &self,
        req: &Request,
        parse: impl FnOnce(P) -> Result<ideas::Write, Fail>,
    ) -> Result<Applied, Fail> {
        let write = parse(params(req)?)?;
        let key = client_key(req)?;
        let content = self
            .content
            .for_write(matches!(write, ideas::Write::Capture { .. }))?;
        self.consequential(req, &key, Asked::Ideas(content, &write), |tx, now| {
            self.plan_ideas(tx, now, &key, content, &write)
        })
    }

    /// Erases what was forgotten, unless writes are refused.
    fn purge_content(&self) {
        if self.quarantined().is_none() {
            self.content.purge(&self.store);
        }
    }

    /// A read that takes no key and changes nothing.
    fn read<P: DeserializeOwned>(
        &self,
        req: &Request,
        show: impl FnOnce(&Tx<'_>, &P) -> Result<Value, Fail>,
    ) -> Result<Applied, Fail> {
        let p: P = params(req)?;
        no_client_key(req, "changes nothing")?;
        Ok(read_only(self.store.read(|tx| show(tx, &p))?))
    }

    /// A read, as [`Kernel::read`], of something that holds encrypted text.
    fn read_texts<P: DeserializeOwned>(
        &self,
        req: &Request,
        show: impl FnOnce(&Tx<'_>, &ContentStore, &P) -> Result<Value, Fail>,
    ) -> Result<Applied, Fail> {
        let content = self.content.get();
        self.read(req, |tx, p| show(tx, content?, p))
    }

    /// The one-transaction path for every consequential command.
    fn consequential(
        &self,
        req: &Request,
        key: &IdempotencyKey,
        asked: Asked<'_>,
        plan: impl FnOnce(&Tx<'_>, Timestamp) -> Result<Planned, Fail>,
    ) -> Result<Applied, Fail> {
        let command = req.command.as_str();
        let hash = asked.hash(command, &req.params);
        if let Some(reason) = self.quarantined() {
            // A replay only reads the stored response, so a quarantined
            // daemon still answers it (owner decision 2026-10-08); anything
            // that would write is refused.
            if self.idempotency == Idempotency::Enforced
                && let IdempotencyCheck::Replay(record) = self
                    .store
                    .read(|tx| rikuri_ledger::check(tx, key, command, &hash))?
            {
                self.store.read(|tx| asked.replays(tx, &record))?;
                return Ok(Applied {
                    result: record.response,
                    replayed: true,
                });
            }
            return Err(quarantine(&reason));
        }
        // What the command has done at each crash point, read from facts
        // when the point is reached, so a point that moves sees different
        // progress (crash::Progress, W1 placement): the store says whether
        // its transaction is open, SQLite's change count whether anything
        // was written, the ledger's newest sequence number whether an event
        // was appended, and `recorded` is the result of writing the
        // idempotency record.
        let at = |point: CrashPoint, progress: Progress| {
            let progress = Progress {
                transaction_open: self.store.in_transaction(),
                ..progress
            };
            self.crash.at(point, command, progress)
        };
        at(CrashPoint::BeforeTransaction, Progress::default())?;
        let (applied, done) = self.store.write(|tx| {
            let newest_event = || -> Result<Option<u64>, Fail> {
                Ok(rikuri_ledger::tail(tx, 1)?.last().map(|e| e.seq))
            };
            let changes_at_start = tx.total_changes();
            let newest_at_start = newest_event()?;
            let records_at_start = rikuri_ledger::record_mark(tx)?;
            // E1 M1: what the transaction has written so far, as three
            // marks (row changes, newest event, newest idempotency record).
            // A seal refuses the command if any mark moved since the
            // window it guards was closed.
            let window = || -> Result<Window, Fail> {
                Ok(Window {
                    changes: tx.total_changes(),
                    newest_event: newest_event()?,
                    newest_record: rikuri_ledger::record_mark(tx)?,
                })
            };
            let at_start = Window {
                changes: changes_at_start,
                newest_event: newest_at_start,
                newest_record: records_at_start,
            };
            let facts = |recorded: bool| -> Result<Progress, Fail> {
                Ok(Progress {
                    state_written: tx.total_changes() > changes_at_start,
                    events_appended: newest_event()? > newest_at_start,
                    idempotency_recorded: recorded,
                    ..Progress::default()
                })
            };
            if self.idempotency == Idempotency::Enforced {
                match rikuri_ledger::check(tx, key, command, &hash)? {
                    IdempotencyCheck::Fresh => {}
                    IdempotencyCheck::Replay(record) => {
                        #[cfg(test)]
                        plant::run(plant::Place::Replay, tx);
                        asked.replays(tx, &record)?;
                        let replay = Applied {
                            result: record.response,
                            replayed: true,
                        };
                        let done = facts(false)?;
                        // A replay returns before the candidate check, so
                        // it must write nothing at all.
                        seal(&at_start, &window()?, "a replay")?;
                        return Ok((replay, done));
                    }
                    IdempotencyCheck::Conflict(record) => {
                        return Err(idempotency_conflict(&record));
                    }
                }
            }
            let now = self.store.now();
            let before = asked.before(tx)?;
            let planned = plan(tx, now)?;
            #[cfg(test)]
            let planned = plant::altered(tx, planned);
            at(CrashPoint::AfterStateWrite, facts(false)?)?;
            let mut primary = None;
            for event in &planned.events {
                let stored = rikuri_ledger::append(tx, event, now)?;
                primary.get_or_insert(stored.event_id);
            }
            let recorded = if self.idempotency == Idempotency::Enforced {
                let primary = primary.ok_or_else(|| {
                    Fail::Api(ApiError::new(
                        ErrorCode::Internal,
                        "consequential command produced no event",
                    ))
                })?;
                rikuri_ledger::record(tx, key, command, &hash, primary, &planned.result, now)?;
                true
            } else {
                false
            };
            // Transactional State Evolution's "validate candidate" step
            // (ADR 0005 and its 2026-10-10 clarification): before the commit,
            // what this command wrote must agree with the events it appended,
            // with each written task's history, and with the command's own
            // exact effect (candidate.rs, candidate/spec.rs). Both are
            // read from the transaction (the write list, and the ledger after
            // its newest event at the start), not from the plan, so a write
            // or append the plan does not list is checked too. system.init
            // writes the owner and project, which the task rules do not cover,
            // into an empty store, so it gets the full replay and its own spec;
            // any other command, including a future one, goes through the
            // write-set rules and its spec, which refuse what they do not
            // cover. The idempotency records written are read from the ledger
            // too, by the idempotency mode rather than by the flag above: with
            // it enforced, exactly this command's own record, storing the
            // response it returns; with it off, none. A disagreement refuses
            // this command and leaves the last known-good state authoritative,
            // instead of promoting it and quarantining the daemon afterwards.
            let mut problems = if command == command::SYSTEM_INIT {
                let mut p = health::consistency(tx)?.problems;
                p.extend(crate::candidate::check_init(
                    tx,
                    key.as_str(),
                    newest_at_start,
                )?);
                p
            } else {
                let done = crate::candidate::Done {
                    key: key.as_str(),
                    since: newest_at_start,
                    changes: tx.total_changes() - changes_at_start,
                    recorded: self.idempotency == Idempotency::Enforced,
                };
                match &before {
                    Before::Task => {
                        crate::candidate::check_command(tx, command, key.as_str(), newest_at_start)?
                    }
                    Before::Knowledge(write, before) => crate::candidate::check_knowledge(
                        tx,
                        write,
                        before,
                        &done,
                        &planned.result,
                    )?,
                    Before::Content(content, write, before) => crate::candidate::check_content(
                        tx,
                        content,
                        write,
                        before,
                        &done,
                        &planned.result,
                    )?,
                    Before::Sources(content, write, before) => crate::candidate::check_sources(
                        tx,
                        content,
                        write,
                        before,
                        &done,
                        &planned.result,
                    )?,
                    Before::Projects(write, before) => {
                        crate::candidate::check_projects(tx, write, before, &done, &planned.result)?
                    }
                    Before::Grants(write, before) => {
                        crate::candidate::check_grants(tx, write, before, &done, &planned.result)?
                    }
                    Before::Ideas(content, write, before) => crate::candidate::check_ideas(
                        tx,
                        content,
                        write,
                        before,
                        &done,
                        &planned.result,
                    )?,
                    Before::Artifact(content, save, before) => crate::candidate::check_artifact(
                        tx,
                        content,
                        save,
                        before,
                        &done,
                        &planned.result,
                    )?,
                    Before::Projection(content, keep, before) => {
                        crate::candidate::check_projection(
                            tx,
                            content,
                            keep,
                            before,
                            &done,
                            &planned.result,
                        )?
                    }
                    Before::Import(content, run, before) => crate::candidate::check_import(
                        tx,
                        content,
                        run,
                        before,
                        &done,
                        &planned.result,
                    )?,
                }
            };
            let enforced = self.idempotency == Idempotency::Enforced;
            if enforced {
                problems.extend(crate::candidate::check_recorded(
                    tx,
                    command,
                    key,
                    &hash,
                    newest_at_start,
                )?);
            }
            problems.extend(crate::candidate::check_answer(
                tx,
                command,
                &planned.result,
                newest_at_start,
            )?);
            problems.extend(crate::candidate::check_record_written(
                tx,
                enforced.then_some((key, &planned.result)),
                records_at_start,
            )?);
            if let Some(first) = problems.first() {
                return Err(Fail::Api(ApiError::new(
                    ErrorCode::Internal,
                    format!(
                        "candidate refused before promotion ({} disagreement(s) with history): {}",
                        problems.len(),
                        brief(first)
                    ),
                )));
            }
            // The check's window closes here: nothing may be written,
            // appended or recorded between now and the commit.
            let checked = window()?;
            let applied = Applied {
                result: planned.result,
                replayed: false,
            };
            #[cfg(test)]
            plant::run(plant::Place::AfterCheck, tx);
            let done = facts(recorded)?;
            seal(&checked, &window()?, "the candidate check")?;
            Ok((applied, done))
        })?;
        let done = Progress {
            committed: true,
            ..done
        };
        at(CrashPoint::AfterCommit, done)?;
        let forgot = match asked {
            Asked::Content(_, content::Write::Forget { unit }) => {
                self.search.forget(*unit);
                true
            }
            Asked::Knowledge(Write::Forget(_)) => {
                self.search.forget_all();
                true
            }
            _ => false,
        };
        if forgot {
            self.purge_content();
            self.tell_backups();
        }
        at(CrashPoint::BeforeResponse, done)?;
        Ok(applied)
    }

    fn event_id(&self) -> Result<EventId, Fail> {
        EventId::generate(self.ids.as_ref()).map_err(id_failure)
    }

    fn new_event(
        &self,
        event_type: &str,
        actor: ActorId,
        key: &IdempotencyKey,
    ) -> Result<NewEvent, Fail> {
        Ok(NewEvent {
            event_id: self.event_id()?,
            event_type: EventType::new(event_type)?,
            status: EventStatus::Succeeded,
            risk: RiskClass::NovelModification,
            actor_id: actor,
            project_id: None,
            task_id: None,
            run_id: None,
            subject_ids: vec![],
            input_refs: vec![],
            result_refs: vec![],
            security_decision_id: None,
            cost_record_id: None,
            idempotency_key: Some(key.clone()),
            caused_by: None,
            metadata: Map::new(),
        })
    }

    fn plan_init(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
    ) -> Result<Planned, Fail> {
        if owner(tx)?.is_some() {
            return Err(ApiError::new(ErrorCode::InvalidState, "already initialized").into());
        }
        let ids = self.ids.as_ref();
        let owner = Owner {
            id: ActorId::generate(ids).map_err(id_failure)?,
            project_id: ProjectId::generate(ids).map_err(id_failure)?,
            initialized_at: now,
        };
        let project = Project {
            id: owner.project_id,
            name: "Inbox".into(),
            trust: ProjectTrust::default(),
            intent: ExecutionIntent::default(),
        };
        SqliteRepository::<Owner>::new().insert(tx, &owner, now)?;
        SqliteRepository::<Project>::new().insert(tx, &project, now)?;
        let mut e = self.new_event("system.initialized", owner.id, key)?;
        e.project_id = Some(project.id);
        e.subject_ids = vec![owner.id.into(), project.id.into()];
        e.result_refs = e.subject_ids.clone();
        Ok(Planned {
            result: json!({"actor_id": owner.id, "project_id": project.id, "event_id": e.event_id}),
            events: vec![e],
        })
    }

    fn plan_create(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        p: &TaskCreate,
    ) -> Result<Planned, Fail> {
        let owner = owner(tx)?.ok_or_else(not_initialized)?;
        let title = p.title.trim();
        if title.is_empty()
            || title.chars().count() > MAX_TITLE_CHARS
            || title.chars().any(char::is_control)
        {
            return Err(invalid(format!(
                "title must be 1–{MAX_TITLE_CHARS} characters without control characters"
            ))
            .into());
        }
        let ids = self.ids.as_ref();
        let task = Task {
            id: TaskId::generate(ids).map_err(id_failure)?,
            project_id: owner.project_id,
            title: title.to_owned(),
            privacy_class: p.privacy_class.unwrap_or(PrivacyClass::Normal),
            deletion_unit_id: DeletionUnitId::generate(ids).map_err(id_failure)?,
            status: TaskStatus::Created,
            steps_completed: 0,
            runs: 0,
            current_run: None,
            last_run: None,
        };
        let stored = SqliteRepository::<Task>::new().insert(tx, &task, now)?;
        let mut e = self.new_event("task.created", owner.id, key)?;
        e.project_id = Some(owner.project_id);
        e.task_id = Some(task.id);
        e.subject_ids = vec![task.id.into()];
        e.result_refs = vec![task.id.into()];
        Ok(Planned {
            result: json!({"task_id": task.id, "version": stored.version, "event_id": e.event_id}),
            events: vec![e],
        })
    }

    fn plan_start(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        p: &TaskStart,
    ) -> Result<Planned, Fail> {
        let owner = owner(tx)?.ok_or_else(not_initialized)?;
        let mut task = load_task(tx, p.task_id, p.expected_version)?;
        if task.status == TaskStatus::Running {
            return Err(ApiError::new(
                ErrorCode::InvalidState,
                "the task already has a running run",
            )
            .with_details(json!({"run_id": task.current_run}))
            .into());
        }
        let mut e = self.new_event("run.started", owner.id, key)?;
        let run = Run {
            id: RunId::generate(self.ids.as_ref()).map_err(id_failure)?,
            task_id: task.id,
            attempt: task.runs + 1,
            status: RunStatus::Running,
            steps: 0,
            outcome: None,
            verification: None,
            started_event_id: e.event_id,
            completion_event_id: None,
            verification_event_id: None,
        };
        SqliteRepository::<Run>::new().insert(tx, &run, now)?;
        task.status = TaskStatus::Running;
        task.runs += 1;
        task.current_run = Some(run.id);
        task.last_run = Some(run.id);
        let stored = SqliteRepository::<Task>::new().update(tx, &task, p.expected_version, now)?;
        e.project_id = Some(task.project_id);
        e.task_id = Some(task.id);
        e.run_id = Some(run.id);
        e.subject_ids = vec![task.id.into(), run.id.into()];
        e.result_refs = vec![run.id.into()];
        e.metadata.insert("attempt".into(), json!(run.attempt));
        Ok(Planned {
            result: json!({"task_id": task.id, "run_id": run.id, "version": stored.version, "event_id": e.event_id}),
            events: vec![e],
        })
    }

    fn plan_step(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        p: &TaskStep,
    ) -> Result<Planned, Fail> {
        let owner = owner(tx)?.ok_or_else(not_initialized)?;
        let mut task = load_task(tx, p.task_id, p.expected_version)?;
        let mut run = running_run(tx, &task, p.run_id)?;
        run.steps += 1;
        task.steps_completed += 1;
        SqliteRepository::<Run>::new().update(
            tx,
            &run,
            current_version::<Run>(tx, run.id)?,
            now,
        )?;
        let stored = SqliteRepository::<Task>::new().update(tx, &task, p.expected_version, now)?;
        let mut e = self.new_event("task.stepped", owner.id, key)?;
        e.project_id = Some(task.project_id);
        e.task_id = Some(task.id);
        e.run_id = Some(run.id);
        e.subject_ids = vec![task.id.into(), run.id.into()];
        e.metadata
            .insert("steps_completed".into(), json!(task.steps_completed));
        Ok(Planned {
            result: json!({
                "task_id": task.id, "run_id": run.id,
                "steps_completed": task.steps_completed, "version": stored.version,
                "event_id": e.event_id
            }),
            events: vec![e],
        })
    }

    fn plan_complete(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        p: &TaskComplete,
    ) -> Result<Planned, Fail> {
        let owner = owner(tx)?.ok_or_else(not_initialized)?;
        let mut task = load_task(tx, p.task_id, p.expected_version)?;
        let mut run = running_run(tx, &task, p.run_id)?;
        let mut completed = self.new_event("run.completed", owner.id, key)?;
        let mut verified = self.new_event("run.verified", owner.id, key)?;
        run.status = RunStatus::Completed;
        run.outcome = Some(p.outcome);
        run.verification = Some(p.verification);
        run.completion_event_id = Some(completed.event_id);
        run.verification_event_id = Some(verified.event_id);
        task.status = TaskStatus::Completed;
        task.current_run = None;
        SqliteRepository::<Run>::new().update(
            tx,
            &run,
            current_version::<Run>(tx, run.id)?,
            now,
        )?;
        let stored = SqliteRepository::<Task>::new().update(tx, &task, p.expected_version, now)?;
        for e in [&mut completed, &mut verified] {
            e.project_id = Some(task.project_id);
            e.task_id = Some(task.id);
            e.run_id = Some(run.id);
            e.subject_ids = vec![task.id.into(), run.id.into()];
        }
        completed.result_refs = vec![run.id.into()];
        completed
            .metadata
            .insert("outcome".into(), json!(p.outcome));
        verified.caused_by = Some(completed.event_id);
        verified
            .metadata
            .insert("verification".into(), json!(p.verification));
        Ok(Planned {
            result: json!({
                "task_id": task.id, "run_id": run.id,
                "outcome": p.outcome, "verification": p.verification,
                "version": stored.version,
                "event_ids": [completed.event_id, verified.event_id]
            }),
            events: vec![completed, verified],
        })
    }

    fn state(&self, tx: &Tx<'_>) -> Result<Value, Fail> {
        let owner = owner(tx)?;
        let project = match &owner {
            Some(o) => SqliteRepository::<Project>::new().get(tx, o.project_id)?,
            None => None,
        };
        let runs = SqliteRepository::<Run>::new();
        let mut tasks = vec![];
        // one more than shown, to say whether the list is complete
        let mut listed = SqliteRepository::<Task>::new().list(tx, MAX_SHOWN_TASKS + 1)?;
        let tasks_truncated = listed.len() > MAX_SHOWN_TASKS as usize;
        listed.truncate(MAX_SHOWN_TASKS as usize);
        for t in listed {
            let last_run = match t.value.last_run {
                Some(r) => runs.get(tx, r)?.map(|v| v.value),
                None => None,
            };
            tasks.push(json!({
                "task_id": t.value.id, "title": t.value.title,
                "privacy_class": t.value.privacy_class, "status": t.value.status,
                "steps_completed": t.value.steps_completed, "runs": t.value.runs,
                "current_run": t.value.current_run, "version": t.version,
                "last_run": last_run
            }));
        }
        Ok(json!({
            "initialized": owner.is_some(),
            "owner": owner.map(|o| json!({"actor_id": o.id, "project_id": o.project_id})),
            "project": project.map(|p| json!({
                "project_id": p.value.id, "name": p.value.name,
                "trust": p.value.trust, "intent": p.value.intent
            })),
            "tasks": tasks,
            "tasks_truncated": tasks_truncated,
            // through the transaction: `Store` methods called inside one of
            // its own transactions are refused (they would deadlock)
            "schema": {
                "storage": tx.schema_version("storage")?,
                "ledger": tx.schema_version("ledger")?,
                "knowledge": tx.schema_version("knowledge")?,
                "content": tx.schema_version("content")?,
                "sources": tx.schema_version("sources")?,
                "imports": tx.schema_version("imports")?,
                "backup": tx.schema_version("backup")?,
            }
        }))
    }

    /// Replays the ledger and compares it with current state. Updates the
    /// `ledger_consistency`, `content` and `backup` health components and returns the
    /// report.
    pub fn check_consistency(&self) -> ConsistencyReport {
        let now = self.store.now();
        let (report, content, backups) = self
            .store
            .read(|tx| {
                Ok((
                    health::consistency(tx)?,
                    self.content.check(tx),
                    self.check_backups(tx),
                ))
            })
            .unwrap_or_else(|e: StorageError| {
                let why = e.to_string();
                let content = content::Checked::critical(format!("not checked: {why}"), 0);
                let backups = Err(format!("not checked: {why}"));
                (ConsistencyReport::failed(why), content, backups)
            });
        self.content.record(now, content);
        self.record_backups(now, backups);
        if let Ok(mut c) = self.consistency.lock() {
            c.record(
                now,
                report.problems.is_empty(),
                report.problems.first().cloned(),
                report.events,
            );
        }
        if let Some(first) = report.problems.first()
            && let Ok(mut q) = self.quarantine.lock()
            && q.is_none()
        {
            *q = Some(first.clone());
        }
        report
    }

    /// Why writes are refused, if the daemon is quarantined. A poisoned lock
    /// counts as quarantined: refusing writes is the safe answer.
    pub fn quarantined(&self) -> Option<String> {
        match self.quarantine.lock() {
            Ok(q) => q.clone(),
            Err(_) => Some("the quarantine lock is poisoned".into()),
        }
    }

    fn health(&self) -> Value {
        self.check_consistency();
        let content = self.content.health();
        let store = ComponentHealth::from_store("store", &self.store.health());
        let consistency = self
            .consistency
            .lock()
            .map(|c| c.clone())
            .unwrap_or_else(|_| ComponentHealth::new("ledger_consistency"));
        let build = ComponentHealth::build(
            cfg!(feature = "crash-injection"),
            self.crash.is_armed(),
            self.idempotency == Idempotency::Enforced,
            self.store.now(),
        );
        let mut components = vec![
            store,
            consistency,
            content,
            self.search.health(),
            self.projection.health(),
            self.backup_health(),
            build,
        ];
        let quarantine = self.quarantined();
        if let Some(reason) = &quarantine {
            // Critical while writes are refused, even if the cause has since
            // cleared: health is never green while the daemon is read-only.
            components.push(ComponentHealth::quarantined(
                &brief(reason),
                self.store.now(),
            ));
        }
        let mut report = health::report(&components);
        if let (Some(reason), Some(obj)) = (quarantine, report.as_object_mut()) {
            obj.insert("quarantined".into(), json!(brief(&reason)));
        }
        report
    }

    /// The store, for tests that inspect state directly.
    pub fn store(&self) -> &Store {
        &self.store
    }
}

fn read_only(result: Value) -> Applied {
    Applied {
        result,
        replayed: false,
    }
}

fn quarantine(reason: &str) -> Fail {
    Fail::Api(ApiError::new(
        ErrorCode::Quarantined,
        format!(
            "writes are refused (quarantine) because the ledger-consistency check \
             failed: {}; repair the store, then restart rikurid",
            brief(reason)
        ),
    ))
}

fn invalid(message: String) -> ApiError {
    ApiError::new(ErrorCode::InvalidRequest, message)
}

fn not_initialized() -> Fail {
    ApiError::new(ErrorCode::NotInitialized, "run `rikuri init` first").into()
}

fn id_failure(e: rikuri_domain::IdError) -> Fail {
    ApiError::new(ErrorCode::Internal, format!("could not issue an ID: {e}")).into()
}

fn truncate(s: &str) -> String {
    s.chars().take(64).collect()
}

fn params<T: DeserializeOwned>(req: &Request) -> Result<T, Fail> {
    if !req.params.is_object() {
        return Err(invalid("params must be a JSON object".into()).into());
    }
    serde_json::from_value(req.params.clone()).map_err(|e| {
        invalid(format!(
            "invalid params for {}: {}",
            truncate(&req.command),
            bounded(&e.to_string())
        ))
        .into()
    })
}

/// Kernel-written text (a consistency problem) shown in full up to 300
/// bytes, escaped like `bounded`, which is sized for echoed client input.
fn brief(s: &str) -> String {
    const SHOWN: usize = 300;
    let mut out = String::new();
    for c in s.escape_debug() {
        if out.len() + c.len_utf8() > SHOWN {
            out.push_str(&format!("… ({} bytes)", s.len()));
            return out;
        }
        out.push(c);
    }
    out
}

/// Refuses a client idempotency key on a command that takes none, rather
/// than silently ignoring it.
fn no_client_key(req: &Request, why: &str) -> Result<(), Fail> {
    match req.idempotency_key {
        Some(_) => Err(invalid(format!(
            "{} takes no idempotency_key: it {why}",
            truncate(&req.command)
        ))
        .into()),
        None => Ok(()),
    }
}

fn key(text: &str) -> Result<IdempotencyKey, Fail> {
    IdempotencyKey::new(text).map_err(|e| invalid(e.to_string()).into())
}

fn client_key(req: &Request) -> Result<IdempotencyKey, Fail> {
    match req.idempotency_key.as_deref() {
        Some(k) => key(k),
        None => Err(invalid(format!(
            "{} changes state and needs an idempotency_key; reuse the same key to retry safely",
            truncate(&req.command)
        ))
        .into()),
    }
}

fn owner(tx: &Tx<'_>) -> Result<Option<Owner>, Fail> {
    Ok(SqliteRepository::<Owner>::new()
        .list(tx, 1)?
        .into_iter()
        .next()
        .map(|v| v.value))
}

fn current_version<T: rikuri_storage::Entity>(tx: &Tx<'_>, id: T::Id) -> Result<u64, Fail> {
    Ok(SqliteRepository::<T>::new()
        .get(tx, id)?
        .ok_or_else(|| {
            Fail::Api(ApiError::new(
                ErrorCode::NotFound,
                format!("{} {id} not found", T::KIND),
            ))
        })?
        .version)
}

/// Loads a task the caller expects at `expected` version.
fn load_task(tx: &Tx<'_>, id: TaskId, expected: u64) -> Result<Task, Fail> {
    let stored = SqliteRepository::<Task>::new()
        .get(tx, id)?
        .ok_or_else(|| {
            ApiError::new(ErrorCode::NotFound, format!("task {id} not found"))
                .with_details(json!({"id": id}))
        })?;
    if stored.version != expected {
        return Err(storage_error(StorageError::VersionConflict {
            kind: "task",
            id: id.to_string(),
            expected,
            actual: stored.version,
        })
        .into());
    }
    Ok(stored.value)
}

/// The task's current running run, which must be `run_id`.
fn running_run(tx: &Tx<'_>, task: &Task, run_id: RunId) -> Result<Run, Fail> {
    let run = SqliteRepository::<Run>::new()
        .get(tx, run_id)?
        .ok_or_else(|| {
            ApiError::new(ErrorCode::NotFound, format!("run {run_id} not found"))
                .with_details(json!({"id": run_id}))
        })?
        .value;
    if run.task_id != task.id {
        return Err(ApiError::new(
            ErrorCode::InvalidState,
            format!("run {run_id} belongs to another task"),
        )
        .with_details(json!({"run_id": run_id, "task_id": run.task_id}))
        .into());
    }
    if task.current_run != Some(run_id) || run.status != RunStatus::Running {
        return Err(ApiError::new(
            ErrorCode::InvalidState,
            format!("run {run_id} is not the task's running run"),
        )
        .with_details(json!({"current_run": task.current_run}))
        .into());
    }
    Ok(run)
}

/// Test-only seam: plants a defect in a command. For E1 M1, a write at the
/// two places the candidate check does not see (a replay answered from a
/// stored record, and after the check). For S01.14, a plan that carries out
/// something other than the request, or changes what it planned. Compiled
/// only into this crate's unit tests.
#[cfg(test)]
pub(crate) mod plant {
    use std::cell::RefCell;

    use rikuri_storage::Tx;

    use super::{Planned, Write};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Place {
        Replay,
        AfterCheck,
    }

    type Planted = Box<dyn Fn(&Tx<'_>)>;

    type Change = Box<dyn Fn(&mut rikuri_sources::ImportRequest)>;
    type KeepChange = Box<dyn Fn(&mut super::projection::Keep)>;

    type Alteration = Box<dyn Fn(&Tx<'_>, &mut Planned)>;

    thread_local! {
        static PLANTED: RefCell<Option<(Place, Planted)>> = const { RefCell::new(None) };
        static SWAPPED: RefCell<Option<Write>> = const { RefCell::new(None) };
        static SWAPPED_CONTENT: RefCell<Option<super::content::Write>> =
            const { RefCell::new(None) };
        static SWAPPED_SOURCES: RefCell<Option<super::sources::Write>> =
            const { RefCell::new(None) };
        static SWAPPED_PROJECTS: RefCell<Option<super::projects::Write>> =
            const { RefCell::new(None) };
        static SWAPPED_GRANTS: RefCell<Option<super::grants::Write>> =
            const { RefCell::new(None) };
        static SWAPPED_IDEAS: RefCell<Option<super::ideas::Write>> =
            const { RefCell::new(None) };
        static SWAPPED_ARTIFACT: RefCell<Option<super::artifacts::Save<'static>>> =
            const { RefCell::new(None) };
        static CHANGED_PROJECTION: RefCell<Option<KeepChange>> = const { RefCell::new(None) };
        static CHANGED_IMPORT: RefCell<Option<Change>> = const { RefCell::new(None) };
        static ALTERED: RefCell<Option<Alteration>> = const { RefCell::new(None) };
    }

    /// The next knowledge plans carry out `w`, whatever was asked.
    pub(crate) fn swap(w: Write) {
        SWAPPED.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped() -> Option<Write> {
        SWAPPED.with(|s| s.borrow().clone())
    }

    /// The next content plans carry out `w`, whatever was asked.
    pub(crate) fn swap_content(w: super::content::Write) {
        SWAPPED_CONTENT.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped_content() -> Option<super::content::Write> {
        SWAPPED_CONTENT.with(|s| s.borrow().clone())
    }

    /// The next source plans carry out `w`, whatever was asked.
    pub(crate) fn swap_sources(w: super::sources::Write) {
        SWAPPED_SOURCES.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped_sources() -> Option<super::sources::Write> {
        SWAPPED_SOURCES.with(|s| s.borrow().clone())
    }

    /// The next registry plans carry out `w`, whatever was asked.
    pub(crate) fn swap_projects(w: super::projects::Write) {
        SWAPPED_PROJECTS.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped_projects() -> Option<super::projects::Write> {
        SWAPPED_PROJECTS.with(|s| s.borrow().clone())
    }

    /// The next grant plans carry out `w`, whatever was asked.
    pub(crate) fn swap_grants(w: super::grants::Write) {
        SWAPPED_GRANTS.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped_grants() -> Option<super::grants::Write> {
        SWAPPED_GRANTS.with(|s| s.borrow().clone())
    }

    /// The next idea plans carry out `w`, whatever was asked.
    pub(crate) fn swap_ideas(w: super::ideas::Write) {
        SWAPPED_IDEAS.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped_ideas() -> Option<super::ideas::Write> {
        SWAPPED_IDEAS.with(|s| s.borrow().clone())
    }

    /// The next artifact plans carry out `w`, whatever was asked.
    pub(crate) fn swap_artifact(w: super::artifacts::Save<'static>) {
        SWAPPED_ARTIFACT.with(|s| *s.borrow_mut() = Some(w));
    }

    pub(crate) fn swapped_artifact() -> Option<super::artifacts::Save<'static>> {
        SWAPPED_ARTIFACT.with(|s| s.borrow().clone())
    }

    /// The next kept edits are kept changed by `f`.
    pub(crate) fn change_projection(f: impl Fn(&mut super::projection::Keep) + 'static) {
        CHANGED_PROJECTION.with(|c| *c.borrow_mut() = Some(Box::new(f)));
    }

    pub(crate) fn changed_projection(w: &super::projection::Keep) -> super::projection::Keep {
        let mut w = w.clone();
        CHANGED_PROJECTION.with(|c| {
            if let Some(f) = c.borrow().as_ref() {
                f(&mut w);
            }
        });
        w
    }

    /// The next import plans carry out a request changed by `f`.
    pub(crate) fn change_import(f: impl Fn(&mut rikuri_sources::ImportRequest) + 'static) {
        CHANGED_IMPORT.with(|c| *c.borrow_mut() = Some(Box::new(f)));
    }

    pub(crate) fn changed_import(
        mut request: rikuri_sources::ImportRequest,
    ) -> rikuri_sources::ImportRequest {
        CHANGED_IMPORT.with(|c| {
            if let Some(f) = c.borrow().as_ref() {
                f(&mut request);
            }
        });
        request
    }

    /// The next plans are changed by `f` before their events are appended.
    pub(crate) fn alter(f: impl Fn(&Tx<'_>, &mut Planned) + 'static) {
        ALTERED.with(|a| *a.borrow_mut() = Some(Box::new(f)));
    }

    pub(crate) fn altered(tx: &Tx<'_>, mut planned: Planned) -> Planned {
        ALTERED.with(|a| {
            if let Some(f) = a.borrow().as_ref() {
                f(tx, &mut planned);
            }
        });
        planned
    }

    pub(crate) fn set(place: Place, f: impl Fn(&Tx<'_>) + 'static) {
        PLANTED.with(|p| *p.borrow_mut() = Some((place, Box::new(f))));
    }

    pub(crate) fn clear() {
        PLANTED.with(|p| *p.borrow_mut() = None);
        SWAPPED.with(|s| *s.borrow_mut() = None);
        SWAPPED_CONTENT.with(|s| *s.borrow_mut() = None);
        SWAPPED_SOURCES.with(|s| *s.borrow_mut() = None);
        SWAPPED_PROJECTS.with(|s| *s.borrow_mut() = None);
        SWAPPED_GRANTS.with(|s| *s.borrow_mut() = None);
        SWAPPED_IDEAS.with(|s| *s.borrow_mut() = None);
        SWAPPED_ARTIFACT.with(|s| *s.borrow_mut() = None);
        CHANGED_PROJECTION.with(|s| *s.borrow_mut() = None);
        CHANGED_IMPORT.with(|c| *c.borrow_mut() = None);
        ALTERED.with(|a| *a.borrow_mut() = None);
    }

    pub(crate) fn run(place: Place, tx: &Tx<'_>) {
        PLANTED.with(|p| {
            if let Some((at, f)) = p.borrow().as_ref()
                && *at == place
            {
                f(tx);
            }
        });
    }
}

#[cfg(test)]
mod artifacts_check_tests;
#[cfg(test)]
mod content_check_tests;
#[cfg(test)]
mod grants_check_tests;
#[cfg(test)]
mod ideas_check_tests;
#[cfg(test)]
mod imports_check_tests;
#[cfg(test)]
mod knowledge_check_tests;
#[cfg(test)]
mod projection_check_tests;
#[cfg(test)]
mod projects_check_tests;
#[cfg(test)]
mod sources_check_tests;

#[cfg(test)]
mod window_tests {
    //! E1 M1 (owned debt, Stage 00 record): a write, an event append or an
    //! idempotency record made after the candidate check, or anything
    //! written while answering a replay, is refused before the commit.
    //! Each test plants one such write through `plant`, then checks the
    //! command is refused, nothing it did is promoted and the daemon is not
    //! quarantined, and that the same command succeeds once the plant is
    //! gone.

    use rikuri_api::{ErrorCode, Request, Response, command};
    use rikuri_domain::{Clock, EventId, RiskClass, SystemClock, SystemIdSource};
    use rikuri_ledger::{EventStatus, EventType, IdempotencyKey, NewEvent};
    use rikuri_storage::Tx;
    use serde_json::{Map, Value, json};

    use super::plant::{self, Place};
    use super::{Idempotency, Kernel, KernelConfig};
    use crate::crash::NoCrash;

    fn open(home: &std::path::Path) -> Kernel {
        Kernel::open(
            home,
            KernelConfig {
                ids: Box::new(SystemIdSource::new()),
                clock: Box::new(SystemClock),
                crash: Box::new(NoCrash),
                idempotency: Idempotency::Enforced,
            },
        )
        .expect("kernel opens")
    }

    fn ok(r: Response) -> Value {
        assert!(r.error.is_none(), "refused: {r:?}");
        r.result.unwrap_or(Value::Null)
    }

    /// Everything a planted write could change: every object row, the
    /// ledger and the idempotency table.
    fn snapshot(k: &Kernel) -> Value {
        k.store()
            .read(|tx| -> Result<Value, rikuri_storage::StorageError> {
                let rows = |sql: &str| -> Result<Vec<String>, rikuri_storage::StorageError> {
                    let mut st = tx.prepare(sql).map_err(rikuri_storage::StorageError::from)?;
                    let out = st
                        .query_map([], |r| r.get::<_, String>(0))
                        .map_err(rikuri_storage::StorageError::from)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(rikuri_storage::StorageError::from)?;
                    Ok(out)
                };
                Ok(json!({
                    "objects": rows("SELECT id || version || privacy_class || body FROM objects ORDER BY id")?,
                    "events": rows("SELECT CAST(seq AS TEXT) || event_id FROM events ORDER BY seq")?,
                    "records": rows("SELECT idempotency_key || response FROM idempotency ORDER BY rowid")?,
                }))
            })
            .expect("snapshot reads")
    }

    /// The M1 example: a defect that downgrades a `local_only` task.
    fn downgrade_task(tx: &Tx<'_>) {
        tx.execute(
            "UPDATE objects SET privacy_class = 'normal', \
                    body = json_set(body, '$.privacy_class', 'normal') \
              WHERE kind = 'task'",
            [],
        )
        .expect("planted object write");
    }

    fn append_event(tx: &Tx<'_>) {
        let ids = SystemIdSource::new();
        let actor = rikuri_ledger::tail(tx, 1).expect("tail")[0].actor_id;
        let e = NewEvent {
            event_id: EventId::generate(&ids).expect("id"),
            event_type: EventType::new("task.planted").expect("type"),
            status: EventStatus::Succeeded,
            risk: RiskClass::NovelModification,
            actor_id: actor,
            project_id: None,
            task_id: None,
            run_id: None,
            subject_ids: vec![],
            input_refs: vec![],
            result_refs: vec![],
            security_decision_id: None,
            cost_record_id: None,
            idempotency_key: Some(IdempotencyKey::new("planted-key-00002").expect("key")),
            caused_by: None,
            metadata: Map::new(),
        };
        rikuri_ledger::append(tx, &e, SystemClock.now()).expect("planted append");
    }

    fn record_key(tx: &Tx<'_>) {
        let last = rikuri_ledger::tail(tx, 1).expect("tail")[0].event_id;
        rikuri_ledger::record(
            tx,
            &IdempotencyKey::new("planted-key-00001").expect("key"),
            command::TASK_CREATE,
            "planted-hash",
            last,
            &json!({"planted": true}),
            SystemClock.now(),
        )
        .expect("planted record");
    }

    /// A planted defect: one write made through the seam.
    type Plant = fn(&Tx<'_>);

    const PLANTS: [(&str, Plant); 3] = [
        ("object write", downgrade_task),
        ("event append", append_event),
        ("idempotency record", record_key),
    ];

    /// init and one `local_only` task, so every plant has something to hit.
    fn seeded(home: &std::path::Path) -> (Kernel, Value) {
        let k = open(home);
        ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
        let create = Request::new(
            command::TASK_CREATE,
            json!({"title": "t", "privacy_class": "local_only"}),
        )
        .with_idempotency_key("key-create-0001");
        let t = ok(k.handle(&create));
        (k, t)
    }

    /// Why the planted command was not refused cleanly, if it was not.
    fn refusal_problem(k: &Kernel, r: &Response, before: &Value) -> Option<String> {
        let Some(e) = r.error.as_ref() else {
            return Some(format!("not refused: {r:?}"));
        };
        if e.code != ErrorCode::Internal || !e.message.contains("outside the candidate check") {
            return Some(format!("wrong refusal: {e:?}"));
        }
        if &snapshot(k) != before {
            return Some("something was promoted".into());
        }
        k.quarantined().map(|q| format!("quarantined: {q}"))
    }

    /// Runs every plant (none stops the others), then reports them all.
    fn each_plant(mut case: impl FnMut(&str, Plant) -> Option<String>) {
        let problems: Vec<String> = PLANTS
            .iter()
            .filter_map(|&(what, f)| case(what, f).map(|p| format!("{what}: {p}")))
            .collect();
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn a_write_after_the_check_is_refused() {
        each_plant(|_, f| {
            let dir = tempfile::tempdir().expect("tempdir");
            let (k, t) = seeded(&dir.path().join("home"));
            let start = Request::new(
                command::TASK_START,
                json!({"task_id": t["task_id"], "expected_version": t["version"]}),
            )
            .with_idempotency_key("key-start-00001");
            let before = snapshot(&k);
            plant::set(Place::AfterCheck, f);
            let r = k.handle(&start);
            plant::clear();
            if let Some(p) = refusal_problem(&k, &r, &before) {
                return Some(p);
            }
            let retried = k.handle(&start);
            retried
                .error
                .map(|e| format!("honest retry refused: {e:?}"))
        });
    }

    #[test]
    fn a_write_while_answering_a_replay_is_refused() {
        each_plant(|_, f| {
            let dir = tempfile::tempdir().expect("tempdir");
            let (k, _) = seeded(&dir.path().join("home"));
            let create = Request::new(
                command::TASK_CREATE,
                json!({"title": "t", "privacy_class": "local_only"}),
            )
            .with_idempotency_key("key-create-0001");
            let before = snapshot(&k);
            plant::set(Place::Replay, f);
            let r = k.handle(&create);
            plant::clear();
            if let Some(p) = refusal_problem(&k, &r, &before) {
                return Some(p);
            }
            let again = k.handle(&create);
            if !again.replayed || again.error.is_some() {
                return Some(format!("honest replay failed: {again:?}"));
            }
            (snapshot(&k) != before).then(|| "honest replay changed state".into())
        });
    }

    /// The seal itself never refuses an honest command: a full lifecycle
    /// and a replay of each step pass with no plant.
    #[test]
    fn no_plant_no_refusal() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (k, t) = seeded(&dir.path().join("home"));
        let start = Request::new(
            command::TASK_START,
            json!({"task_id": t["task_id"], "expected_version": t["version"]}),
        )
        .with_idempotency_key("key-start-00001");
        let s = ok(k.handle(&start));
        assert!(k.handle(&start).replayed);
        let done = Request::new(
            command::TASK_COMPLETE,
            json!({"task_id": s["task_id"], "run_id": s["run_id"],
                   "expected_version": s["version"],
                   "outcome": "succeeded", "verification": "passed"}),
        )
        .with_idempotency_key("key-done-000001");
        ok(k.handle(&done));
        assert!(k.handle(&done).replayed);
    }
}
