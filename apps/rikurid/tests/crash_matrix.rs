//! The kernel crash matrix against the real daemon (Stage Plan W1):
//!
//! - **T00.07**: a `crash-injection` `rikurid` stops at each Stage 00 crash
//!   point (1 before the transaction, 2 after the state write, 3 after
//!   commit, 6 before the response) of each consequential command
//!   (`system.init`, `task.create`, `task.start`, `task.step`,
//!   `task.complete`: 20 cells) and is killed with SIGKILL there. The same
//!   binary restarted on the same home without `RIKURI_CRASH_AT` (unarmed)
//!   shows either no change (points 1, 2) or the whole change (3, 6), with a
//!   clean consistency replay, and the client's retry with the same key
//!   gives exactly one effect: run afresh before the commit, replayed after.
//!   The cells cycle through outcomes and verifications, not only success.
//!   Each stop also checks the progress the daemon printed, so a crash
//!   point that moved fails here (W1 placement, 2026-10-09).
//! - **S01.14**: the same for each knowledge write (`space.create` to
//!   `relation.correct`: 52 cells) and, S01.15, for `grant.create` and
//!   `grant.revoke` (8 cells), with every row and event compared before
//!   and after, and the owner's words absent from the ledger.
//! - **S01.02**: the same for both idea writes (8 cells) and for
//!   `artifact.save` (4 cells).
//! - **S01.03**: the same for `import.run`, over an export that brings a new
//!   chat, a new version of a known one, and one brought back after a forget.
//! - **S01.06**: the same for each registry write (`project.create` to
//!   `location.retire`: 16 cells).
//! - **S01.08**: the same for keeping an edit in `projection.build`; the
//!   page stays the owner's until the edit is kept, and it is kept once.
//! - **T00.08**: with idempotency off, the same kill and retry apply the
//!   create twice, and the W1 oracle (the consistency replay) reports it.
//! - **T00.12**: across the crashes and replays, task, run and event IDs in
//!   responses are stable and resolve in state and the ledger, run links
//!   point at the right typed events, the owner and project are the ones
//!   `system.initialized` recorded, owner content stays out of the ledger,
//!   and a missing reference is refused without an effect. (The harness
//!   speaks through `rikuri_api::client`, the CLI's own transport; T00.09
//!   proves the `rikuri` binary gives the same envelopes.)
//!
//! Run by the full gate's `crash-matrix` step, in its own target directory
//! so the test build never replaces the production `target/debug/rikurid`:
//! `cargo test -p rikurid --features crash-injection --test crash_matrix
//! --target-dir target/crash-injection`.
#![cfg(unix)]

use std::ffi::OsStr;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, Response, client, command};
use rikuri_domain::{RunId, SystemIdSource, TaskId};
use rikurid::crash::{CrashPoint, HangAtPoint};
use rikurid::server;
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TITLE: &str = "crash matrix owner content";

/// A real `rikurid` process; killed with SIGKILL when dropped.
struct Daemon {
    child: Child,
    lines: Receiver<String>,
    socket: PathBuf,
    /// What it logged up to and including "ready".
    startup: Vec<String>,
}

impl Daemon {
    /// Starts the daemon on `home` with only the given test variables set,
    /// and waits until it says it is ready.
    fn start(home: &Path, env: &[(&str, &str)]) -> TestResult<Daemon> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rikurid"));
        cmd.arg("--home")
            .arg(home)
            .env_remove("RIKURI_CRASH_AT")
            .env_remove("RIKURI_TEST_DISABLE_IDEMPOTENCY")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn()?;
        let stderr = child.stderr.take().ok_or("no stderr pipe")?;
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut daemon = Daemon {
            child,
            lines,
            socket: server::socket_path(home),
            startup: vec![],
        };
        daemon.startup = daemon.wait_for("rikurid: ready on")?;
        Ok(daemon)
    }

    /// Waits for a stderr line containing `needle`; returns the lines seen.
    fn wait_for(&self, needle: &str) -> TestResult<Vec<String>> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = vec![];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    let found = line.contains(needle);
                    seen.push(line);
                    if found {
                        return Ok(seen);
                    }
                }
                Err(e) => {
                    return Err(
                        format!("rikurid never logged {needle:?} ({e}); saw {seen:?}").into(),
                    );
                }
            }
        }
    }

    fn send(&self, req: &Request) -> Response {
        client::send(&self.socket, req)
    }

    fn send_with(&self, req: &Request, payload: &[u8]) -> Response {
        client::send_with(&self.socket, req, payload)
    }

    /// SIGKILL (`Child::kill` on Unix) and reap.
    fn kill9(&mut self) -> TestResult {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Scratch directories are `<parent>/rikuri-crash.XXXXXX`; the daemon's home
/// is `home` inside one.
const SCRATCH_PREFIX: &str = "rikuri-crash.";
const SCRATCH_RAND: usize = 6;

/// A scratch directory's parent: `$TMPDIR` when the daemon's socket path in
/// a home there fits ([`server::MAX_SOCKET_PATH_BYTES`]), so the gate's
/// `no-temp-residue.sh`, which runs this file with a short private TMPDIR,
/// sees a home a killed run leaves behind. Otherwise /tmp: a `$TMPDIR` can
/// be too long for a socket (macOS allows about 104 bytes), and an unset or
/// relative one, or the root, is no place to look. `smoke.sh` follows the
/// same rule, though it knows the root only as `/` or `//`.
fn scratch_parent(tmpdir: Option<&OsStr>) -> PathBuf {
    match tmpdir.map(Path::new) {
        Some(dir)
            if dir.is_absolute()
                && dir != Path::new("/")
                && scratch_socket(dir).as_os_str().len() <= server::MAX_SOCKET_PATH_BYTES =>
        {
            dir.to_path_buf()
        }
        _ => PathBuf::from("/tmp"),
    }
}

/// The daemon's socket path in a scratch home under `parent`.
fn scratch_socket(parent: &Path) -> PathBuf {
    let dir = format!("{SCRATCH_PREFIX}{}", "X".repeat(SCRATCH_RAND));
    server::socket_path(&parent.join(dir).join("home"))
}

fn scratch() -> TestResult<tempfile::TempDir> {
    Ok(tempfile::Builder::new()
        .prefix(SCRATCH_PREFIX)
        .rand_bytes(SCRATCH_RAND)
        .tempdir_in(scratch_parent(std::env::var_os("TMPDIR").as_deref()))?)
}

fn ok(r: &Response, what: &str) -> TestResult<Value> {
    match (&r.error, &r.result) {
        (None, Some(v)) => Ok(v.clone()),
        _ => Err(format!("{what} failed: {r:?}").into()),
    }
}

fn code(r: &Response) -> String {
    r.error
        .as_ref()
        .map(|e| e.code.as_str().to_owned())
        .unwrap_or_default()
}

fn state(d: &Daemon) -> TestResult<Value> {
    ok(
        &d.send(&Request::new(command::STATE_SHOW, json!({}))),
        "state.show",
    )
}

fn ledger(d: &Daemon) -> TestResult<Vec<Value>> {
    let tail = ok(
        &d.send(&Request::new(command::LEDGER_TAIL, json!({"limit": 1000}))),
        "ledger.tail",
    )?;
    Ok(tail["events"].as_array().cloned().unwrap_or_default())
}

fn health(d: &Daemon) -> TestResult<Value> {
    ok(
        &d.send(&Request::new(command::SYSTEM_HEALTH, json!({}))),
        "system.health",
    )
}

/// The ledger-consistency component of `system.health` (which reruns the
/// replay), and whether writes are quarantined.
fn consistency(d: &Daemon) -> TestResult<(Value, bool)> {
    let h = health(d)?;
    let c = h["components"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["component"] == "ledger_consistency"))
        .cloned()
        .ok_or("system.health has no ledger_consistency component")?;
    Ok((c, h.get("quarantined").is_some()))
}

fn assert_clean(d: &Daemon, at: &str) -> TestResult {
    let (c, quarantined) = consistency(d)?;
    if c["state"] != "healthy" || quarantined {
        return Err(format!("{at}: the consistency replay is not clean: {c}").into());
    }
    Ok(())
}

fn the_task(state: &Value) -> TestResult<Value> {
    match state["tasks"].as_array().map(Vec::as_slice) {
        Some([t]) => Ok(t.clone()),
        other => Err(format!("expected exactly one task, got {other:?}").into()),
    }
}

/// The lifecycle the matrix walks: every consequential command, in order.
const LIFECYCLE: [&str; 5] = [
    command::SYSTEM_INIT,
    command::TASK_CREATE,
    command::TASK_START,
    command::TASK_STEP,
    command::TASK_COMPLETE,
];

/// How a cell's run ends: (outcome, verification).
type Finish = (&'static str, &'static str);

const SUCCESS: Finish = ("succeeded", "passed");

/// The matrix cycles through these so the links are checked for every kind
/// of ending, not only success.
const FINISHES: [Finish; 4] = [
    SUCCESS,
    ("failed", "failed"),
    ("cancelled", "not_run"),
    ("succeeded", "failed"),
];

