//! `rikuri`: the command-line client of `rikurid` (Stage Plan S00.07).
//!
//! A thin, untrusted client: it builds a request envelope, sends it over the
//! daemon's socket and prints the response envelope as one JSON line. It
//! holds no state and makes no decisions; the daemon validates everything.
//! The exit code is the response's documented exit code (`rikuri-api`):
//! 0 success, 2 usage, 3 request refused, 4 daemon unavailable, 5 daemon
//! failure.

mod copy;
mod folder;
mod live;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rikuri_api::command;
use rikuri_api::payload::{self, PayloadFile};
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
    /// Relations: links between concepts, claims and their evidence.
    #[command(subcommand)]
    Relation(RelationCommand),
    /// Permissions to share, written down for later. Nothing is shared: Rikuri
    /// cannot share yet, and nothing reads them.
    #[command(subcommand)]
    Grant(GrantCommand),
    /// Ideas in your own words, stored encrypted.
    #[command(subcommand)]
    Idea(IdeaCommand),
    /// Finished files, such as a report or an image: an encrypted copy of
    /// each, inside Rikuri.
    #[command(subcommand)]
    Artifact(ArtifactCommand),
    /// Private texts, stored encrypted.
    #[command(subcommand)]
    Content(ContentCommand),
    /// Sources: chats and notes, as captured. Stored encrypted.
    #[command(subcommand)]
    Source(SourceCommand),
    /// The messages of a captured chat.
    #[command(subcommand)]
    Message(MessageCommand),
    /// Spans: exact passages of a message or source.
    #[command(subcommand)]
    Span(SpanCommand),
    /// Projects: what they are called, and the one place each really is.
    #[command(subcommand)]
    Project(ProjectCommand),
    /// The places a project is.
    #[command(subcommand)]
    Location(LocationCommand),
    /// Find messages, notes, titles, texts, ideas, concepts and claims that
    /// hold every word, and artifacts by their name, best match first.
    Search {
        /// Words, and phrases in double quotes: '"blue suitcase" piano'.
        #[arg(required = true)]
        words: Vec<String>,
        /// 1 to 200 results.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// What Rikuri knows, your chats and your notes as plain Markdown pages, in
    /// HOME/knowledge/projection.
    #[command(subcommand)]
    Projection(ProjectionCommand),
    /// Import an export: all of its chats or notes, or none.
    Import {
        /// The importer: chatgpt, or markdown for notes.
        importer: String,
        /// The file of the export, or all of them if it has several; or one
        /// folder, of which every note (.md) is imported.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// What to call the folder, if not by its own name. Its notes are
        /// recognised by this and their path in it, so give the same one
        /// every time, and another to another folder.
        #[arg(long, value_name = "NAME")]
        vault: Option<String>,
        /// When the export was made, in milliseconds since 1970 UTC (default: now).
        #[arg(long, allow_negative_numbers = true)]
        captured_at_ms: Option<i64>,
        /// normal, private, local_only or secret (default: local_only).
        #[arg(long)]
        privacy: Option<String>,
        /// A forgotten source to bring back: its ID, as an import listed it.
        /// Can be given more than once.
        #[arg(long)]
        bring_back: Vec<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Send a request envelope read from standard input, unchanged.
    Raw,
}

#[derive(Subcommand)]
enum ProjectionCommand {
    /// Write the pages again. A page you changed is kept first.
    Build,
    /// What the next build would find; changes nothing.
    Status,
    /// Your edits that were kept, newest first.
    Edits {
        /// 1 to 200 edits.
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// One kept edit, with the page it was made on.
    Edit { edit: String },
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
    /// Confirm a candidate, or use a deprecated concept again.
    Accept {
        #[arg(long)]
        concept: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Mark a concept as no longer in use. Everything about it stays;
    /// `accept` undoes it.
    Deprecate {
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
    /// Erase a concept for good, with everything merged into it, its
    /// relations, and the claims that are about nothing else. A claim that is
    /// about something else too stays, and the answer lists it. This cannot
    /// be undone.
    Forget {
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
    /// Erase a claim and its relations for good. A claim it had replaced
    /// holds again. This cannot be undone.
    Forget {
        #[arg(long)]
        claim: String,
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
        /// supports, contradicts, qualifies (from a claim, passage, chat or
        /// note to a claim); cites, derived_from (from a concept or claim to
        /// a passage, chat or note); supersedes (between claims);
        /// instance_of, part_of, broader_than, related_to, uses,
        /// depends_on, applies_to.
        #[arg(long = "type")]
        relation_type: String,
        /// A concept, claim, span or source ID.
        #[arg(long)]
        from: String,
        /// A concept, claim, span or source ID.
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
    /// List the relations of one concept, claim, span or source. Those of a
    /// source include those of its spans.
    List {
        #[arg(long)]
        of: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum GrantCommand {
    /// Write down whom you would share something with. Nothing is shared.
    Create {
        /// person, agent, space or project_space.
        #[arg(long)]
        recipient_kind: String,
        /// The actor ID of a person or agent, or a space ID. Not checked:
        /// Rikuri knows nobody else yet.
        #[arg(long)]
        recipient: String,
        /// A concept, claim, relation, span or source ID; repeat for more.
        /// Only these: a claim does not bring its evidence along.
        #[arg(long = "object", required = true)]
        objects: Vec<String>,
        /// read, suggest, history, export or reshare; repeat for more. None
        /// includes another.
        #[arg(long = "use", required = true)]
        uses: Vec<String>,
        /// When it ends, in milliseconds since 1970 UTC.
        #[arg(
            long,
            required_unless_present = "until_revoked",
            conflicts_with = "until_revoked"
        )]
        expires_at_ms: Option<i64>,
        /// It has no end of its own.
        #[arg(long)]
        until_revoked: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Take a grant back, for good. It stays in the list.
    Revoke {
        #[arg(long)]
        grant: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Your grants, oldest first, also revoked and expired ones.
    List {
        /// Start after this grant.
        #[arg(long)]
        after: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum IdeaCommand {
    /// Store the idea on standard input, exactly as given. Nothing else is
    /// needed.
    Capture {
        /// normal, private, local_only or secret (default: local_only).
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Say how far an idea has come. It stays an idea, not a decision.
    Mark {
        #[arg(long)]
        idea: String,
        /// captured, exploring, promising, adopted, implemented, rejected or
        /// superseded.
        #[arg(long)]
        state: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// An idea with its words. To forget it, give its deletion_unit_id to
    /// `content forget`.
    Show {
        #[arg(long)]
        idea: String,
    },
    /// Your ideas and how each begins, oldest first, also forgotten ones.
    List {
        /// Only those in this state.
        #[arg(long)]
        state: Option<String>,
        /// Start after this idea.
        #[arg(long)]
        after: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
}

#[derive(Subcommand)]
enum ArtifactCommand {
    /// Keep an encrypted copy of FILE and its name, up to 64 MiB. FILE itself
    /// stays as it is and is not looked at again.
    Save {
        file: PathBuf,
        /// normal, private, local_only or secret (default: local_only).
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Your artifacts by name, oldest first, also forgotten ones. To forget
    /// one, give its deletion_unit_id to `content forget`.
    List {
        /// Start after this artifact.
        #[arg(long)]
        after: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Write a copy of what is kept to a new file. That copy is not
    /// encrypted, and forgetting the artifact does not reach it.
    Copy {
        #[arg(long)]
        artifact: String,
        /// The file to make. One that exists is not overwritten.
        #[arg(long)]
        to: PathBuf,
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

// A title given here can stay in the shell's history, as above.

#[derive(Subcommand)]
enum SourceCommand {
    /// Store the chat or note on standard input, exactly as given.
    Capture {
        /// chatgpt_conversation or markdown_note.
        #[arg(long)]
        kind: String,
        #[arg(long)]
        title: Option<String>,
        /// What captured it, for example chatgpt/1. Not encrypted.
        #[arg(long)]
        importer: Option<String>,
        /// When it was captured, in milliseconds since 1970 UTC (default: now).
        #[arg(long, allow_negative_numbers = true)]
        captured_at_ms: Option<i64>,
        /// normal, private, local_only or secret (default: local_only).
        #[arg(long)]
        privacy: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Store a later version, from standard input. Earlier ones stay.
    Update {
        #[arg(long)]
        source: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        importer: Option<String>,
        #[arg(long, allow_negative_numbers = true)]
        captured_at_ms: Option<i64>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    List {
        /// Start after this source ID.
        #[arg(long)]
        after: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Show a source, its versions and its conversation. To forget all of
    /// it, give its deletion_unit_id to `content forget`.
    Show {
        #[arg(long)]
        source: String,
    },
    /// Read one version's text.
    Read {
        /// A source version ID.
        #[arg(long)]
        version: String,
    },
}

#[derive(Subcommand)]
enum MessageCommand {
    /// Add the next message, with its text on standard input.
    Add {
        #[arg(long)]
        conversation: String,
        /// The source version it was found in.
        #[arg(long)]
        version: String,
        /// The message it follows.
        #[arg(long)]
        parent: Option<String>,
        /// user, assistant, system or tool.
        #[arg(long)]
        role: String,
        #[arg(long, allow_negative_numbers = true)]
        sent_at_ms: Option<i64>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// List a conversation's messages in order, without their text.
    List {
        #[arg(long)]
        conversation: String,
        /// Start after the message with this number.
        #[arg(long, default_value_t = 0)]
        after: u32,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    Show {
        #[arg(long)]
        message: String,
    },
}

#[derive(Subcommand)]
enum SpanCommand {
    /// Point at characters START up to but not including END, from 0.
    Create {
        /// A message or source version ID.
        #[arg(long)]
        of: String,
        #[arg(long)]
        start: u64,
        #[arg(long)]
        end: u64,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Show {
        #[arg(long)]
        span: String,
    },
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// Keep track of a project. Nothing in it may run: it starts
    /// untrusted_read.
    Create {
        #[arg(long)]
        name: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    List {
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Show a project and every place it is.
    Show {
        #[arg(long)]
        project: String,
    },
    /// Find the one place that counts. If it is a folder on this device,
    /// look whether it is there and what Git has checked out, without
    /// running anything.
    Resolve {
        #[arg(long, required_unless_present = "name", conflicts_with = "name")]
        project: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
}

#[derive(Subcommand)]
enum LocationCommand {
    /// Add a place: a folder, a Git address or a storage address.
    Add {
        #[arg(long)]
        project: String,
        #[command(flatten)]
        place: PlaceArgs,
        /// The device the folder is on, as `uname -n` prints it there
        /// (default: this one). The folder is then not looked for here.
        #[arg(long, conflicts_with_all = ["git", "storage"])]
        device: Option<String>,
        /// This is now the place that counts.
        #[arg(long)]
        authoritative: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Say that this is the place that counts.
    Choose {
        #[arg(long)]
        location: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Say that the project is not there any more. It stays in the history.
    Retire {
        #[arg(long)]
        location: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
}

#[derive(clap::Args)]
#[group(required = true, multiple = false)]
struct PlaceArgs {
    #[arg(long)]
    folder: Option<PathBuf>,
    /// https://…, ssh://… or user@host:path, without a password or token.
    #[arg(long)]
    git: Option<String>,
    /// https://, s3://, gs://, smb://, nfs:// or sftp://, without a password
    /// or a signed part (?…).
    #[arg(long)]
    storage: Option<String>,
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
    let response = match (socket, message_for(&cli.command)) {
        (Ok(socket), Ok(message)) => {
            let response = rikuri_api::client::send_with(&socket, &message.0, &message.1);
            name_the_note(&response, &message.2);
            match &cli.command {
                Command::Project(ProjectCommand::Resolve { .. }) => live::checked(response),
                Command::Artifact(ArtifactCommand::Copy { to, .. }) => copy::copied(response, to),
                _ => response,
            }
        }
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

/// An answer about an item of an import has only its number. For a folder,
/// says on stderr which note that is.
fn name_the_note(response: &Response, notes: &[String]) {
    let item = response.error.as_ref().map(|e| &e.details["item"]);
    let item = item.and_then(|i| usize::try_from(i.as_u64()?).ok());
    if let Some(note) = item.and_then(|i| notes.get(i)) {
        // quoted: a name can hold what a terminal would obey
        let _ = writeln!(std::io::stderr(), "rikuri: this is about {note:?}");
    }
}

/// The request, the bytes that follow it, and the notes in them: only an
/// import and an artifact have any bytes, and only a folder has notes.
fn message_for(cmd: &Command) -> Result<(Request, Vec<u8>, Vec<String>), String> {
    if let Command::Artifact(ArtifactCommand::Save {
        file,
        privacy,
        idempotency_key,
    }) = cmd
    {
        let read = named_files(std::slice::from_ref(file))?;
        let params = json!({ "privacy_class": privacy });
        let req = write(command::ARTIFACT_SAVE, params, idempotency_key)?;
        let (req, payload) = with_files(req, &read)?;
        return Ok((req, payload, vec![]));
    }
    let Command::Import {
        importer,
        files,
        vault,
        captured_at_ms,
        privacy,
        bring_back,
        idempotency_key,
    } = cmd
    else {
        return Ok((request(cmd)?, vec![], vec![]));
    };
    let one_folder = match files.as_slice() {
        [folder] if folder.is_dir() || vault.is_some() => Some(folder),
        _ if vault.is_some() || files.iter().any(|f| f.is_dir()) => {
            return Err("import one folder by itself; --vault is only for a folder".into());
        }
        _ => None,
    };
    let read = match one_folder {
        Some(folder) => folder::notes(folder, vault.as_deref())?,
        None => named_files(files)?,
    };
    let params = json!({"importer": importer, "captured_at": captured_at_ms,
                        "privacy_class": privacy,
                        "bring_back": (!bring_back.is_empty()).then_some(bring_back)});
    let req = write(command::IMPORT_RUN, params, idempotency_key)?;
    let (req, payload) = with_files(req, &read)?;
    let notes = match one_folder {
        Some(_) => read.into_iter().map(|(path, _)| path).collect(),
        None => vec![],
    };
    Ok((req, payload, notes))
}

/// `req` with `files` as its payload.
fn with_files(mut req: Request, files: &[(String, Vec<u8>)]) -> Result<(Request, Vec<u8>), String> {
    let files: Vec<PayloadFile<'_>> = files
        .iter()
        .map(|(name, bytes)| PayloadFile {
            path: name.clone(),
            bytes,
        })
        .collect();
    let payload = payload::join(&files).map_err(|e| e.message)?;
    req.payload_bytes = Some(u64::try_from(payload.len()).map_err(|e| e.to_string())?);
    Ok((req, payload))
}

/// Each file with its own name, without its folder's.
fn named_files(files: &[PathBuf]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut read = vec![];
    for file in files {
        let bytes =
            read_export(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        let name = file.file_name().and_then(|n| n.to_str());
        read.push((name.ok_or("a file's name is not text")?.to_owned(), bytes));
    }
    Ok(read)
}

/// All of a file, or enough of one that is too large for the daemon to say so.
fn read_export(file: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = vec![];
    let limit = u64::try_from(payload::MAX_PAYLOAD_BYTES).unwrap_or(u64::MAX);
    std::fs::File::open(file)?
        .take(limit)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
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
        Command::Grant(c) => grant(c),
        Command::Idea(c) => idea(c),
        Command::Artifact(c) => artifact(c),
        Command::Content(c) => content(c),
        Command::Source(c) => source(c),
        Command::Message(c) => message(c),
        Command::Span(c) => span(c),
        Command::Project(c) => project(c),
        Command::Location(c) => location(c),
        Command::Search { words, limit } => plain(
            command::SEARCH_RUN,
            json!({"query": words.join(" "), "limit": limit}),
        ),
        Command::Projection(c) => match c {
            ProjectionCommand::Build => plain(command::PROJECTION_BUILD, json!({})),
            ProjectionCommand::Status => plain(command::PROJECTION_STATUS, json!({})),
            ProjectionCommand::Edits { limit } => {
                plain(command::PROJECTION_EDITS, json!({"limit": limit}))
            }
            ProjectionCommand::Edit { edit } => plain(
                command::PROJECTION_EDIT,
                json!({"projection_edit_id": edit}),
            ),
        },
        Command::Import { .. } => Err("an import needs its payload".into()),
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
        ConceptCommand::Deprecate {
            concept,
            idempotency_key,
        } => write(
            command::CONCEPT_DEPRECATE,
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
        ConceptCommand::Forget {
            concept,
            idempotency_key,
        } => write(
            command::CONCEPT_FORGET,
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
        ClaimCommand::Forget {
            claim,
            idempotency_key,
        } => write(
            command::CLAIM_FORGET,
            json!({"claim_id": claim}),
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

fn grant(cmd: &GrantCommand) -> Result<Request, String> {
    match cmd {
        GrantCommand::Create {
            recipient_kind,
            recipient,
            objects,
            uses,
            expires_at_ms,
            until_revoked,
            idempotency_key,
        } => write(
            command::GRANT_CREATE,
            json!({"recipient_kind": recipient_kind, "recipient": recipient,
                   "objects": objects, "uses": uses, "expires_at": expires_at_ms,
                   "until_revoked": until_revoked.then_some(true)}),
            idempotency_key,
        ),
        GrantCommand::Revoke {
            grant,
            idempotency_key,
        } => write(
            command::GRANT_REVOKE,
            json!({"grant_id": grant}),
            idempotency_key,
        ),
        GrantCommand::List { after, limit } => {
            let mut params = json!({"limit": limit});
            if let Some(grant) = after {
                params["after"] = json!(grant);
            }
            Ok(Request::new(command::GRANT_LIST, params))
        }
    }
}

fn idea(cmd: &IdeaCommand) -> Result<Request, String> {
    match cmd {
        IdeaCommand::Capture {
            privacy,
            idempotency_key,
        } => write(
            command::IDEA_CAPTURE,
            json!({"text": stdin("the idea")?, "privacy_class": privacy}),
            idempotency_key,
        ),
        IdeaCommand::Mark {
            idea,
            state,
            idempotency_key,
        } => write(
            command::IDEA_MARK,
            json!({"idea_id": idea, "state": state}),
            idempotency_key,
        ),
        IdeaCommand::Show { idea } => {
            Ok(Request::new(command::IDEA_SHOW, json!({"idea_id": idea})))
        }
        IdeaCommand::List {
            state,
            after,
            limit,
        } => {
            let mut params = json!({"limit": limit});
            if let Some(state) = state {
                params["state"] = json!(state);
            }
            if let Some(idea) = after {
                params["after"] = json!(idea);
            }
            Ok(Request::new(command::IDEA_LIST, params))
        }
    }
}

fn artifact(cmd: &ArtifactCommand) -> Result<Request, String> {
    match cmd {
        ArtifactCommand::Save { .. } => Err("a file is sent with its request".into()),
        ArtifactCommand::List { after, limit } => {
            let mut params = json!({"limit": limit});
            if let Some(artifact) = after {
                params["after"] = json!(artifact);
            }
            Ok(Request::new(command::ARTIFACT_LIST, params))
        }
        ArtifactCommand::Copy { artifact, .. } => Ok(Request::new(
            command::ARTIFACT_READ,
            json!({"artifact_id": artifact}),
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

fn source(cmd: &SourceCommand) -> Result<Request, String> {
    match cmd {
        SourceCommand::Capture {
            kind,
            title,
            importer,
            captured_at_ms,
            privacy,
            idempotency_key,
        } => write(
            command::SOURCE_CAPTURE,
            json!({"kind": kind, "text": stdin("the text")?, "title": title,
                   "importer": importer, "captured_at": captured_at_ms,
                   "privacy_class": privacy}),
            idempotency_key,
        ),
        SourceCommand::Update {
            source,
            title,
            importer,
            captured_at_ms,
            idempotency_key,
        } => write(
            command::SOURCE_UPDATE,
            json!({"source_id": source, "text": stdin("the text")?, "title": title,
                   "importer": importer, "captured_at": captured_at_ms}),
            idempotency_key,
        ),
        SourceCommand::List { after, limit } => {
            let mut params = json!({"limit": limit});
            if let Some(source) = after {
                params["after"] = json!(source);
            }
            Ok(Request::new(command::SOURCE_LIST, params))
        }
        SourceCommand::Show { source } => Ok(Request::new(
            command::SOURCE_SHOW,
            json!({"source_id": source}),
        )),
        SourceCommand::Read { version } => Ok(Request::new(
            command::SOURCE_READ,
            json!({"source_version_id": version}),
        )),
    }
}

fn message(cmd: &MessageCommand) -> Result<Request, String> {
    match cmd {
        MessageCommand::Add {
            conversation,
            version,
            parent,
            role,
            sent_at_ms,
            idempotency_key,
        } => write(
            command::MESSAGE_ADD,
            json!({"conversation_id": conversation, "source_version_id": version,
                   "parent": parent, "role": role, "sent_at": sent_at_ms,
                   "text": stdin("the text")?}),
            idempotency_key,
        ),
        MessageCommand::List {
            conversation,
            after,
            limit,
        } => Ok(Request::new(
            command::MESSAGE_LIST,
            json!({"conversation_id": conversation, "after": after, "limit": limit}),
        )),
        MessageCommand::Show { message } => Ok(Request::new(
            command::MESSAGE_SHOW,
            json!({"message_id": message}),
        )),
    }
}

fn span(cmd: &SpanCommand) -> Result<Request, String> {
    match cmd {
        SpanCommand::Create {
            of,
            start,
            end,
            idempotency_key,
        } => write(
            command::SPAN_CREATE,
            json!({"of": of, "start": start, "end": end}),
            idempotency_key,
        ),
        SpanCommand::Show { span } => Ok(Request::new(
            command::SPAN_SHOW,
            json!({"source_span_id": span}),
        )),
    }
}

fn project(cmd: &ProjectCommand) -> Result<Request, String> {
    match cmd {
        ProjectCommand::Create {
            name,
            idempotency_key,
        } => write(
            command::PROJECT_CREATE,
            json!({"name": name}),
            idempotency_key,
        ),
        ProjectCommand::List { limit } => {
            Ok(Request::new(command::PROJECT_LIST, json!({"limit": limit})))
        }
        ProjectCommand::Show { project } => Ok(Request::new(
            command::PROJECT_SHOW,
            json!({"project_id": project}),
        )),
        ProjectCommand::Resolve { project, name } => Ok(Request::new(
            command::PROJECT_RESOLVE,
            match (project, name) {
                (Some(id), _) => json!({"project_id": id}),
                (None, name) => json!({"name": name}),
            },
        )),
    }
}

fn location(cmd: &LocationCommand) -> Result<Request, String> {
    match cmd {
        LocationCommand::Add {
            project,
            place,
            device,
            authoritative,
            idempotency_key,
        } => {
            let mut params = match (&place.folder, &place.git, &place.storage) {
                (Some(folder), _, _) => live::folder(folder, device.as_deref())?,
                (_, Some(git), _) => json!({"kind": "git_remote", "address": git}),
                (_, _, storage) => json!({"kind": "storage", "address": storage}),
            };
            params["project_id"] = json!(project);
            params["authoritative"] = json!(authoritative.then_some(true));
            write(command::LOCATION_ADD, params, idempotency_key)
        }
        LocationCommand::Choose {
            location,
            idempotency_key,
        } => write(
            command::LOCATION_CHOOSE,
            json!({"location_id": location}),
            idempotency_key,
        ),
        LocationCommand::Retire {
            location,
            idempotency_key,
        } => write(
            command::LOCATION_RETIRE,
            json!({"location_id": location}),
            idempotency_key,
        ),
    }
}
