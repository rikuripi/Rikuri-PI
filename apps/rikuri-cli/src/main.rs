//! `rikuri`: the command-line client of `rikurid` (Stage Plan S00.07).
//!
//! A thin, untrusted client: it builds a request envelope, sends it over the
//! daemon's socket and prints the response envelope as one JSON line. It
//! holds no state and makes no decisions; the daemon validates everything.
//! The exit code is the response's documented exit code (`rikuri-api`):
//! 0 success, 2 usage, 3 request refused, 4 daemon unavailable, 5 daemon
//! failure.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rikuri_api::command;
use rikuri_api::{ApiError, ErrorCode, Request, Response};
use rikuri_domain::{IdSource, SystemIdSource};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(name = "rikuri", version, about = "Rikuri Pi command-line client")]
struct Cli {
    /// Rikuri home directory (default: $RIKURI_HOME, then ~/.local/share/rikuri).
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// Daemon socket (default: HOME/run/rikurid.sock).
    #[arg(long, global = true)]
    socket: Option<PathBuf>,
    /// Print the response indented.
    #[arg(long, global = true)]
    pretty: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create the owner and the default project (once).
    Init,
    /// Sample tasks.
    #[command(subcommand)]
    Task(TaskCommand),
    /// Current state.
    #[command(subcommand)]
    State(StateCommand),
    /// Ledger history.
    #[command(subcommand)]
    Ledger(LedgerCommand),
    /// Daemon and component health.
    #[command(subcommand)]
    System(SystemCommand),
    /// Your knowledge space.
    #[command(subcommand)]
    Space(SpaceCommand),
    /// Concepts: ideas with one label and any number of other names.
    #[command(subcommand)]
    Concept(ConceptCommand),
    /// Claims: statements about concepts.
    #[command(subcommand)]
    Claim(ClaimCommand),
    /// Relations: links between concepts or claims.
    #[command(subcommand)]
    Relation(RelationCommand),
    /// Private texts, stored encrypted.
    #[command(subcommand)]
    Content(ContentCommand),
    /// Send a request envelope read from standard input, unchanged.
    Raw,
}