/// The request for `cmd` given current state, with a fixed key per command
/// so a retry is the same request (`system.init` has its own built-in key).
fn request(cmd: &str, state: &Value, (outcome, verification): Finish) -> TestResult<Request> {
    if cmd == command::SYSTEM_INIT {
        return Ok(Request::new(cmd, json!({})));
    }
    let key = format!("crash-matrix-{}", cmd.replace('.', "-"));
    let t = state["tasks"].get(0).cloned().unwrap_or(Value::Null);
    let params = match cmd {
        command::TASK_CREATE => json!({"title": TITLE}),
        command::TASK_START => json!({"task_id": t["task_id"], "expected_version": t["version"]}),
        command::TASK_STEP => json!({"task_id": t["task_id"], "run_id": t["current_run"],
                                     "expected_version": t["version"]}),
        command::TASK_COMPLETE => json!({"task_id": t["task_id"], "run_id": t["current_run"],
                                         "expected_version": t["version"],
                                         "outcome": outcome, "verification": verification}),
        other => return Err(format!("not a lifecycle command: {other}").into()),
    };
    Ok(Request::new(cmd, params).with_idempotency_key(&key))
}

fn after_commit(point: CrashPoint) -> bool {
    matches!(point, CrashPoint::AfterCommit | CrashPoint::BeforeResponse)
}

/// What the command must have done when the daemon stops at `point`, as
/// the stop marker prints it (Test Strategy §5, written out here rather
/// than taken from the daemon): point 1 nothing; point 2 the state written
/// inside the open transaction, no event; points 3 and 6 committed with its
/// events and, unless idempotency is off, its idempotency record.
fn expected_progress(point: CrashPoint, idempotency: bool) -> String {
    let idem = u8::from(idempotency);
    match point {
        CrashPoint::BeforeTransaction => "tx=0 state=0 events=0 idem=0 committed=0".to_owned(),
        CrashPoint::AfterStateWrite => "tx=1 state=1 events=0 idem=0 committed=0".to_owned(),
        CrashPoint::AfterCommit | CrashPoint::BeforeResponse => {
            format!("tx=0 state=1 events=1 idem={idem} committed=1")
        }
    }
}

/// Sends `req` to a daemon that will stop at `point`, checks that it stopped
/// where the point is defined (its progress), kills it there with SIGKILL,
/// and returns the response the client saw.
fn send_and_kill(
    d: &mut Daemon,
    req: &Request,
    point: CrashPoint,
    idempotency: bool,
) -> TestResult<Response> {
    send_and_kill_with(d, req, &[], point, idempotency)
}

fn send_and_kill_with(
    d: &mut Daemon,
    req: &Request,
    payload: &[u8],
    point: CrashPoint,
    idempotency: bool,
) -> TestResult<Response> {
    let socket = d.socket.clone();
    let (sent, payload) = (req.clone(), payload.to_vec());
    let client = std::thread::spawn(move || client::send_with(&socket, &sent, &payload));
    let marker = format!("{} {point} {}", HangAtPoint::MARKER, req.command);
    let seen = d.wait_for(&marker)?;
    d.kill9()?;
    let line = seen.last().cloned().unwrap_or_default();
    let progress = line
        .split_once(&marker)
        .map(|(_, rest)| rest.trim().to_owned())
        .unwrap_or_default();
    let want = expected_progress(point, idempotency);
    if progress != want {
        return Err(format!(
            "{point}@{}: stopped with progress {progress:?}, expected {want:?} (crash point moved?)",
            req.command
        )
        .into());
    }
    client
        .join()
        .map_err(|_| "the client thread panicked".into())
}

/// One matrix cell: the lifecycle with a SIGKILL at `point` of `target`.
/// Returns the final daemon and every response the client kept.
fn crash_cell(
    home: &Path,
    point: CrashPoint,
    target: &str,
    finish: Finish,
) -> TestResult<(Daemon, Vec<Value>)> {
    let at = format!("{point}@{target}");
    let mut d = Daemon::start(home, &[("RIKURI_CRASH_AT", &at)])?;
    let mut results = vec![];
    for cmd in LIFECYCLE {
        let req = request(cmd, &state(&d)?, finish)?;
        if cmd != target {
            results.push(ok(&d.send(&req), cmd)?);
            continue;
        }
        let before_state = state(&d)?;
        let before_events = ledger(&d)?.len();
        let lost = send_and_kill(&mut d, &req, point, true)?;
        if code(&lost) != "daemon_unavailable" {
            return Err(format!("{at}: the client should have lost the answer: {lost:?}").into());
        }

        // restart unarmed (no RIKURI_CRASH_AT): no change, or the whole change
        d = Daemon::start(home, &[])?;
        assert_clean(&d, &format!("{at} after restart"))?;
        let after_events = ledger(&d)?.len();
        let changed = state(&d)? != before_state || after_events != before_events;
        if changed != after_commit(point) {
            return Err(format!(
                "{at}: after the kill, change applied = {changed} (events {before_events} → \
                 {after_events}); expected {}",
                after_commit(point)
            )
            .into());
        }

        // the retry with the same key gives exactly one effect
        let retried = d.send(&req);
        let result = ok(&retried, &format!("{at} retry"))?;
        if retried.replayed != after_commit(point) {
            return Err(format!(
                "{at}: retry replayed = {}, expected {}",
                retried.replayed,
                after_commit(point)
            )
            .into());
        }
        // T00.12: a further duplicate delivery is a stable replay
        let again = d.send(&req);
        if !again.replayed || again.result.as_ref() != Some(&result) {
            return Err(format!("{at}: a second retry is not the same replay: {again:?}").into());
        }
        results.push(result);
    }
    assert_clean(&d, &format!("{at} at the end"))?;
    Ok((d, results))
}

/// T00.12: every ID the client kept resolves in state and the ledger, and
/// the run's links point at the right typed events.
fn check_references(
    d: &Daemon,
    results: &[Value],
    (outcome_given, verification_given): Finish,
    at: &str,
) -> TestResult {
    let s = state(d)?;
    let task = the_task(&s)?;
    let events = ledger(d)?;
    let event = |id: &Value| events.iter().find(|e| &e["event_id"] == id).cloned();
    let [init, created, started, stepped, completed] = results else {
        return Err(format!("{at}: expected five results, got {}", results.len()).into());
    };
    let run = &task["last_run"];
    let fail = |what: &str| -> TestResult { Err(format!("{at}: {what}; task {task}").into()) };

    if task["status"] != "completed" || task["steps_completed"] != 1 || task["runs"] != 1 {
        return fail("the lifecycle did not end with one completed run and one step");
    }
    let initialized = event(&init["event_id"]);
    if s["owner"]["actor_id"] != init["actor_id"]
        || s["owner"]["project_id"] != init["project_id"]
        || s["project"]["project_id"] != init["project_id"]
        || !initialized.is_some_and(|e| {
            e["event_type"] == "system.initialized"
                && e["actor_id"] == init["actor_id"]
                && e["project_id"] == init["project_id"]
        })
    {
        return fail(&format!(
            "the owner and project are not the ones init returned and recorded: {init}; state {s}"
        ));
    }
    for r in &results[1..] {
        if r["task_id"] != task["task_id"] {
            return fail(&format!("a response names another task: {r}"));
        }
    }
    for r in [started, stepped, completed] {
        if r["run_id"] != run["id"] {
            return fail(&format!("a response names another run: {r}"));
        }
    }
    let typed = |id: &Value, kind: &str| {
        event(id).is_some_and(|e| e["event_type"] == kind && e["task_id"] == task["task_id"])
    };
    if !typed(&created["event_id"], "task.created")
        || !typed(&started["event_id"], "run.started")
        || !typed(&stepped["event_id"], "task.stepped")
        || !typed(&completed["event_ids"][0], "run.completed")
        || !typed(&completed["event_ids"][1], "run.verified")
    {
        return fail("a response's event ID does not resolve to its typed ledger event");
    }
    if run["started_event_id"] != started["event_id"]
        || run["completion_event_id"] != completed["event_ids"][0]
        || run["verification_event_id"] != completed["event_ids"][1]
    {
        return fail("the run's links do not point at the events the client was given");
    }
    let outcome = event(&run["completion_event_id"]).map(|e| e["metadata"]["outcome"].clone());
    let verification =
        event(&run["verification_event_id"]).map(|e| e["metadata"]["verification"].clone());
    if run["outcome"] != outcome_given
        || outcome != Some(json!(outcome_given))
        || run["verification"] != verification_given
        || verification != Some(json!(verification_given))
    {
        return fail("outcome or verification differs between the run and the ledger");
    }
    // one event per effect: nothing was applied twice
    let count = |kind: &str| events.iter().filter(|e| e["event_type"] == kind).count();
    for kind in [
        "system.initialized",
        "task.created",
        "run.started",
        "task.stepped",
        "run.completed",
        "run.verified",
    ] {
        if count(kind) != 1 {
            return fail(&format!("{} {kind} events", count(kind)));
        }
    }
    if serde_json::to_string(&events)?.contains(TITLE) {
        return fail("owner content (the task title) reached the ledger");
    }
    Ok(())
}

#[test]
fn t00_07_kill_9_at_every_point_of_every_command_then_one_effect() -> TestResult {
    for (p, &point) in CrashPoint::ALL.iter().enumerate() {
        for (t, target) in LIFECYCLE.into_iter().enumerate() {
            let finish = FINISHES[(p + t) % FINISHES.len()];
            let dir = scratch()?;
            let home = dir.path().join("home");
            let (d, results) = crash_cell(&home, point, target, finish)?;
            check_references(&d, &results, finish, &format!("{point}@{target}"))?;
        }
    }
    Ok(())
}

/// The knowledge writes, each at least once, in an order each can follow.
const KNOWLEDGE: [&str; 19] = [
    command::SPACE_CREATE,
    command::CONCEPT_CREATE,
    command::CONCEPT_CREATE,
    command::CONCEPT_ACCEPT,
    command::CONCEPT_ALIAS,
    command::CONCEPT_MERGE,
    command::CONCEPT_UNMERGE,
    command::CLAIM_CREATE,
    command::CLAIM_CREATE,
    command::RELATION_CREATE,
    command::RELATION_REVIEW,
    command::RELATION_CORRECT,
    command::CLAIM_SUPERSEDE,
    command::CONCEPT_MERGE,
    command::GRANT_CREATE,
    command::GRANT_REVOKE,
    command::CLAIM_FORGET,
    command::CONCEPT_DEPRECATE,
    command::CONCEPT_FORGET,
];

/// The request for step `i`, from the answers to the steps before it.
fn knowledge_request(i: usize, results: &[Value]) -> TestResult<Request> {
    let id = |step: usize, field: &str| results.get(step).map(|r| r[field].clone());
    let (a, b) = (id(1, "concept_id"), id(2, "concept_id"));
    let (x, y) = (id(7, "claim_id"), id(8, "claim_id"));
    let params = match i {
        0 => json!({ "name": TITLE }),
        1 | 2 => json!({"label": format!("{TITLE} {i}"), "candidate": i == 1}),
        3 => json!({ "concept_id": a }),
        4 => json!({"concept_id": a, "alias": TITLE}),
        5 => json!({"from": a, "into": b}),
        6 => json!({ "concept_id": a }),
        7 | 8 => json!({"text": TITLE, "claim_type": "fact", "subjects": [a, b]}),
        9 => json!({"relation_type": "contradicts", "from": x, "to": y}),
        10 => json!({"relation_id": id(9, "relation_id"), "decision": "reject"}),
        11 => json!({"relation_id": id(9, "relation_id"), "strength_permille": 5}),
        12 => json!({"old_claim_id": x, "new_claim_id": y}),
        13 => json!({"from": b, "into": a}),
        14 => json!({"recipient_kind": "person", "recipient": "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV",
                     "objects": [b, x], "uses": ["read"], "until_revoked": true}),
        15 => json!({"grant_id": id(14, "grant_id")}),
        // x holds again, then goes with both concepts
        16 => json!({ "claim_id": y }),
        17 | 18 => json!({ "concept_id": a }),
        other => return Err(format!("no step {other}").into()),
    };
    let key = format!("crash-knowledge-{i:02}");
    Ok(Request::new(KNOWLEDGE[i], params).with_idempotency_key(&key))
}

/// Every knowledge row the owner can read, and every event.
fn knowledge_state(d: &Daemon) -> TestResult<Value> {
    let read = |cmd: &str, params: Value| ok(&d.send(&Request::new(cmd, params)), cmd);
    let mut all = vec![read(command::SPACE_SHOW, json!({}))?, json!(ledger(d)?)];
    let concepts = read(command::CONCEPT_LIST, json!({"limit": 200}))?;
    for c in concepts["concepts"].as_array().into_iter().flatten() {
        all.push(read(command::CONCEPT_SHOW, json!({"concept_id": c["id"]}))?);
    }
    let claims = read(command::CLAIM_LIST, json!({"limit": 200}))?;
    for c in claims["claims"].as_array().into_iter().flatten() {
        all.push(read(command::RELATION_LIST, json!({"of": c["id"]}))?);
    }
    all.push(claims);
    all.push(read(command::GRANT_LIST, json!({}))?);
    Ok(json!(all))
}

#[test]
fn s01_14_kill_9_at_every_point_of_every_knowledge_write_then_one_effect() -> TestResult {
    let mut cells: Vec<(CrashPoint, &str)> = vec![];
    for &point in CrashPoint::ALL {
        for cmd in KNOWLEDGE {
            if !cells.contains(&(point, cmd)) {
                cells.push((point, cmd));
            }
        }
    }
    assert_eq!(cells.len(), 64);
    for (point, target) in cells {
        knowledge_cell(point, target)?;
    }
    Ok(())
}

fn knowledge_cell(point: CrashPoint, target: &str) -> TestResult {
    let at = format!("{point}@{target}");
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let mut results = vec![];
    let mut killed = false;
    for (i, cmd) in KNOWLEDGE.into_iter().enumerate() {
        let req = knowledge_request(i, &results)?;
        if killed || cmd != target {
            results.push(ok(&d.send(&req), &format!("{at}: step {i}"))?);
            continue;
        }
        killed = true;
        let before = knowledge_state(&d)?;
        let lost = send_and_kill(&mut d, &req, point, true)?;
        assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

        d = Daemon::start(&home, &[])?;
        assert_clean(&d, &format!("{at} after restart"))?;
        let found = knowledge_state(&d)?;
        assert_eq!(found != before, after_commit(point), "{at}: {found}");
        let retried = d.send(&req);
        let result = ok(&retried, &format!("{at} retry"))?;
        assert_eq!(retried.replayed, after_commit(point), "{at}");
        let applied = knowledge_state(&d)?;
        if after_commit(point) {
            assert_eq!(applied, found, "{at}: the replay wrote something");
        }
        let again = d.send(&req);
        assert!(
            again.replayed && again.result.as_ref() == Some(&result),
            "{at}: a second retry is not the same replay: {again:?}"
        );
        assert_eq!(knowledge_state(&d)?, applied, "{at}");
        results.push(result);
    }
    assert!(killed, "{at}: never reached");
    assert_clean(&d, &format!("{at} at the end"))?;
    // one event per command sent, each the one its answer names, and none
    // carries the owner's words
    let events = ledger(&d)?;
    assert_eq!(events.len(), 1 + KNOWLEDGE.len(), "{at}");
    for (e, r) in events[1..].iter().zip(&results) {
        assert_eq!(e["event_id"], r["event_id"], "{at}");
    }
    assert!(
        !serde_json::to_string(&events)?.contains(TITLE),
        "{at}: owner content reached the ledger"
    );
    // nor its log: what it has printed since it said it was ready
    d.kill9()?;
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    assert!(
        !log.contains(TITLE),
        "{at}: owner content was logged: {log}"
    );
    Ok(())
}

/// S01.01: SIGKILL at every crash point of both content writes. After the
/// restart and the retry there is one effect; a forgotten text's key and file
/// are gone from the home; and the text is nowhere in the home or the log.
#[test]
fn s01_01_kill_9_at_every_point_of_every_content_write_then_one_effect() -> TestResult {
    for &point in CrashPoint::ALL {
        for target in [command::CONTENT_PUT, command::CONTENT_FORGET] {
            content_cell(point, target)?;
        }
    }
    Ok(())
}

/// Every file under `dir`, with its bytes.
fn files_under(dir: &Path) -> TestResult<Vec<(PathBuf, Vec<u8>)>> {
    let mut found = vec![];
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(files_under(&path)?);
        } else if path.is_file() {
            found.push((path.clone(), std::fs::read(&path)?));
        }
    }
    Ok(found)
}

fn content_cell(point: CrashPoint, target: &str) -> TestResult {
    let at = format!("{point}@{target}");
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("content-space");
    ok(&d.send(&space), "space")?;
    let put = Request::new(command::CONTENT_PUT, json!({"text": TITLE}))
        .with_idempotency_key("content-put-1");
    let show = |r: &Value| {
        Request::new(
            command::CONTENT_SHOW,
            json!({"content_id": r["content_id"]}),
        )
    };
    let blobs = || files_under(&home.join("content"));

    let mut stored = Value::Null;
    let req = if target == command::CONTENT_PUT {
        put.clone()
    } else {
        stored = ok(&d.send(&put), "put")?;
        Request::new(
            command::CONTENT_FORGET,
            json!({"deletion_unit_id": stored["deletion_unit_id"]}),
        )
        .with_idempotency_key("content-forget")
    };
    let lost = send_and_kill(&mut d, &req, point, true)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

    d = Daemon::start(&home, &[])?;
    assert_clean(&d, &format!("{at} after restart"))?;
    if target == command::CONTENT_FORGET {
        let shown = code(&d.send(&show(&stored)));
        let expected = if after_commit(point) {
            "invalid_state"
        } else {
            "" // it reads back
        };
        assert_eq!(shown, expected, "{at}");
        // the start finished what the crash cut short
        assert_eq!(blobs()?.is_empty(), after_commit(point), "{at}");
    }
    let retried = d.send(&req);
    let result = ok(&retried, &format!("{at} retry"))?;
    assert_eq!(retried.replayed, after_commit(point), "{at}");
    let again = d.send(&req);
    assert!(
        again.replayed && again.result.as_ref() == Some(&result),
        "{at}: {again:?}"
    );
    if target == command::CONTENT_PUT {
        assert_eq!(ok(&d.send(&show(&result)), "show")?["text"], TITLE, "{at}");
    } else {
        assert_eq!(result["erased"], true, "{at}");
        assert_eq!(code(&d.send(&show(&stored))), "invalid_state", "{at}");
        assert_eq!(blobs()?.len(), 0, "{at}");
    }
    assert_clean(&d, &format!("{at} at the end"))?;
    let events = ledger(&d)?;
    let writes = if target == command::CONTENT_PUT { 1 } else { 2 };
    assert_eq!(events.len(), 2 + writes, "{at}: {events:?}");

    d.kill9()?;
    for (path, bytes) in files_under(&home)? {
        let found = bytes.windows(TITLE.len()).any(|w| w == TITLE.as_bytes());
        assert!(!found, "{at}: the text is in {}", path.display());
    }
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    assert!(!log.contains(TITLE), "{at}: the text was logged: {log}");
    Ok(())
}