#[derive(Subcommand)]
enum TaskCommand {
    Create {
        #[arg(long)]
        title: String,
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Start {
        #[arg(long)]
        task: String,
        #[arg(long)]
        expected_version: u64,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Step {
        #[arg(long)]
        task: String,
        #[arg(long)]
        run: String,
        #[arg(long)]
        expected_version: u64,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Complete {
        #[arg(long)]
        task: String,
        #[arg(long)]
        run: String,
        #[arg(long)]
        expected_version: u64,
        #[arg(long)]
        outcome: String,
        #[arg(long)]
        verification: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
}

// The words given on a command line (labels, claim text) can stay in the
// shell's history and show in its process list; `rikuri raw` reads a request
// from standard input instead.

#[derive(Subcommand)]
enum SpaceCommand {
    /// Create your personal space (once).
    Create {
        #[arg(long, default_value = "Personal")]
        name: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Show,
}

#[derive(Subcommand)]
enum ConceptCommand {
    Create {
        #[arg(long)]
        label: String,
        /// A tag such as en or zh-Hant (default: undetermined).
        #[arg(long)]
        language: Option<String>,
        /// Still to be confirmed, with `concept accept`.
        #[arg(long)]
        candidate: bool,
        /// normal, private, local_only or secret (default: normal).
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Confirm a candidate.
    Accept {
        #[arg(long)]
        concept: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Add another name for the same concept.
    Alias {
        #[arg(long)]
        concept: String,
        #[arg(long)]
        alias: String,
        #[arg(long)]
        language: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Say that FROM is the same idea as INTO. `unmerge` undoes it.
    Merge {
        #[arg(long)]
        from: String,
        #[arg(long)]
        into: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Unmerge {
        #[arg(long)]
        concept: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Show {
        #[arg(long)]
        concept: String,
    },
    /// Find concepts by their exact label or alias.
    Find {
        #[arg(long)]
        text: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    List {
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum ClaimCommand {
    Create {
        #[arg(long)]
        text: String,
        /// fact, hypothesis, definition, result, position or question.
        #[arg(long = "type")]
        claim_type: String,
        /// A concept the claim is about; repeat for more.
        #[arg(long = "about")]
        about: Vec<String>,
        /// Your confidence, 0 to 1000 (1000 is certain).
        #[arg(long)]
        confidence_permille: Option<u16>,
        /// When it starts to hold, in milliseconds since 1970 UTC.
        #[arg(long, allow_negative_numbers = true)]
        valid_from_ms: Option<i64>,
        #[arg(long, allow_negative_numbers = true)]
        valid_to_ms: Option<i64>,
        /// When it was observed (default: now).
        #[arg(long, allow_negative_numbers = true)]
        observed_at_ms: Option<i64>,
        /// Default: the strictest class of the concepts it is about.
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Replace claim OLD with claim NEW. OLD stays readable.
    Supersede {
        #[arg(long)]
        old: String,
        #[arg(long)]
        new: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Show a claim and the claims that contradict it.
    Show {
        #[arg(long)]
        claim: String,
    },
    /// List your claims, or those about one concept.
    List {
        #[arg(long = "about")]
        about: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum RelationCommand {
    Create {
        /// supports, contradicts, qualifies, supersedes (between claims);
        /// instance_of, part_of, broader_than, related_to, uses,
        /// depends_on, applies_to.
        #[arg(long = "type")]
        relation_type: String,
        /// A concept or claim ID.
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        /// 0 to 1000.
        #[arg(long)]
        strength_permille: Option<u16>,
        #[arg(long, allow_negative_numbers = true)]
        valid_from_ms: Option<i64>,
        #[arg(long, allow_negative_numbers = true)]
        valid_to_ms: Option<i64>,
        /// Default: the strictest class of the two ends.
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Accept or reject a relation.
    Review {
        #[arg(long)]
        relation: String,
        /// accept or reject.
        #[arg(long)]
        decision: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Fix a relation's strength or dates. The old one stays, crossed out,
    /// with yours beside it. What you do not mention stays the same.
    Correct {
        #[arg(long)]
        relation: String,
        /// 0 to 1000.
        #[arg(long)]
        strength_permille: Option<u16>,
        #[arg(long, allow_negative_numbers = true)]
        valid_from_ms: Option<i64>,
        #[arg(long, allow_negative_numbers = true)]
        valid_to_ms: Option<i64>,
        /// Remove strength_permille, valid_from or valid_to; repeat for more.
        #[arg(long)]
        clear: Vec<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Show {
        #[arg(long)]
        relation: String,
    },
    /// List the relations of one concept or claim.
    List {
        #[arg(long)]
        of: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum ContentCommand {
    /// Store the text on standard input, exactly as given.
    Put {
        /// normal, private, local_only or secret (default: local_only).
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Show {
        #[arg(long)]
        content: String,
    },
    /// Make a stored text unreadable, for good. This cannot be undone.
    Forget {
        /// The deletion_unit_id that `put` and `show` answer with.
        #[arg(long)]
        unit: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
}

#[derive(Subcommand)]
enum StateCommand {
    Show,
}

#[derive(Subcommand)]
enum LedgerCommand {
    Tail {
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum SystemCommand {
    Health,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let socket = match &cli.socket {
        Some(s) => Ok(s.clone()),
        None => rikuri_home(cli.home.clone()).map(|h| h.join("run").join("rikurid.sock")),
    };
    let response = match (socket, request(&cli.command)) {
        (Ok(socket), Ok(req)) => rikuri_api::client::send(&socket, &req),
        (Err(message), _) | (_, Err(message)) => {
            Response::failure(None, ApiError::new(ErrorCode::InvalidRequest, message))
        }
    };
    let text = if cli.pretty {
        serde_json::to_string_pretty(&response)
    } else {
        serde_json::to_string(&response)
    };
    let mut out = std::io::stdout();
    match text {
        Ok(t) if writeln!(out, "{t}").is_ok() => ExitCode::from(response.exit_code()),
        _ => ExitCode::from(ErrorCode::Internal.exit_code()),
    }
}

fn rikuri_home(flag: Option<PathBuf>) -> Result<PathBuf, String> {
    flag.or_else(|| std::env::var_os("RIKURI_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/rikuri")))
        .ok_or_else(|| "set --home, RIKURI_HOME or HOME".to_owned())
}

/// A key for a consequential command. A generated key is reported on
/// stderr so the owner can retry the same command safely with it.
fn key(given: &Option<String>) -> Result<String, String> {
    if let Some(k) = given {
        return Ok(k.clone());
    }
    let ulid = SystemIdSource::new()
        .next_ulid()
        .map_err(|e| e.to_string())?;
    let k = format!("cli-{ulid}");
    let _ = writeln!(
        std::io::stderr(),
        "rikuri: idempotency key {k} (to retry safely, rerun with --idempotency-key {k})"
    );
    Ok(k)
}

fn request(cmd: &Command) -> Result<Request, String> {
    let plain = |name: &str, params: Value| Ok(Request::new(name, params));
    let keyed = |name: &str, params: Value, k: &Option<String>| -> Result<Request, String> {
        Ok(Request::new(name, params).with_idempotency_key(&key(k)?))
    };
    match cmd {
        Command::Init => plain(command::SYSTEM_INIT, json!({})),
        Command::State(StateCommand::Show) => plain(command::STATE_SHOW, json!({})),
        Command::Ledger(LedgerCommand::Tail { limit }) => {
            plain(command::LEDGER_TAIL, json!({"limit": limit}))
        }
        Command::System(SystemCommand::Health) => plain(command::SYSTEM_HEALTH, json!({})),
        Command::Task(TaskCommand::Create {
            title,
            privacy,
            idempotency_key,
        }) => {
            let mut params = json!({"title": title});
            if let Some(p) = privacy {
                params["privacy_class"] = json!(p);
            }
            keyed(command::TASK_CREATE, params, idempotency_key)
        }
        Command::Task(TaskCommand::Start {
            task,
            expected_version,
            idempotency_key,
        }) => keyed(
            command::TASK_START,
            json!({"task_id": task, "expected_version": expected_version}),
            idempotency_key,
        ),
        Command::Task(TaskCommand::Step {
            task,
            run,
            expected_version,
            idempotency_key,
        }) => keyed(
            command::TASK_STEP,
            json!({"task_id": task, "run_id": run, "expected_version": expected_version}),
            idempotency_key,
        ),
        Command::Task(TaskCommand::Complete {
            task,
            run,
            expected_version,
            outcome,
            verification,
            idempotency_key,
        }) => keyed(
            command::TASK_COMPLETE,
            json!({
                "task_id": task, "run_id": run, "expected_version": expected_version,
                "outcome": outcome, "verification": verification
            }),
            idempotency_key,
        ),
        Command::Space(c) => space(c),
        Command::Concept(c) => concept(c),
        Command::Claim(c) => claim(c),
        Command::Relation(c) => relation(c),
        Command::Content(c) => content(c),
        Command::Raw => {
            let text = stdin("the request")?;
            serde_json::from_str(text.trim())
                .map_err(|e| format!("malformed request envelope: {e}"))
        }
    }
}

fn stdin(what: &str) -> Result<String, String> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|e| format!("cannot read {what} from stdin: {e}"))?;
    Ok(text)
}

/// A write's request. Options not given are left out, so the daemon's own
/// defaults apply.
fn write(name: &str, mut params: Value, k: &Option<String>) -> Result<Request, String> {
    if let Value::Object(m) = &mut params {
        m.retain(|_, v| !v.is_null());
    }
    Ok(Request::new(name, params).with_idempotency_key(&key(k)?))
}

fn space(cmd: &SpaceCommand) -> Result<Request, String> {
    match cmd {
        SpaceCommand::Create {
            name,
            idempotency_key,
        } => write(
            command::SPACE_CREATE,
            json!({"name": name}),
            idempotency_key,
        ),
        SpaceCommand::Show => Ok(Request::new(command::SPACE_SHOW, json!({}))),
    }
}

fn concept(cmd: &ConceptCommand) -> Result<Request, String> {
    match cmd {
        ConceptCommand::Create {
            label,
            language,
            candidate,
            privacy,
            idempotency_key,
        } => write(
            command::CONCEPT_CREATE,
            json!({"label": label, "language": language, "candidate": candidate.then_some(true),
                   "privacy_class": privacy}),
            idempotency_key,
        ),
        ConceptCommand::Accept {
            concept,
            idempotency_key,
        } => write(
            command::CONCEPT_ACCEPT,
            json!({"concept_id": concept}),
            idempotency_key,
        ),
        ConceptCommand::Alias {
            concept,
            alias,
            language,
            idempotency_key,
        } => write(
            command::CONCEPT_ALIAS,
            json!({"concept_id": concept, "alias": alias, "language": language}),
            idempotency_key,
        ),
        ConceptCommand::Merge {
            from,
            into,
            idempotency_key,
        } => write(
            command::CONCEPT_MERGE,
            json!({"from": from, "into": into}),
            idempotency_key,
        ),
        ConceptCommand::Unmerge {
            concept,
            idempotency_key,
        } => write(
            command::CONCEPT_UNMERGE,
            json!({"concept_id": concept}),
            idempotency_key,
        ),
        ConceptCommand::Show { concept } => Ok(Request::new(
            command::CONCEPT_SHOW,
            json!({"concept_id": concept}),
        )),
        ConceptCommand::Find { text, limit } => Ok(Request::new(
            command::CONCEPT_FIND,
            json!({"text": text, "limit": limit}),
        )),
        ConceptCommand::List { limit } => {
            Ok(Request::new(command::CONCEPT_LIST, json!({"limit": limit})))
        }
    }
}

fn claim(cmd: &ClaimCommand) -> Result<Request, String> {
    match cmd {
        ClaimCommand::Create {
            text,
            claim_type,
            about,
            confidence_permille,
            valid_from_ms,
            valid_to_ms,
            observed_at_ms,
            privacy,
            idempotency_key,
        } => write(
            command::CLAIM_CREATE,
            json!({"text": text, "claim_type": claim_type, "subjects": about,
                   "confidence_permille": confidence_permille, "valid_from": valid_from_ms,
                   "valid_to": valid_to_ms, "observed_at": observed_at_ms,
                   "privacy_class": privacy}),
            idempotency_key,
        ),
        ClaimCommand::Supersede {
            old,
            new,
            idempotency_key,
        } => write(
            command::CLAIM_SUPERSEDE,
            json!({"old_claim_id": old, "new_claim_id": new}),
            idempotency_key,
        ),
        ClaimCommand::Show { claim } => Ok(Request::new(
            command::CLAIM_SHOW,
            json!({"claim_id": claim}),
        )),
        ClaimCommand::List { about, limit } => {
            let mut params = json!({"limit": limit});
            if let Some(concept) = about {
                params["concept_id"] = json!(concept);
            }
            Ok(Request::new(command::CLAIM_LIST, params))
        }
    }
}

fn relation(cmd: &RelationCommand) -> Result<Request, String> {
    match cmd {
        RelationCommand::Create {
            relation_type,
            from,
            to,
            strength_permille,
            valid_from_ms,
            valid_to_ms,
            privacy,
            idempotency_key,
        } => write(
            command::RELATION_CREATE,
            json!({"relation_type": relation_type, "from": from, "to": to,
                   "strength_permille": strength_permille, "valid_from": valid_from_ms,
                   "valid_to": valid_to_ms, "privacy_class": privacy}),
            idempotency_key,
        ),
        RelationCommand::Review {
            relation,
            decision,
            idempotency_key,
        } => write(
            command::RELATION_REVIEW,
            json!({"relation_id": relation, "decision": decision}),
            idempotency_key,
        ),
        RelationCommand::Correct {
            relation,
            strength_permille,
            valid_from_ms,
            valid_to_ms,
            clear,
            idempotency_key,
        } => write(
            command::RELATION_CORRECT,
            json!({"relation_id": relation, "strength_permille": strength_permille,
                   "valid_from": valid_from_ms, "valid_to": valid_to_ms, "clear": clear}),
            idempotency_key,
        ),
        RelationCommand::Show { relation } => Ok(Request::new(
            command::RELATION_SHOW,
            json!({"relation_id": relation}),
        )),
        RelationCommand::List { of, limit } => Ok(Request::new(
            command::RELATION_LIST,
            json!({"of": of, "limit": limit}),
        )),
    }
}

fn content(cmd: &ContentCommand) -> Result<Request, String> {
    match cmd {
        ContentCommand::Put {
            privacy,
            idempotency_key,
        } => write(
            command::CONTENT_PUT,
            json!({"text": stdin("the text")?, "privacy_class": privacy}),
            idempotency_key,
        ),
        ContentCommand::Show { content } => Ok(Request::new(
            command::CONTENT_SHOW,
            json!({"content_id": content}),
        )),
        ContentCommand::Forget {
            unit,
            idempotency_key,
        } => write(
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": unit}),
            idempotency_key,
        ),
    }
}