/// S01.02: SIGKILL at every crash point of both idea writes. After the
/// restart and the retry there is one effect, and the words are nowhere in
/// the home or the log.
#[test]
fn s01_02_kill_9_at_every_point_of_every_idea_write_then_one_effect() -> TestResult {
    for &point in CrashPoint::ALL {
        for target in [command::IDEA_CAPTURE, command::IDEA_MARK] {
            idea_cell(point, target)?;
        }
    }
    Ok(())
}

/// S01.02: SIGKILL at every crash point of saving a file. After the restart
/// there is none of it or all, after the retry there is one, and its name and
/// bytes are nowhere in the home or the log.
#[test]
fn s01_02_kill_9_at_every_point_of_an_artifact_save_then_one_effect() -> TestResult {
    for &point in CrashPoint::ALL {
        artifact_cell(point)?;
    }
    Ok(())
}

fn artifact_cell(point: CrashPoint) -> TestResult {
    let at = format!("{point}@{}", command::ARTIFACT_SAVE);
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("file-space");
    ok(&d.send(&space), "space")?;
    let name = format!("{TITLE}.bin");
    let bytes = [&[0, 255, b'\n'], TITLE.as_bytes()].concat();
    let file = PayloadFile {
        path: name.clone(),
        bytes: &bytes,
    };
    let sent = payload::join(&[file]).map_err(|e| e.message)?;
    let mut req =
        Request::new(command::ARTIFACT_SAVE, json!({})).with_idempotency_key("file-save-1");
    req.payload_bytes = Some(u64::try_from(sent.len())?);
    let files = |d: &Daemon| -> TestResult<Value> {
        let all = d.send(&Request::new(command::ARTIFACT_LIST, json!({})));
        Ok(ok(&all, "artifacts")?["artifacts"].clone())
    };
    let events = ledger(&d)?.len();
    let lost = send_and_kill_with(&mut d, &req, &sent, point, true)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

    d = Daemon::start(&home, &[])?;
    assert_clean(&d, &format!("{at} after restart"))?;
    assert_eq!(files(&d)? != json!([]), after_commit(point), "{at}");
    let retried = d.send_with(&req, &sent);
    let result = ok(&retried, &format!("{at} retry"))?;
    assert_eq!(retried.replayed, after_commit(point), "{at}");
    let again = d.send_with(&req, &sent);
    assert!(
        again.replayed && again.result.as_ref() == Some(&result),
        "{at}: {again:?}"
    );
    let now = files(&d)?;
    assert_eq!(now.as_array().map(Vec::len), Some(1), "{at}: {now}");
    assert_eq!(now[0]["name"], name, "{at}");
    let read = json!({"artifact_id": result["artifact_id"]});
    let read = ok(&d.send(&Request::new(command::ARTIFACT_READ, read)), "read")?;
    let kept = read["base64"].as_str().and_then(rikuri_api::base64::decode);
    assert_eq!(kept, Some(bytes), "{at}");
    assert_eq!(ledger(&d)?.len(), events + 1, "{at}");
    assert_clean(&d, &format!("{at} at the end"))?;

    d.kill9()?;
    for (path, bytes) in files_under(&home)? {
        let found = bytes.windows(TITLE.len()).any(|w| w == TITLE.as_bytes());
        assert!(!found, "{at}: the file is in {}", path.display());
    }
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    assert!(!log.contains(TITLE), "{at}: the file was logged: {log}");
    Ok(())
}

fn idea_cell(point: CrashPoint, target: &str) -> TestResult {
    let at = format!("{point}@{target}");
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("idea-space");
    ok(&d.send(&space), "space")?;
    let ideas = |d: &Daemon| -> TestResult<Value> {
        let all = d.send(&Request::new(command::IDEA_LIST, json!({})));
        Ok(ok(&all, "ideas")?["ideas"].clone())
    };
    let mut req = Request::new(command::IDEA_CAPTURE, json!({"text": TITLE}))
        .with_idempotency_key("idea-capture");
    let marking = target == command::IDEA_MARK;
    if marking {
        let idea = ok(&d.send(&req), "capture")?;
        let params = json!({"idea_id": idea["idea_id"], "state": "adopted"});
        req = Request::new(target, params).with_idempotency_key("idea-mark");
    }
    let (before, events) = (ideas(&d)?, ledger(&d)?.len());
    let lost = send_and_kill(&mut d, &req, point, true)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

    d = Daemon::start(&home, &[])?;
    assert_clean(&d, &format!("{at} after restart"))?;
    assert_eq!(ideas(&d)? != before, after_commit(point), "{at}");
    let retried = d.send(&req);
    let result = ok(&retried, &format!("{at} retry"))?;
    assert_eq!(retried.replayed, after_commit(point), "{at}");
    let again = d.send(&req);
    assert!(
        again.replayed && again.result.as_ref() == Some(&result),
        "{at}: {again:?}"
    );
    let now = ideas(&d)?;
    assert_eq!(now.as_array().map(Vec::len), Some(1), "{at}: {now}");
    assert_eq!(now[0]["begins"], TITLE, "{at}");
    let state = if marking { "adopted" } else { "captured" };
    assert_eq!(now[0]["state"], state, "{at}");
    assert_eq!(ledger(&d)?.len(), events + 1, "{at}");
    assert_clean(&d, &format!("{at} at the end"))?;

    d.kill9()?;
    for (path, bytes) in files_under(&home)? {
        let found = bytes.windows(TITLE.len()).any(|w| w == TITLE.as_bytes());
        assert!(!found, "{at}: the words are in {}", path.display());
    }
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    assert!(!log.contains(TITLE), "{at}: the words were logged: {log}");
    Ok(())
}

#[test]
fn t00_08_without_idempotency_the_same_crash_duplicates_and_w1_fails() -> TestResult {
    let dir = scratch()?;
    let home = dir.path().join("home");
    let off = ("RIKURI_TEST_DISABLE_IDEMPOTENCY", "1");
    let point = CrashPoint::AfterCommit;
    let mut d = Daemon::start(
        &home,
        &[("RIKURI_CRASH_AT", &format!("{point}@task.create")), off],
    )?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let req = request(command::TASK_CREATE, &state(&d)?, SUCCESS)?;
    let lost = send_and_kill(&mut d, &req, point, false)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{lost:?}");

    let d = Daemon::start(&home, &[off])?;
    let retried = d.send(&req);
    ok(&retried, "retry")?;
    assert!(!retried.replayed, "nothing can replay without idempotency");
    let tasks = state(&d)?["tasks"].as_array().map(Vec::len);
    assert_eq!(tasks, Some(2), "the retry applied the create a second time");

    // the oracle reports it, and writes stop
    let (c, quarantined) = consistency(&d)?;
    assert_ne!(c["state"], "healthy", "{c}");
    assert!(
        c["last_error"]
            .as_str()
            .is_some_and(|e| e.contains("duplicate effect")),
        "{c}"
    );
    assert!(quarantined);
    drop(d);

    // and a restarted daemon says so on its log and refuses writes
    let d = Daemon::start(&home, &[])?;
    assert!(
        d.startup.iter().any(|l| l.contains("duplicate effect")),
        "{:?}",
        d.startup
    );
    let refused = d.send(&request(command::TASK_START, &state(&d)?, SUCCESS)?);
    assert_eq!(code(&refused), "quarantined", "{refused:?}");
    Ok(())
}

#[test]
fn t00_12_missing_references_are_refused_without_an_effect() -> TestResult {
    let dir = scratch()?;
    let home = dir.path().join("home");
    let d = Daemon::start(&home, &[])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    ok(
        &d.send(&request(command::TASK_CREATE, &state(&d)?, SUCCESS)?),
        "create",
    )?;
    ok(
        &d.send(&request(command::TASK_START, &state(&d)?, SUCCESS)?),
        "start",
    )?;
    let task = the_task(&state(&d)?)?;
    let events = ledger(&d)?.len();

    let ids = SystemIdSource::new();
    let no_task = TaskId::generate(&ids)?;
    let no_run = RunId::generate(&ids)?;
    let refused = [
        (
            command::TASK_START,
            json!({"task_id": no_task, "expected_version": 1}),
            "not_found",
        ),
        (
            command::TASK_STEP,
            json!({"task_id": task["task_id"], "run_id": no_run,
                   "expected_version": task["version"]}),
            "not_found",
        ),
        (
            command::TASK_COMPLETE,
            json!({"task_id": task["task_id"], "run_id": no_run,
                   "expected_version": task["version"],
                   "outcome": "succeeded", "verification": "passed"}),
            "not_found",
        ),
        (
            command::TASK_STEP,
            json!({"task_id": no_task, "run_id": task["current_run"], "expected_version": 1}),
            "not_found",
        ),
        (
            command::TASK_COMPLETE,
            json!({"task_id": no_task, "run_id": task["current_run"], "expected_version": 1,
                   "outcome": "succeeded", "verification": "passed"}),
            "not_found",
        ),
        (
            command::TASK_STEP,
            json!({"task_id": task["task_id"], "expected_version": task["version"]}),
            "invalid_request",
        ),
    ];
    for (i, (cmd, params, expected)) in refused.into_iter().enumerate() {
        let r =
            d.send(&Request::new(cmd, params).with_idempotency_key(&format!("missing-ref-{i:04}")));
        assert_eq!(code(&r), expected, "{cmd}: {r:?}");
    }
    assert_eq!(ledger(&d)?.len(), events, "a refused command left an event");
    assert_eq!(
        the_task(&state(&d)?)?,
        task,
        "a refused command changed state"
    );
    assert_clean(&d, "after refusals")?;
    Ok(())
}

/// A `crash-injection` build is a test build even when nothing is armed:
/// health must never call it the production configuration (Module Contract;
/// verifier round 2 found the unarmed build reporting "production
/// configuration", and the gate's crash-matrix step had left that build as
/// `target/debug/rikurid`).
#[test]
fn an_unarmed_crash_injection_build_is_not_reported_as_production() -> TestResult {
    let dir = scratch()?;
    let d = Daemon::start(&dir.path().join("home"), &[])?;
    let h = health(&d)?;
    let build = h["components"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["component"] == "build"))
        .cloned()
        .ok_or("system.health has no build component")?;
    assert_ne!(build["state"], "healthy", "{build}");
    assert!(
        build["detail"]
            .as_str()
            .is_some_and(|d| d.contains("crash-injection")),
        "{build}"
    );
    assert_ne!(h["state"], "healthy", "{h}");
    Ok(())
}

/// Idempotency off outranks crash injection: such a build is Critical,
/// never merely a Degraded test build.
#[test]
fn a_crash_injection_build_without_idempotency_is_critical() -> TestResult {
    let dir = scratch()?;
    let d = Daemon::start(
        &dir.path().join("home"),
        &[("RIKURI_TEST_DISABLE_IDEMPOTENCY", "1")],
    )?;
    let h = health(&d)?;
    let build = h["components"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["component"] == "build"))
        .cloned()
        .ok_or("system.health has no build component")?;
    assert_eq!(build["state"], "critical", "{build}");
    assert!(
        build["detail"]
            .as_str()
            .is_some_and(|d| d.contains("idempotency disabled")),
        "{build}"
    );
    Ok(())
}

/// An armed crash-injection daemon says so: armed outranks "no crash point
/// armed", and both are test builds, never production.
#[test]
fn an_armed_crash_injection_build_says_it_is_armed() -> TestResult {
    let dir = scratch()?;
    let d = Daemon::start(
        &dir.path().join("home"),
        &[("RIKURI_CRASH_AT", "after_commit@task.create")],
    )?;
    let h = health(&d)?;
    let build = h["components"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["component"] == "build"))
        .cloned()
        .ok_or("system.health has no build component")?;
    assert_eq!(build["state"], "degraded", "{build}");
    assert!(
        build["detail"]
            .as_str()
            .is_some_and(|d| d.contains("crash injection armed")),
        "{build}"
    );
    Ok(())
}

/// Scratch homes go under a short `$TMPDIR`, such as the private one the
/// gate's `no-temp-residue.sh` gives this step (/tmp/rikuri-tests.XXXXXX),
/// so a home a killed run leaves fails the gate; until 2026-10-10 they went
/// to /tmp, outside that check, and 8 left by killed runs were found there.
/// The daemon's socket path must still fit, so a `$TMPDIR` too long for it,
/// none, a relative one or the root keeps /tmp.
#[test]
fn scratch_homes_go_under_a_short_tmpdir_with_a_socket_that_fits() -> TestResult {
    let tmp = Path::new("/tmp");
    let parent = |dir: &Path| scratch_parent(Some(dir.as_os_str()));

    let wrapper = Path::new("/tmp/rikuri-tests.AbC123");
    assert_eq!(parent(wrapper), wrapper);
    let socket = scratch_socket(wrapper);
    assert!(
        socket.as_os_str().len() <= server::MAX_SOCKET_PATH_BYTES,
        "{} is {} bytes",
        socket.display(),
        socket.as_os_str().len()
    );

    // the limit: a socket path of exactly MAX_SOCKET_PATH_BYTES fits
    let at_limit = PathBuf::from(format!("/{}", "d".repeat(60)));
    assert_eq!(
        scratch_socket(&at_limit).as_os_str().len(),
        server::MAX_SOCKET_PATH_BYTES
    );
    assert_eq!(parent(&at_limit), at_limit);
    let over = PathBuf::from(format!("/{}", "d".repeat(61)));
    assert_eq!(parent(&over), tmp);

    assert_eq!(scratch_parent(None), tmp);
    assert_eq!(parent(Path::new("relative-tmp")), tmp);
    assert_eq!(parent(Path::new("/")), tmp);

    // and the home this run makes, with the TMPDIR it was given: where the
    // rule says, with a socket exactly as long as the rule measured
    let chosen = scratch_parent(std::env::var_os("TMPDIR").as_deref());
    let dir = scratch()?;
    let real = server::socket_path(&dir.path().join("home"));
    assert!(
        dir.path().starts_with(&chosen),
        "{} is not under {}",
        dir.path().display(),
        chosen.display()
    );
    assert_eq!(
        real.as_os_str().len(),
        scratch_socket(&chosen).as_os_str().len(),
        "{} is not the length the rule measured",
        real.display()
    );
    assert!(
        real.as_os_str().len() <= server::MAX_SOCKET_PATH_BYTES,
        "{} is {} bytes",
        real.display(),
        real.as_os_str().len()
    );
    Ok(())
}

/// The source writes, each at least once, in an order each can follow.
const SOURCES: [&str; 5] = [
    command::SOURCE_CAPTURE,
    command::MESSAGE_ADD,
    command::MESSAGE_ADD,
    command::SOURCE_UPDATE,
    command::SPAN_CREATE,
];

/// The request for step `i`, from the answers to the steps before it.
fn source_request(i: usize, results: &[Value]) -> Request {
    let id = |step: usize, field: &str| results.get(step).map(|r| r[field].clone());
    let message = |parent: Option<Value>| {
        let mut p = json!({"conversation_id": id(0, "conversation_id"), "role": "user",
                           "source_version_id": id(0, "source_version_id"), "text": TITLE});
        if let Some(m) = parent {
            p["parent"] = m;
        }
        p
    };
    let params = match i {
        0 => json!({"kind": "chatgpt_conversation", "text": TITLE, "title": TITLE}),
        1 => message(None),
        2 => message(id(1, "message_id")),
        3 => json!({"source_id": id(0, "source_id"), "text": TITLE, "title": TITLE}),
        _ => json!({"of": id(2, "message_id"), "start": 0, "end": 5}),
    };
    Request::new(SOURCES[i], params).with_idempotency_key(&format!("crash-source-{i:02}"))
}

/// Everything the owner can read of their sources, and every event.
fn source_state(d: &Daemon) -> TestResult<Value> {
    let read = |cmd: &str, params: Value| ok(&d.send(&Request::new(cmd, params)), cmd);
    let list = read(command::SOURCE_LIST, json!({}))?;
    let mut all = vec![json!(ledger(d)?)];
    for s in list["sources"].as_array().into_iter().flatten() {
        let shown = read(command::SOURCE_SHOW, json!({"source_id": s["id"]}))?;
        let conversation = json!({"conversation_id": shown["conversation"]["id"]});
        all.push(read(command::MESSAGE_LIST, conversation)?);
        all.push(shown);
    }
    all.push(list);
    Ok(json!(all))
}

/// S01.02: SIGKILL at every crash point of every source write. After the
/// restart there is no change or the whole change, and after the retry one
/// effect; and the words are nowhere in the home or the log.
#[test]
fn s01_02_kill_9_at_every_point_of_every_source_write_then_one_effect() -> TestResult {
    for &point in CrashPoint::ALL {
        for target in [
            command::SOURCE_CAPTURE,
            command::SOURCE_UPDATE,
            command::MESSAGE_ADD,
            command::SPAN_CREATE,
        ] {
            source_cell(point, target)?;
        }
    }
    Ok(())
}

fn source_cell(point: CrashPoint, target: &str) -> TestResult {
    let at = format!("{point}@{target}");
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("source-space");
    ok(&d.send(&space), "space")?;
    let mut results = vec![];
    let mut killed = false;
    for (i, cmd) in SOURCES.into_iter().enumerate() {
        let req = source_request(i, &results);
        if killed || cmd != target {
            results.push(ok(&d.send(&req), &format!("{at}: step {i}"))?);
            continue;
        }
        killed = true;
        let before = source_state(&d)?;
        let lost = send_and_kill(&mut d, &req, point, true)?;
        assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

        d = Daemon::start(&home, &[])?;
        assert_clean(&d, &format!("{at} after restart"))?;
        let found = source_state(&d)?;
        assert_eq!(found != before, after_commit(point), "{at}: {found}");
        let retried = d.send(&req);
        let result = ok(&retried, &format!("{at} retry"))?;
        assert_eq!(retried.replayed, after_commit(point), "{at}");
        let applied = source_state(&d)?;
        if after_commit(point) {
            assert_eq!(applied, found, "{at}: the replay wrote something");
        }
        let again = d.send(&req);
        assert!(
            again.replayed && again.result.as_ref() == Some(&result),
            "{at}: a second retry is not the same replay: {again:?}"
        );
        assert_eq!(source_state(&d)?, applied, "{at}");
        results.push(result);
    }
    assert!(killed, "{at}: never reached");
    let shown = Request::new(
        command::SPAN_SHOW,
        json!({"source_span_id": results[4]["source_span_id"]}),
    );
    assert_eq!(ok(&d.send(&shown), "span")?["text"], TITLE[..5], "{at}");
    assert_clean(&d, &format!("{at} at the end"))?;
    let events = ledger(&d)?;
    assert_eq!(events.len(), 2 + SOURCES.len(), "{at}");
    for (e, r) in events[2..].iter().zip(&results) {
        assert_eq!(e["event_id"], r["event_id"], "{at}");
    }

    d.kill9()?;
    for (path, bytes) in files_under(&home)? {
        let found = bytes.windows(TITLE.len()).any(|w| w == TITLE.as_bytes());
        assert!(!found, "{at}: the words are in {}", path.display());
    }
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    assert!(!log.contains(TITLE), "{at}: the words were logged: {log}");
    Ok(())
}

/// An import of `lines` (the test importer: `ID<TAB>TEXT` for each chat).
fn import(lines: &str, bring_back: &[&Value], key: &str) -> TestResult<(Request, Vec<u8>)> {
    let export = PayloadFile {
        path: "export.txt".into(),
        bytes: lines.as_bytes(),
    };
    let payload = payload::join(&[export]).map_err(|e| e.message)?;
    let params = json!({"importer": "lines", "bring_back": bring_back});
    let mut req = Request::new(command::IMPORT_RUN, params).with_idempotency_key(key);
    req.payload_bytes = Some(u64::try_from(payload.len())?);
    Ok((req, payload))
}

/// S01.03: SIGKILL at every crash point of an import. After the restart none
/// of the export is there or all of it, and after the retry it is there once.
#[test]
fn s01_03_kill_9_at_every_point_of_an_import_then_one_effect() -> TestResult {
    for &point in CrashPoint::ALL {
        import_cell(point)?;
    }
    Ok(())
}

fn import_cell(point: CrashPoint) -> TestResult {
    let at = format!("{point}@{}", command::IMPORT_RUN);
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("import-space");
    ok(&d.send(&space), "space")?;
    let (first, export) = import(
        &format!("same-chat\t{TITLE}\nmore-chat\t{TITLE}\ngone-chat\t{TITLE}\n"),
        &[],
        "crash-import-1",
    )?;
    ok(&d.send_with(&first, &export), "first import")?;
    // forget the third
    let events = ledger(&d)?;
    let mut captured = events
        .iter()
        .filter(|e| e["event_type"] == "source.captured");
    let third = captured.nth(2).ok_or("three captures")?;
    let forget = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": third["subject_ids"][1]}),
    )
    .with_idempotency_key("import-forget");
    ok(&d.send(&forget), "forget")?;
    d.kill9()?;

    d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    let (req, export) = import(
        &format!(
            "same-chat\t{TITLE}\nmore-chat\t{TITLE} grew\n\
             gone-chat\t{TITLE}\nnext-chat\t{TITLE}\n"
        ),
        &[&third["subject_ids"][0]],
        "crash-import-2",
    )?;
    let before = source_state(&d)?;
    let lost = send_and_kill_with(&mut d, &req, &export, point, true)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

    d = Daemon::start(&home, &[])?;
    assert_clean(&d, &format!("{at} after restart"))?;
    let found = source_state(&d)?;
    assert_eq!(found != before, after_commit(point), "{at}: {found}");
    let retried = d.send_with(&req, &export);
    let result = ok(&retried, &format!("{at} retry"))?;
    assert_eq!(retried.replayed, after_commit(point), "{at}");
    for (count, n) in [
        ("created", 2),
        ("updated", 1),
        ("unchanged", 1),
        ("skipped", 0),
        ("messages", 3),
    ] {
        assert_eq!(result[count], n, "{at}: {count} in {result}");
    }
    let applied = source_state(&d)?;
    if after_commit(point) {
        assert_eq!(applied, found, "{at}: the replay wrote something");
    }
    let again = d.send_with(&req, &export);
    assert!(
        again.replayed && again.result.as_ref() == Some(&result),
        "{at}: a second retry is not the same replay: {again:?}"
    );
    assert_eq!(source_state(&d)?, applied, "{at}");
    assert_clean(&d, &format!("{at} at the end"))?;
    // the import, two captures with their IDs, one update, three messages
    assert_eq!(ledger(&d)?.len(), events.len() + 1 + 9, "{at}");

    d.kill9()?;
    let mut found = files_under(&home)?;
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    found.push(("the log".into(), log.into_bytes()));
    for (path, bytes) in found {
        for words in [TITLE, "same-chat", "next-chat", "export.txt"] {
            let held = bytes.windows(words.len()).any(|w| w == words.as_bytes());
            assert!(!held, "{at}: {words:?} is in {}", path.display());
        }
    }
    Ok(())
}

/// The registry writes, each at least once, in an order each can follow.
const PROJECTS: [&str; 5] = [
    command::PROJECT_CREATE,
    command::LOCATION_ADD,
    command::LOCATION_ADD,
    command::LOCATION_CHOOSE,
    command::LOCATION_RETIRE,
];

/// The request for step `i`, from the answers to the steps before it.
fn project_request(i: usize, results: &[Value]) -> Request {
    let id = |step: usize, field: &str| results.get(step).map(|r| r[field].clone());
    let params = match i {
        0 => json!({ "name": TITLE }),
        1 | 2 => json!({"project_id": id(0, "project_id"), "kind": "folder", "device": "ryzen",
                        "address": format!("/{TITLE}/{i}"), "authoritative": i == 1}),
        3 => json!({"location_id": id(2, "location_id")}),
        _ => json!({"location_id": id(1, "location_id")}),
    };
    Request::new(PROJECTS[i], params).with_idempotency_key(&format!("crash-projects-{i:02}"))
}

/// Every project and location, and every event.
fn project_state(d: &Daemon) -> TestResult<Value> {
    let read = |cmd: &str, params: Value| ok(&d.send(&Request::new(cmd, params)), cmd);
    let projects = read(command::PROJECT_LIST, json!({}))?;
    let mut all = vec![json!(ledger(d)?)];
    for p in projects["projects"].as_array().into_iter().flatten() {
        let id = json!({"project_id": p["project_id"]});
        all.push(read(command::PROJECT_SHOW, id)?);
    }
    all.push(projects);
    Ok(json!(all))
}

/// S01.06: SIGKILL at every crash point of every registry write. After the
/// restart and the retry there is one effect, and one place that counts.
#[test]
fn s01_06_kill_9_at_every_point_of_every_registry_write_then_one_effect() -> TestResult {
    for &point in CrashPoint::ALL {
        for target in [0, 1, 3, 4] {
            project_cell(point, target)?;
        }
    }
    Ok(())
}

fn project_cell(point: CrashPoint, target: usize) -> TestResult {
    let at = format!("{point}@{}", PROJECTS[target]);
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    let init = Request::new(command::SYSTEM_INIT, json!({}));
    ok(&d.send(&init), "init")?;
    let mut results = vec![];
    for i in 0..PROJECTS.len() {
        let req = project_request(i, &results);
        if i != target {
            results.push(ok(&d.send(&req), &format!("{at}: step {i}"))?);
            continue;
        }
        let before = project_state(&d)?;
        let lost = send_and_kill(&mut d, &req, point, true)?;
        assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

        d = Daemon::start(&home, &[])?;
        assert_clean(&d, &format!("{at} after restart"))?;
        let found = project_state(&d)?;
        assert_eq!(found != before, after_commit(point), "{at}: {found}");
        let retried = d.send(&req);
        let result = ok(&retried, &format!("{at} retry"))?;
        assert_eq!(retried.replayed, after_commit(point), "{at}");
        let applied = project_state(&d)?;
        if after_commit(point) {
            assert_eq!(applied, found, "{at}: the replay wrote something");
        }
        let again = d.send(&req);
        assert!(
            again.replayed && again.result.as_ref() == Some(&result),
            "{at}: a second retry is not the same replay: {again:?}"
        );
        assert_eq!(project_state(&d)?, applied, "{at}");
        results.push(result);
    }
    assert_clean(&d, &format!("{at} at the end"))?;
    let by_id = json!({"project_id": results[0]["project_id"]});
    let resolved = ok(&d.send(&Request::new(command::PROJECT_RESOLVE, by_id)), &at)?;
    assert_eq!(
        resolved["location"]["location_id"],
        results[2]["location_id"]
    );
    let events = ledger(&d)?;
    assert_eq!(events.len(), 1 + PROJECTS.len(), "{at}");
    for (e, r) in events[1..].iter().zip(&results) {
        assert_eq!(e["event_id"], r["event_id"], "{at}");
    }
    assert!(
        !serde_json::to_string(&events)?.contains(TITLE),
        "{at}: owner content reached the ledger"
    );
    d.kill9()?;
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    assert!(
        !log.contains(TITLE),
        "{at}: owner content was logged: {log}"
    );
    Ok(())
}

/// S01.08: SIGKILL at every crash point of keeping an edit of a generated
/// page. After the restart the page is still as the owner left it, and the
/// next build, which takes no key, keeps the edit once and replaces the page.
#[test]
fn s01_08_kill_9_at_every_point_of_keeping_an_edit_then_one_edit() -> TestResult {
    for &point in CrashPoint::ALL {
        projection_cell(point)?;
    }
    Ok(())
}

/// S01.08, step 2 (T01.09): SIGKILL at every crash point of forgetting a chat
/// whose page was written out and changed by its owner. After the restart it
/// is there with all its words, or nowhere.
#[test]
fn s01_08_kill_9_at_every_point_of_forgetting_a_chat_with_a_page() -> TestResult {
    for &point in CrashPoint::ALL {
        forgotten_page_cell(point)?;
    }
    Ok(())
}

fn forgotten_page_cell(point: CrashPoint) -> TestResult {
    let at = format!("{point}@{}", command::CONTENT_FORGET);
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("page-space");
    ok(&d.send(&space), "space")?;
    let chat = Request::new(
        command::SOURCE_CAPTURE,
        json!({"kind": "chatgpt_conversation", "text": "{}", "title": TITLE}),
    )
    .with_idempotency_key("page-chat");
    let chat = ok(&d.send(&chat), "chat")?;
    let message = Request::new(
        command::MESSAGE_ADD,
        json!({"conversation_id": chat["conversation_id"], "role": "user",
               "source_version_id": chat["source_version_id"], "text": TITLE}),
    )
    .with_idempotency_key("page-message");
    ok(&d.send(&message), "message")?;
    let build = Request::new(command::PROJECTION_BUILD, json!({}));
    ok(&d.send(&build), "first build")?;
    let mut pages = std::fs::read_dir(home.join("knowledge/projection/chats"))?;
    let page = pages.next().ok_or("no page")??.path();
    let generated = std::fs::read_to_string(&page)?;
    std::fs::write(&page, format!("mine: {TITLE}"))?;
    let kept = ok(&d.send(&build), "second build")?;
    assert_eq!(kept["edits_kept"], 1, "{kept}");
    let forget = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": chat["deletion_unit_id"]}),
    )
    .with_idempotency_key("page-forget");
    let lost = send_and_kill(&mut d, &forget, point, true)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

    d = Daemon::start(&home, &[])?;
    assert_clean(&d, &format!("{at} after restart"))?;
    let there = std::fs::read_to_string(&page).ok();
    let expected = (!after_commit(point)).then_some(generated);
    assert_eq!(there, expected, "{at}");
    let edits = Request::new(command::PROJECTION_EDITS, json!({}));
    let edits = ok(&d.send(&edits), &at)?;
    assert_eq!(edits["edits"][0]["forgotten"], after_commit(point), "{at}");

    let done = ok(&d.send(&forget), &format!("{at} retry"))?;
    assert_eq!(
        (&done["erased"], &done["edits_forgotten"]),
        (&json!(true), &json!(1)),
        "{at}: {done}"
    );
    let built = ok(&d.send(&build), &at)?;
    assert_eq!(built["edits_kept"], 0, "{at}: {built}");
    assert_clean(&d, &format!("{at} at the end"))?;
    d.kill9()?;
    let mut found = files_under(&home)?;
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    found.push(("the log".into(), log.into_bytes()));
    for (path, bytes) in found {
        let held = bytes.windows(TITLE.len()).any(|w| w == TITLE.as_bytes());
        assert!(!held, "{at}: the words are in {}", path.display());
    }
    Ok(())
}

fn projection_cell(point: CrashPoint) -> TestResult {
    let at = format!("{point}@{}", command::PROJECTION_BUILD);
    let dir = scratch()?;
    let home = dir.path().join("home");
    let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("projection-space");
    ok(&d.send(&space), "space")?;
    let build = Request::new(command::PROJECTION_BUILD, json!({}));
    ok(&d.send(&build), "first build")?;
    let page = home.join("knowledge/projection/Index.md");
    let generated = std::fs::read_to_string(&page)?;
    std::fs::write(&page, TITLE)?;
    let before = ledger(&d)?;
    let lost = send_and_kill(&mut d, &build, point, true)?;
    assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");

    d = Daemon::start(&home, &[])?;
    assert_clean(&d, &format!("{at} after restart"))?;
    assert_eq!(std::fs::read_to_string(&page)?, TITLE, "{at}");
    let found = ledger(&d)?;
    assert_eq!(found != before, after_commit(point), "{at}: {found:?}");
    let retried = ok(&d.send(&build), &format!("{at} retry"))?;
    assert_eq!(
        (&retried["edits_kept"], &retried["written"]),
        (&json!(1), &json!(1)),
        "{at}: {retried}"
    );
    assert_eq!(std::fs::read_to_string(&page)?, generated, "{at}");
    let after = ledger(&d)?;
    assert_eq!(after.len(), before.len() + 1, "{at}");
    if after_commit(point) {
        assert_eq!(after, found, "{at}: the retry kept it again");
    }
    let edits = Request::new(command::PROJECTION_EDITS, json!({}));
    let edits = ok(&d.send(&edits), &at)?;
    let edit = &edits["edits"][0]["projection_edit_id"];
    let show = Request::new(
        command::PROJECTION_EDIT,
        json!({ "projection_edit_id": edit }),
    );
    assert_eq!(ok(&d.send(&show), &at)?["text"], TITLE, "{at}");
    // a build with nothing to keep clears the page moved aside
    ok(&d.send(&build), &at)?;
    assert_clean(&d, &format!("{at} at the end"))?;

    d.kill9()?;
    let mut found = files_under(&home)?;
    let log = d.lines.iter().collect::<Vec<_>>().join("\n");
    found.push(("the log".into(), log.into_bytes()));
    for (path, bytes) in found {
        let held = bytes.windows(TITLE.len()).any(|w| w == TITLE.as_bytes());
        assert!(!held, "{at}: the words are in {}", path.display());
    }
    Ok(())
}

/// Runs `rikurid` with `args` on `home`. With a `step` it is killed with
/// SIGKILL just before its change number `step` to the disk; `None` if it
/// had finished before that.
fn once(home: &Path, args: &[&OsStr], step: Option<usize>) -> TestResult<Option<Output>> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rikurid"));
    cmd.arg("--home")
        .arg(home)
        .args(args)
        .env_remove("RIKURI_CRASH_AT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(step) = step {
        cmd.env("RIKURI_STOP_AT_STEP", step.to_string());
    }
    let mut child = cmd.spawn()?;
    // it writes one line when it stops, and its errors and exit close the pipe
    let mut first = String::new();
    BufReader::new(child.stderr.as_mut().ok_or("no stderr pipe")?).read_line(&mut first)?;
    if first == "RIKURI_STOPPED\n" {
        child.kill()?;
        child.wait()?;
        return Ok(None);
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(format!("{args:?}: {first}{out:?}").into());
    }
    Ok(Some(out))
}

/// T01.14 for S01.10 and S01.11: SIGKILL before each change a backup and a
/// restore make to the disk. A backup is either complete or not there, and a
/// home too; the next try works without help.
#[test]
fn s01_10_kill_9_at_every_step_of_a_backup_and_a_restore() -> TestResult {
    let dir = scratch()?;
    let (home, stick) = (dir.path().join("home"), dir.path().join("stick"));
    let spare = dir.path().join("spare");
    std::fs::create_dir(&stick)?;
    let put = |n: usize| {
        Request::new(
            command::CONTENT_PUT,
            json!({"text": format!("{TITLE} {n}")}),
        )
        .with_idempotency_key(&format!("backup-put-{n}"))
    };
    let d = Daemon::start(&home, &[])?;
    ok(
        &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
        "init",
    )?;
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("backup-space");
    ok(&d.send(&space), "space")?;
    let forgotten = ok(&d.send(&put(0)), "put")?;
    let kept = ok(&d.send(&put(1)), "put")?;
    let claim = Request::new(
        command::CLAIM_CREATE,
        json!({"text": TITLE, "claim_type": "fact"}),
    )
    .with_idempotency_key("backup-claim");
    let claim = json!({"claim_id": ok(&d.send(&claim), "claim")?["claim_id"]});
    drop(d);
    let [backup, restore, verify] = ["backup", "restore", "--verify"].map(OsStr::new);
    let key = ["key", "save"].map(OsStr::new);
    once(&home, &[key[0], key[1], spare.as_os_str()], None)?;
    let finished = || -> TestResult<Vec<PathBuf>> {
        let mut found = vec![];
        for entry in std::fs::read_dir(&stick)? {
            let path = entry?.path();
            if path.is_dir() && path.extension().is_none() {
                found.push(path);
            }
        }
        found.sort();
        Ok(found)
    };
    let check = |dir: &Path| {
        let args = [restore, verify, dir.as_os_str(), spare.as_os_str()];
        once(&home, &args, None)
    };

    // Killed between writing the list and remembering its mark, the home does
    // not recognise the folder, and asks. That never happens at the first step.
    let save = |step| {
        let (plain, same) = ([backup, stick.as_os_str()], OsStr::new("--same"));
        once(&home, &plain, Some(step)).or_else(|e| {
            assert!(step > 0 && e.to_string().contains("or a copy of it"), "{e}");
            once(&home, &[backup, same, stick.as_os_str()], Some(step))
        })
    };

    let mut killed = 0;
    while save(killed)?.is_none() {
        killed += 1;
        assert!(killed < 200, "a backup never finishes");
        for dir in finished()? {
            check(&dir)?;
        }
    }
    // record twice, database, content, manifest: each made, filled, renamed
    assert!(killed > 10, "a backup has only {killed} steps");
    let first = finished()?.first().cloned().ok_or("no backup")?;
    assert_eq!(finished()?.len(), 1);
    assert_eq!(std::fs::read_dir(&stick)?.count(), 2, "something was left");

    // and once more, now that the home knows the folder
    let mut killed = 0;
    while save(killed)?.is_none() {
        killed += 1;
        assert!(killed < 200, "a second backup never finishes");
    }
    assert_eq!(finished()?.len(), 2);

    let mut d = Daemon::start(&home, &[])?;
    let forget = Request::new(
        command::CONTENT_FORGET,
        json!({"deletion_unit_id": forgotten["deletion_unit_id"]}),
    )
    .with_idempotency_key("backup-forget");
    // the folder is known, once, and told
    let said = ok(&d.send(&forget), "forget")?;
    assert_eq!(said.get("backups_behind"), None, "{said}");
    let forget = Request::new(command::CLAIM_FORGET, claim.clone())
        .with_idempotency_key("backup-forget-claim");
    ok(&d.send(&forget), "forget")?;
    d.kill9()?;
    let show = |r: &Value| {
        Request::new(
            command::CONTENT_SHOW,
            json!({"content_id": r["content_id"]}),
        )
    };

    let args = [restore, first.as_os_str(), spare.as_os_str()];
    std::fs::remove_dir_all(&home)?;
    let mut killed = 0;
    loop {
        let done = once(&home, &args, Some(killed))?.is_some();
        if home.exists() {
            let d = Daemon::start(&home, &[])?;
            let at = format!("restore killed at step {killed}");
            assert_clean(&d, &at)?;
            assert_eq!(code(&d.send(&show(&forgotten))), "invalid_state", "{at}");
            let claim = Request::new(command::CLAIM_SHOW, claim.clone());
            assert_eq!(code(&d.send(&claim)), "not_found", "{at}");
            ok(&d.send(&show(&kept)), &at)?;
            drop(d);
            std::fs::remove_dir_all(&home)?;
        }
        if done {
            break;
        }
        killed += 1;
        assert!(killed < 200, "a restore never finishes");
        // every other time on top of what the kill left
        if killed % 2 == 0 {
            once(&home, &args, None)?;
            assert!(!home.with_file_name("home.restoring").exists());
            std::fs::remove_dir_all(&home)?;
        }
    }
    // directory, marker, database, key, forget, text, name, marker again
    assert!(killed >= 8, "a restore has only {killed} steps");
    // and while the next one clears away what a kill left
    for n in 0..5 {
        assert!(once(&home, &args, Some(killed - 2))?.is_none());
        assert!(once(&home, &args, Some(n))?.is_none());
        once(&home, &args, None)?;
        std::fs::remove_dir_all(&home)?;
    }
    assert!(!home.with_file_name("home.restoring").exists());
    Ok(())
}

/// T01.10 with a crash: a forget cut short at any point after its commit
/// still reaches the backups, at the next start.
#[test]
fn s01_10_kill_9_at_every_point_of_a_forget_and_backups_still_learn_of_it() -> TestResult {
    let text = json!({ "text": TITLE });
    let claim = json!({"text": TITLE, "claim_type": "fact"});
    let kinds = [
        (
            [
                command::CONTENT_PUT,
                command::CONTENT_FORGET,
                command::CONTENT_SHOW,
            ],
            ["deletion_unit_id", "content_id", "invalid_state"],
            text,
        ),
        (
            [
                command::CLAIM_CREATE,
                command::CLAIM_FORGET,
                command::CLAIM_SHOW,
            ],
            ["claim_id", "claim_id", "not_found"],
            claim,
        ),
    ];
    let points = CrashPoint::ALL.iter();
    let cells = points.flat_map(|p| kinds.iter().map(move |k| (*p, k)));
    for (point, ([put, forget, show], [unit, id, gone], params)) in cells {
        let at = format!("{point}@{forget}");
        let dir = scratch()?;
        let (home, stick) = (dir.path().join("home"), dir.path().join("stick"));
        let spare = dir.path().join("spare");
        std::fs::create_dir(&stick)?;
        let d = Daemon::start(&home, &[])?;
        ok(
            &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
            "init",
        )?;
        let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
            .with_idempotency_key("backup-space");
        ok(&d.send(&space), "space")?;
        let put = Request::new(put, params.clone()).with_idempotency_key("backup-put");
        let stored = ok(&d.send(&put), "put")?;
        drop(d);
        let [key, save, backup, restore] = ["key", "save", "backup", "restore"].map(OsStr::new);
        once(&home, &[key, save, spare.as_os_str()], None)?;
        once(&home, &[backup, stick.as_os_str()], None)?;

        let mut d = Daemon::start(&home, &[("RIKURI_CRASH_AT", &at)])?;
        let forget = Request::new(forget, json!({*unit: stored[unit]}))
            .with_idempotency_key("backup-forget");
        send_and_kill(&mut d, &forget, point, true)?;
        drop(Daemon::start(&home, &[])?);
        std::fs::remove_dir_all(&home)?;

        let made = std::fs::read_dir(&stick)?
            .filter_map(|e| Some(e.ok()?.path()))
            .find(|p| p.is_dir())
            .ok_or("no backup")?;
        once(&home, &[restore, made.as_os_str(), spare.as_os_str()], None)?;
        let d = Daemon::start(&home, &[])?;
        assert_clean(&d, &at)?;
        let shown = code(&d.send(&Request::new(show, json!({*id: stored[id]}))));
        let expected = if after_commit(point) { gone } else { &"" };
        assert_eq!(shown, *expected, "{at}");
    }
    Ok(())
}

/// Review round 1, I1: a backup into a folder that lost its record, killed at
/// any step, leaves no record that an older backup's restore trusts wrongly.
#[test]
fn s01_10_kill_9_while_a_record_is_begun_again_brings_nothing_back() -> TestResult {
    for damaged in [false, true] {
        let mut killed = 0;
        loop {
            let dir = scratch()?;
            let (home, stick) = (dir.path().join("home"), dir.path().join("stick"));
            let spare = dir.path().join("spare");
            std::fs::create_dir(&stick)?;
            let d = Daemon::start(&home, &[])?;
            ok(
                &d.send(&Request::new(command::SYSTEM_INIT, json!({}))),
                "init",
            )?;
            let write = |cmd: &str, params: Value| {
                ok(
                    &d.send(&Request::new(cmd, params).with_idempotency_key(&format!("k-{cmd}"))),
                    cmd,
                )
            };
            write(command::SPACE_CREATE, json!({"name": "P"}))?;
            let stored = write(command::CONTENT_PUT, json!({"text": TITLE}))?;
            drop(d);
            let [key, save, backup, restore] = ["key", "save", "backup", "restore"].map(OsStr::new);
            once(&home, &[key, save, spare.as_os_str()], None)?;
            once(&home, &[backup, stick.as_os_str()], None)?;
            let made = std::fs::read_dir(&stick)?
                .filter_map(|e| Some(e.ok()?.path()))
                .find(|p| p.is_dir())
                .ok_or("no backup")?;
            let d = Daemon::start(&home, &[])?;
            let unit = json!({"deletion_unit_id": stored["deletion_unit_id"]});
            let forget =
                Request::new(command::CONTENT_FORGET, unit).with_idempotency_key("k-forget");
            ok(&d.send(&forget), "forget")?;
            drop(d);
            let record = stick.join("forgotten.rikuri");
            if damaged {
                std::fs::write(&record, "junk")?;
            } else {
                std::fs::remove_file(&record)?;
            }
            let done = once(&home, &[backup, stick.as_os_str()], Some(killed))?.is_some();
            std::fs::remove_dir_all(&home)?;
            // refused is fine; brought back is not
            let args = [restore, made.as_os_str(), spare.as_os_str()];
            let restored = once(&home, &args, None);
            assert!(
                restored.is_ok() || !done,
                "a finished backup left no record"
            );
            if restored.is_ok() {
                let d = Daemon::start(&home, &[])?;
                let show = json!({"content_id": stored["content_id"]});
                let shown = code(&d.send(&Request::new(command::CONTENT_SHOW, show)));
                assert_eq!(shown, "invalid_state", "killed at step {killed}, {damaged}");
            }
            if done {
                break;
            }
            killed += 1;
        }
        assert!(killed > 8);
    }
    Ok(())
}
