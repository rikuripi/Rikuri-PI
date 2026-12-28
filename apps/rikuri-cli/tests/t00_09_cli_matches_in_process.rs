//! T00.09 (Stage Plan): CLI → kernel → repository → ledger as one real
//! path, and the CLI and in-process adapters pass the same JSON and error
//! contract. Two kernels get identical deterministic seams (sequential IDs,
//! a fixed clock): one is served over the real socket to the real `rikuri`
//! binary, the other is called in-process. Every step must give a
//! byte-identical response envelope and the same exit code.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use rikuri_api::payload::{self, PayloadFile};
use rikuri_api::{Request, command};
use rikuri_import::{ChatGpt, Markdown};
use rikuri_testkit::chatgpt;
use rikuri_testkit::importers::ToyChat;
use rikuri_testkit::markdown::VAULT;
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};
use rikurid::crash::NoCrash;
use rikurid::{Idempotency, Kernel, KernelConfig, server};
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Someone a grant is for; nobody by that ID exists.
const FRIEND: &str = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn deterministic() -> KernelConfig {
    KernelConfig {
        ids: Box::new(FixtureIds::sequential(T0)),
        clock: Box::new(FixtureClock::fixed(T0_TIME)),
        crash: Box::new(NoCrash),
        idempotency: Idempotency::Enforced,
    }
}

/// Serves a deterministic kernel on `socket` from its own thread.
fn start_daemon(home: PathBuf, socket: PathBuf) -> TestResult {
    let ready = socket.clone();
    std::thread::spawn(move || {
        let Ok(kernel) = Kernel::open(&home, deterministic()) else {
            return;
        };
        let kernel = kernel.with_importers(vec![
            Box::new(ToyChat),
            Box::new(ChatGpt),
            Box::new(Markdown),
        ]);
        let Ok(listener) = server::bind(&socket) else {
            return;
        };
        let _ = server::serve(&kernel, &listener, &mut std::io::sink());
    });
    let start = Instant::now();
    while !ready.exists() {
        if start.elapsed() > Duration::from_secs(10) {
            return Err("daemon socket never appeared".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// One step: the CLI arguments, the request the CLI should send for them,
/// and optional standard input (for `rikuri raw`).
struct Step {
    args: Vec<String>,
    request: Request,
    /// What follows the request: the files of an import or an artifact.
    payload: Vec<u8>,
    stdin: Option<String>,
}

fn step(args: &[&str], request: Request) -> Step {
    Step {
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        request,
        payload: vec![],
        stdin: None,
    }
}

fn raw(envelope: Value) -> TestResult<Step> {
    Ok(Step {
        args: vec!["raw".into()],
        request: serde_json::from_value(envelope.clone())?,
        payload: vec![],
        stdin: Some(envelope.to_string()),
    })
}

/// Runs the real `rikuri` binary; returns its stdout line and exit code.
fn run_cli(socket: &Path, s: &Step) -> TestResult<(String, i32)> {
    let output = output_of(socket, s)?;
    let out = String::from_utf8(output.stdout)?.trim_end().to_owned();
    Ok((out, output.status.code().unwrap_or(-1)))
}

fn output_of(socket: &Path, s: &Step) -> TestResult<std::process::Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rikuri"));
    cmd.arg("--socket").arg(socket).args(&s.args);
    Ok(match &s.stdin {
        None => cmd.output()?,
        Some(text) => {
            use std::io::Write;
            let mut child = cmd
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(text.as_bytes())?;
            }
            child.wait_with_output()?
        }
    })
}

/// Compares one step through both adapters; returns the CLI's response.
fn same(socket: &Path, inproc: &Kernel, s: &Step) -> TestResult<Value> {
    let (cli_out, cli_code) = run_cli(socket, s)?;
    let response = inproc.handle_with(&s.request, &s.payload);
    let expected = serde_json::to_string(&response)?;
    assert_eq!(
        cli_out,
        expected,
        "envelopes differ for `rikuri {}`",
        s.args.join(" ")
    );
    assert_eq!(
        cli_code,
        i32::from(response.exit_code()),
        "exit codes differ for `rikuri {}`",
        s.args.join(" ")
    );
    Ok(serde_json::from_str(&cli_out)?)
}

fn str_at<'a>(v: &'a Value, field: &str) -> &'a str {
    v["result"][field].as_str().unwrap_or_default()
}

fn u64_at(v: &Value, field: &str) -> u64 {
    v["result"][field].as_u64().unwrap_or_default()
}

#[test]
fn cli_and_in_process_adapters_give_the_same_envelopes() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let title = "T00.09 marker 5c1e";

    // before init: a read works, a write is refused
    same(
        &socket,
        &inproc,
        &step(
            &["state", "show"],
            Request::new(command::STATE_SHOW, json!({})),
        ),
    )
    .unwrap();
    let early = same(
        &socket,
        &inproc,
        &step(
            &[
                "task",
                "create",
                "--title",
                title,
                "--idempotency-key",
                "key-create-0001",
            ],
            Request::new(command::TASK_CREATE, json!({"title": title}))
                .with_idempotency_key("key-create-0001"),
        ),
    )
    .unwrap();
    assert_eq!(early["error"]["code"], "not_initialized", "{early}");

    same(
        &socket,
        &inproc,
        &step(&["init"], Request::new(command::SYSTEM_INIT, json!({}))),
    )
    .unwrap();

    let create = |t: &str| {
        step(
            &[
                "task",
                "create",
                "--title",
                t,
                "--idempotency-key",
                "key-create-0001",
            ],
            Request::new(command::TASK_CREATE, json!({"title": t}))
                .with_idempotency_key("key-create-0001"),
        )
    };
    let created = same(&socket, &inproc, &create(title)).unwrap();
    assert_eq!(created["ok"], true, "{created}");
    let replay = same(&socket, &inproc, &create(title)).unwrap();
    assert_eq!(replay["replayed"], true, "{replay}");
    let conflict = same(&socket, &inproc, &create("another title")).unwrap();
    assert_eq!(
        conflict["error"]["code"], "idempotency_conflict",
        "{conflict}"
    );
    // `--privacy` reaches the request as `privacy_class`
    let private = same(
        &socket,
        &inproc,
        &step(
            &[
                "task",
                "create",
                "--title",
                "a private one",
                "--privacy",
                "private",
                "--idempotency-key",
                "key-create-0002",
            ],
            Request::new(
                command::TASK_CREATE,
                json!({"title": "a private one", "privacy_class": "private"}),
            )
            .with_idempotency_key("key-create-0002"),
        ),
    )
    .unwrap();
    assert_eq!(private["ok"], true, "{private}");

    let task = str_at(&created, "task_id").to_owned();
    let version = u64_at(&created, "version").to_string();
    let started = same(
        &socket,
        &inproc,
        &step(
            &[
                "task",
                "start",
                "--task",
                &task,
                "--expected-version",
                &version,
                "--idempotency-key",
                "key-start-00001",
            ],
            Request::new(
                command::TASK_START,
                json!({"task_id": task, "expected_version": u64_at(&created, "version")}),
            )
            .with_idempotency_key("key-start-00001"),
        ),
    )
    .unwrap();
    assert_eq!(started["ok"], true, "{started}");
    let run = str_at(&started, "run_id").to_owned();

    let stale = same(
        &socket,
        &inproc,
        &step(
            &[
                "task",
                "start",
                "--task",
                &task,
                "--expected-version",
                "1",
                "--idempotency-key",
                "key-start-00002",
            ],
            Request::new(
                command::TASK_START,
                json!({"task_id": task, "expected_version": 1}),
            )
            .with_idempotency_key("key-start-00002"),
        ),
    )
    .unwrap();
    assert!(stale["ok"] == false, "{stale}");

    let v = u64_at(&started, "version");
    let stepped = same(
        &socket,
        &inproc,
        &step(
            &[
                "task",
                "step",
                "--task",
                &task,
                "--run",
                &run,
                "--expected-version",
                &v.to_string(),
                "--idempotency-key",
                "key-step-000001",
            ],
            Request::new(
                command::TASK_STEP,
                json!({"task_id": task, "run_id": run, "expected_version": v}),
            )
            .with_idempotency_key("key-step-000001"),
        ),
    )
    .unwrap();
    assert_eq!(stepped["ok"], true, "{stepped}");

    let v = u64_at(&stepped, "version");
    let completed = same(
        &socket,
        &inproc,
        &step(
            &[
                "task",
                "complete",
                "--task",
                &task,
                "--run",
                &run,
                "--expected-version",
                &v.to_string(),
                "--outcome",
                "succeeded",
                "--verification",
                "passed",
                "--idempotency-key",
                "key-done-000001",
            ],
            Request::new(
                command::TASK_COMPLETE,
                json!({"task_id": task, "run_id": run, "expected_version": v,
                       "outcome": "succeeded", "verification": "passed"}),
            )
            .with_idempotency_key("key-done-000001"),
        ),
    )
    .unwrap();
    assert_eq!(completed["ok"], true, "{completed}");

    // the CLI path reached the repository and the ledger
    let shown = same(
        &socket,
        &inproc,
        &step(
            &["state", "show"],
            Request::new(command::STATE_SHOW, json!({})),
        ),
    )
    .unwrap();
    assert!(
        shown.to_string().contains(title),
        "state.show lacks the task: {shown}"
    );
    // a limit below the history's length, so `--limit` must reach the request
    let last3 = same(
        &socket,
        &inproc,
        &step(
            &["ledger", "tail", "--limit", "3"],
            Request::new(command::LEDGER_TAIL, json!({"limit": 3})),
        ),
    )
    .unwrap();
    assert_eq!(
        last3["result"]["events"].as_array().map(Vec::len),
        Some(3),
        "{last3}"
    );
    // the default limit (20) covers the whole history
    let tail = same(
        &socket,
        &inproc,
        &step(
            &["ledger", "tail"],
            Request::new(command::LEDGER_TAIL, json!({"limit": 20})),
        ),
    )
    .unwrap();
    let events = tail["result"]["events"]
        .as_array()
        .map(Vec::len)
        .unwrap_or_default();
    assert!(
        events >= 7,
        "expected init, two creates, start, step, completion and verification events: {tail}"
    );
    assert!(
        !tail.to_string().contains(title),
        "the title leaked into the ledger: {tail}"
    );
    let health = same(
        &socket,
        &inproc,
        &step(
            &["system", "health"],
            Request::new(command::SYSTEM_HEALTH, json!({})),
        ),
    )
    .unwrap();
    assert_eq!(health["result"]["state"], "healthy", "{health}");

    // the error contract through `rikuri raw`
    for envelope in [
        json!({"v": 1, "command": "no.such.command", "params": {}}),
        json!({"v": 2, "command": "state.show", "params": {}}),
        json!({"v": 1, "command": "ledger.tail", "params": {"limit": 5, "grant": "all"}}),
        json!({"v": 1, "command": "task.create", "params": {"title": "no key"}}),
    ] {
        let r = same(&socket, &inproc, &raw(envelope.clone()).unwrap()).unwrap();
        assert_eq!(r["ok"], false, "{envelope} was accepted: {r}");
    }
}

/// S01.14: every knowledge subcommand, with every option it has, sends the
/// request it should and prints the kernel's own envelope.
#[test]
fn knowledge_subcommands_give_the_same_envelopes() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let n = std::cell::Cell::new(0);
    let read = |args: &[&str], cmd: &str, params: Value| {
        let r = same(&socket, &inproc, &step(args, Request::new(cmd, params))).unwrap();
        assert_eq!(r["ok"], true, "{args:?}: {r}");
        r["result"].clone()
    };
    let write = |args: &[&str], cmd: &str, params: Value| {
        n.set(n.get() + 1);
        let key = format!("cli-key-{:04}", n.get());
        let args = [args, &["--idempotency-key", &key]].concat();
        let req = Request::new(cmd, params).with_idempotency_key(&key);
        let r = same(&socket, &inproc, &step(&args, req)).unwrap();
        assert_eq!(r["ok"], true, "{args:?}: {r}");
        r["result"].clone()
    };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    read(&["init"], command::SYSTEM_INIT, json!({}));

    // before there is a space
    let early = same(
        &socket,
        &inproc,
        &step(
            &[
                "concept",
                "create",
                "--label",
                "x",
                "--idempotency-key",
                "early-key-01",
            ],
            Request::new(command::CONCEPT_CREATE, json!({"label": "x"}))
                .with_idempotency_key("early-key-01"),
        ),
    )
    .unwrap();
    assert_eq!(early["error"]["code"], "invalid_state", "{early}");

    write(
        &["space", "create", "--name", "Mine"],
        command::SPACE_CREATE,
        json!({"name": "Mine"}),
    );
    let shown = read(&["space", "show"], command::SPACE_SHOW, json!({}));
    assert_eq!(shown["space"]["name"], "Mine");

    let a = write(
        &[
            "concept",
            "create",
            "--label",
            "tea",
            "--language",
            "en",
            "--candidate",
            "--privacy",
            "private",
        ],
        command::CONCEPT_CREATE,
        json!({"label": "tea", "language": "en", "candidate": true, "privacy_class": "private"}),
    );
    assert_eq!(a["status"], "candidate");
    let a = text(&a["concept_id"]);
    let b = write(
        &["concept", "create", "--label", "drinks"],
        command::CONCEPT_CREATE,
        json!({"label": "drinks"}),
    );
    let b = text(&b["concept_id"]);
    write(
        &["concept", "accept", "--concept", &a],
        command::CONCEPT_ACCEPT,
        json!({"concept_id": a}),
    );
    for (word, cmd) in [
        ("deprecate", command::CONCEPT_DEPRECATE),
        ("accept", command::CONCEPT_ACCEPT),
    ] {
        write(
            &["concept", word, "--concept", &a],
            cmd,
            json!({"concept_id": a}),
        );
    }
    write(
        &[
            "concept",
            "alias",
            "--concept",
            &a,
            "--alias",
            "thé",
            "--language",
            "fr",
        ],
        command::CONCEPT_ALIAS,
        json!({"concept_id": a, "alias": "thé", "language": "fr"}),
    );
    write(
        &["concept", "merge", "--from", &a, "--into", &b],
        command::CONCEPT_MERGE,
        json!({"from": a, "into": b}),
    );
    write(
        &["concept", "unmerge", "--concept", &a],
        command::CONCEPT_UNMERGE,
        json!({"concept_id": a}),
    );
    let shown = read(
        &["concept", "show", "--concept", &a],
        command::CONCEPT_SHOW,
        json!({"concept_id": a}),
    );
    assert_eq!(shown["aliases"][0]["language"], "fr");
    // the default limit, then one that must reach the request
    let found = read(
        &["concept", "find", "--text", "thé"],
        command::CONCEPT_FIND,
        json!({"text": "thé"}),
    );
    assert_eq!(found["concepts"][0]["id"], json!(a));
    read(
        &["concept", "find", "--text", "thé", "--limit", "1"],
        command::CONCEPT_FIND,
        json!({"text": "thé", "limit": 1}),
    );
    read(&["concept", "list"], command::CONCEPT_LIST, json!({}));
    let one = read(
        &["concept", "list", "--limit", "1"],
        command::CONCEPT_LIST,
        json!({"limit": 1}),
    );
    assert_eq!(one["truncated"], true);

    // every option, with a time before 1970
    let x = write(
        &[
            "claim",
            "create",
            "--text",
            "Tea is a drink.",
            "--type",
            "fact",
            "--about",
            &a,
            "--about",
            &b,
            "--confidence-permille",
            "900",
            "--valid-from-ms",
            "-5",
            "--valid-to-ms",
            "7",
            "--observed-at-ms",
            "-1",
            "--privacy",
            "local_only",
        ],
        command::CLAIM_CREATE,
        json!({"text": "Tea is a drink.", "claim_type": "fact", "subjects": [a, b],
               "confidence_permille": 900, "valid_from": -5, "valid_to": 7,
               "observed_at": -1, "privacy_class": "local_only"}),
    );
    assert_eq!(x["privacy_class"], "local_only");
    let x = text(&x["claim_id"]);
    let y = write(
        &[
            "claim",
            "create",
            "--text",
            "It is not.",
            "--type",
            "position",
        ],
        command::CLAIM_CREATE,
        json!({"text": "It is not.", "claim_type": "position"}),
    );
    let y = text(&y["claim_id"]);
    let r = write(
        &[
            "relation",
            "create",
            "--type",
            "contradicts",
            "--from",
            &y,
            "--to",
            &x,
            "--strength-permille",
            "10",
            "--valid-from-ms",
            "-2",
            "--valid-to-ms",
            "3",
            "--privacy",
            "secret",
        ],
        command::RELATION_CREATE,
        json!({"relation_type": "contradicts", "from": y, "to": x, "strength_permille": 10,
               "valid_from": -2, "valid_to": 3, "privacy_class": "secret"}),
    );
    let r = text(&r["relation_id"]);
    let shown = read(
        &["claim", "show", "--claim", &x],
        command::CLAIM_SHOW,
        json!({"claim_id": x}),
    );
    assert_eq!(shown["claim"]["valid_from"], -5);
    assert_eq!(shown["opposing"][0]["claim"]["id"], json!(y));
    read(&["claim", "list"], command::CLAIM_LIST, json!({}));
    let about = read(
        &["claim", "list", "--about", &a, "--limit", "1"],
        command::CLAIM_LIST,
        json!({"concept_id": a, "limit": 1}),
    );
    assert_eq!(about["claims"][0]["id"], json!(x));
    write(
        &[
            "relation",
            "review",
            "--relation",
            &r,
            "--decision",
            "reject",
        ],
        command::RELATION_REVIEW,
        json!({"relation_id": r, "decision": "reject"}),
    );
    let shown = read(
        &["relation", "show", "--relation", &r],
        command::RELATION_SHOW,
        json!({"relation_id": r}),
    );
    assert_eq!(shown["relation"]["status"], "rejected");
    let fixed = write(
        &[
            "relation",
            "correct",
            "--relation",
            &r,
            "--strength-permille",
            "20",
            "--valid-from-ms",
            "-9",
            "--valid-to-ms",
            "9",
        ],
        command::RELATION_CORRECT,
        json!({"relation_id": r, "strength_permille": 20, "valid_from": -9, "valid_to": 9}),
    );
    let r = text(&fixed["relation_id"]);
    write(
        &[
            "relation",
            "correct",
            "--relation",
            &r,
            "--clear",
            "valid_from",
            "--clear",
            "valid_to",
        ],
        command::RELATION_CORRECT,
        json!({"relation_id": r, "clear": ["valid_from", "valid_to"]}),
    );
    read(
        &["relation", "list", "--of", &x],
        command::RELATION_LIST,
        json!({"of": x}),
    );
    read(
        &["relation", "list", "--of", &x, "--limit", "1"],
        command::RELATION_LIST,
        json!({"of": x, "limit": 1}),
    );
    write(
        &[
            "grant",
            "create",
            "--recipient-kind",
            "agent",
            "--recipient",
            FRIEND,
            "--object",
            &x,
            "--object",
            &a,
            "--use",
            "read",
            "--use",
            "history",
            "--expires-at-ms",
            "9000000000000",
        ],
        command::GRANT_CREATE,
        json!({"recipient_kind": "agent", "recipient": FRIEND, "objects": [x, a],
               "uses": ["read", "history"], "expires_at": 9_000_000_000_000_i64,
               "until_revoked": false}),
    );
    let g = write(
        &[
            "grant",
            "create",
            "--recipient-kind",
            "person",
            "--recipient",
            FRIEND,
            "--object",
            &y,
            "--use",
            "export",
            "--until-revoked",
        ],
        command::GRANT_CREATE,
        json!({"recipient_kind": "person", "recipient": FRIEND, "objects": [y],
               "uses": ["export"], "until_revoked": true}),
    );
    let g = text(&g["grant_id"]);
    write(
        &["grant", "revoke", "--grant", &g],
        command::GRANT_REVOKE,
        json!({"grant_id": g}),
    );
    let grants = read(&["grant", "list"], command::GRANT_LIST, json!({}));
    assert_eq!(grants["grants"][1]["id"], json!(g));
    let first = text(&grants["grants"][0]["id"]);
    let next = read(
        &["grant", "list", "--after", &first, "--limit", "1"],
        command::GRANT_LIST,
        json!({"after": first, "limit": 1}),
    );
    assert_eq!(next["grants"], json!([grants["grants"][1]]));
    write(
        &["claim", "supersede", "--old", &x, "--new", &y],
        command::CLAIM_SUPERSEDE,
        json!({"old_claim_id": x, "new_claim_id": y}),
    );
    write(
        &["claim", "forget", "--claim", &y],
        command::CLAIM_FORGET,
        json!({"claim_id": y}),
    );
    write(
        &["concept", "forget", "--concept", &a],
        command::CONCEPT_FORGET,
        json!({"concept_id": a}),
    );
    let health = read(&["system", "health"], command::SYSTEM_HEALTH, json!({}));
    assert_eq!(health["state"], "healthy", "{health}");
}

/// Encrypted content (S01.01): the text goes in on standard input, byte for
/// byte, and comes back the same. The two homes have different random keys,
/// and no answer depends on them.
#[test]
fn content_subcommands_give_the_same_envelopes() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let run = |s: &Step| same(&socket, &inproc, s).unwrap();
    run(&step(
        &["init"],
        Request::new(command::SYSTEM_INIT, json!({})),
    ));
    run(&step(
        &[
            "space",
            "create",
            "--name",
            "P",
            "--idempotency-key",
            "key-space-0001",
        ],
        Request::new(command::SPACE_CREATE, json!({"name": "P"}))
            .with_idempotency_key("key-space-0001"),
    ));
    let text = "  two lines,\n\tkept as given \u{1f512}\n";
    let put = |text: &str| {
        let mut s = step(
            &[
                "content",
                "put",
                "--privacy",
                "private",
                "--idempotency-key",
                "key-put-000001",
            ],
            Request::new(
                command::CONTENT_PUT,
                json!({"text": text, "privacy_class": "private"}),
            )
            .with_idempotency_key("key-put-000001"),
        );
        s.stdin = Some(text.to_owned());
        s
    };
    let stored = run(&put(text));
    assert_eq!(stored["ok"], true, "{stored}");
    assert_eq!(run(&put(text))["replayed"], true);
    // even one missing newline is another text
    let other = run(&put(text.trim_end()));
    assert_eq!(other["error"]["code"], "idempotency_conflict", "{other}");
    let content = str_at(&stored, "content_id").to_owned();
    let unit = str_at(&stored, "deletion_unit_id").to_owned();
    let show = step(
        &["content", "show", "--content", &content],
        Request::new(command::CONTENT_SHOW, json!({"content_id": content})),
    );
    assert_eq!(str_at(&run(&show), "text"), text);
    let forgotten = run(&step(
        &[
            "content",
            "forget",
            "--unit",
            &unit,
            "--idempotency-key",
            "key-forget-001",
        ],
        Request::new(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}))
            .with_idempotency_key("key-forget-001"),
    ));
    assert_eq!(forgotten["result"]["erased"], true, "{forgotten}");
    assert_eq!(run(&show)["error"]["code"], "invalid_state");
}

/// Ideas (S01.02): every subcommand and option, with the words on standard
/// input, against the request it stands for.
#[test]
fn idea_subcommands_give_the_same_envelopes() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let run = |args: &[&str], req: Request, text: Option<&str>| {
        let mut s = step(args, req);
        s.stdin = text.map(str::to_owned);
        let r = same(&socket, &inproc, &s).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r
    };
    run(
        &["init"],
        Request::new(command::SYSTEM_INIT, json!({})),
        None,
    );
    let key = "key-idea-space";
    run(
        &["space", "create", "--name", "P", "--idempotency-key", key],
        Request::new(command::SPACE_CREATE, json!({"name": "P"})).with_idempotency_key(key),
        None,
    );
    let words = "  a kite,\n\tas given \u{1f512}\n";
    let key = "key-idea-0001";
    let kite = run(
        &[
            "idea",
            "capture",
            "--privacy",
            "private",
            "--idempotency-key",
            key,
        ],
        Request::new(
            command::IDEA_CAPTURE,
            json!({"text": words, "privacy_class": "private"}),
        )
        .with_idempotency_key(key),
        Some(words),
    );
    let kite = str_at(&kite, "idea_id").to_owned();
    // the words are all it takes
    let key = "key-idea-0002";
    let plain = run(
        &["idea", "capture", "--idempotency-key", key],
        Request::new(
            command::IDEA_CAPTURE,
            json!({"text": "b", "privacy_class": null}),
        )
        .with_idempotency_key(key),
        Some("b"),
    );
    assert_eq!(plain["result"]["privacy_class"], "local_only");
    let key = "key-idea-0003";
    run(
        &[
            "idea",
            "mark",
            "--idea",
            &kite,
            "--state",
            "exploring",
            "--idempotency-key",
            key,
        ],
        Request::new(
            command::IDEA_MARK,
            json!({"idea_id": kite, "state": "exploring"}),
        )
        .with_idempotency_key(key),
        None,
    );
    let shown = run(
        &["idea", "show", "--idea", &kite],
        Request::new(command::IDEA_SHOW, json!({"idea_id": kite})),
        None,
    );
    assert_eq!(str_at(&shown, "text"), words);
    let list = |args: &[&str], params: Value| {
        let args = [&["idea", "list"], args].concat();
        let r = run(&args, Request::new(command::IDEA_LIST, params), None);
        r["result"]["ideas"].as_array().unwrap().len()
    };
    assert_eq!(list(&[], json!({"limit": 50})), 2);
    let params = json!({"limit": 5, "after": kite, "state": "captured"});
    let args = ["--state", "captured", "--after", &kite, "--limit", "5"];
    assert_eq!(list(&args, params), 1);
}

/// Artifacts (S01.02): saving and listing are the same through both adapters.
/// Copying prints the same envelope with the bytes in a file instead, made
/// for the owner alone, and overwrites nothing.
#[test]
fn an_artifact_goes_in_and_comes_back_out() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let run = |s: &Step| {
        let r = same(&socket, &inproc, s).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r
    };
    run(&step(
        &["init"],
        Request::new(command::SYSTEM_INIT, json!({})),
    ));
    let key = "key-file-space";
    run(&step(
        &["space", "create", "--name", "P", "--idempotency-key", key],
        Request::new(command::SPACE_CREATE, json!({"name": "P"})).with_idempotency_key(key),
    ));
    let bytes: Vec<u8> = (0..=255).chain(*b"\r\n\0").collect();
    let source = dir.path().join("a report.pdf");
    std::fs::write(&source, &bytes).unwrap();
    let save = |options: &[&str], class: Value, key: &str| {
        let from = source.to_str().unwrap();
        let args = [
            &["artifact", "save", from, "--idempotency-key", key],
            options,
        ]
        .concat();
        let file = PayloadFile {
            path: "a report.pdf".into(),
            bytes: &bytes,
        };
        let sent = payload::join(&[file]).unwrap();
        let params = json!({ "privacy_class": class });
        let mut req = Request::new(command::ARTIFACT_SAVE, params).with_idempotency_key(key);
        req.payload_bytes = Some(sent.len().try_into().unwrap());
        let mut s = step(&args, req);
        s.payload = sent;
        run(&s)
    };
    let made = save(&["--privacy", "private"], json!("private"), "key-file-0001");
    let id = str_at(&made, "artifact_id").to_owned();
    let plain = save(&[], Value::Null, "key-file-0002");
    assert_eq!(plain["result"]["privacy_class"], "local_only");
    let list = |args: &[&str], params: Value| {
        let args = [&["artifact", "list"], args].concat();
        let r = run(&step(&args, Request::new(command::ARTIFACT_LIST, params)));
        r["result"]["artifacts"].as_array().unwrap().len()
    };
    assert_eq!(list(&[], json!({"limit": 50})), 2);
    let args = ["--after", &id, "--limit", "5"];
    assert_eq!(list(&args, json!({"limit": 5, "after": id})), 1);

    // the original is not needed any more
    std::fs::remove_file(&source).unwrap();
    let copy = |id: &str, to: &Path| {
        let to = to.to_str().unwrap();
        let args = ["artifact", "copy", "--artifact", id, "--to", to];
        let (out, code) = run_cli(&socket, &step(&args, Request::new("", json!({})))).unwrap();
        (serde_json::from_str::<Value>(&out).unwrap(), code)
    };
    let to = dir.path().join("copy.pdf");
    let (said, code) = copy(&id, &to);
    assert_eq!(code, 0, "{said}");
    assert_eq!(std::fs::read(&to).unwrap(), bytes);
    let mode = std::fs::metadata(&to).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let read = Request::new(command::ARTIFACT_READ, json!({"artifact_id": id}));
    let mut expected = serde_json::to_value(inproc.handle(&read)).unwrap();
    let fields = expected["result"].as_object_mut().unwrap();
    assert!(fields.remove("base64").unwrap().is_string());
    fields.insert("copied_to".into(), json!(to.to_str().unwrap()));
    assert_eq!(said, expected);

    // what is there stays, also when it is a link to nothing
    std::fs::write(&to, "mine").unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(dir.path().join("elsewhere"), &link).unwrap();
    for to in [&to, &link, &dir.path().join("no-folder/copy")] {
        let (said, code) = copy(&id, to);
        assert_eq!(code, 3, "{said}");
        assert_eq!(said["error"]["code"], "invalid_request");
        assert!(!said.to_string().contains("base64"), "{said}");
    }
    assert_eq!(std::fs::read(&to).unwrap(), b"mine");
    assert!(!dir.path().join("elsewhere").exists());

    // neither an unknown artifact nor a forgotten one makes a file
    let unit = str_at(&made, "deletion_unit_id");
    let key = "key-file-0003";
    run(&step(
        &[
            "content",
            "forget",
            "--unit",
            unit,
            "--idempotency-key",
            key,
        ],
        Request::new(command::CONTENT_FORGET, json!({"deletion_unit_id": unit}))
            .with_idempotency_key(key),
    ));
    let to = dir.path().join("nothing");
    let (said, code) = copy(&id, &to);
    assert_eq!(
        (said["error"]["code"].as_str(), code),
        (Some("invalid_state"), 3)
    );
    let ghost = "artifact_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let (said, code) = copy(ghost, &to);
    assert_eq!(
        (said["error"]["code"].as_str(), code),
        (Some("not_found"), 3)
    );
    assert!(!to.exists());
}

/// Sources, messages and spans (S01.02): every subcommand and option, with
/// the text on standard input, against the request it stands for.
#[test]
fn source_subcommands_give_the_same_envelopes() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let n = std::cell::Cell::new(0);
    // a write: its arguments, the command, its parameters and its text
    let write = |args: &[&str], cmd: &str, mut params: Value, text: Option<&str>| {
        n.set(n.get() + 1);
        let key = format!("key-source-{:03}", n.get());
        let args: Vec<&str> = [args, &["--idempotency-key", &key]].concat();
        if let Some(t) = text {
            params["text"] = json!(t);
        }
        let mut s = step(&args, Request::new(cmd, params).with_idempotency_key(&key));
        s.stdin = text.map(str::to_owned);
        let r = same(&socket, &inproc, &s).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r
    };
    let read = |args: &[&str], cmd: &str, params: Value| {
        let r = same(&socket, &inproc, &step(args, Request::new(cmd, params))).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r
    };
    same(
        &socket,
        &inproc,
        &step(&["init"], Request::new(command::SYSTEM_INIT, json!({}))),
    )
    .unwrap();
    let args = ["space", "create", "--name", "P"];
    write(&args, command::SPACE_CREATE, json!({"name": "P"}), None);

    let text = "  as captured,\n\t\u{1f512}\n";
    let kind = "chatgpt_conversation";
    let chat = write(
        &[
            "source",
            "capture",
            "--kind",
            kind,
            "--title",
            "T",
            "--importer",
            "chatgpt/1",
            "--captured-at-ms",
            "-5",
            "--privacy",
            "private",
        ],
        command::SOURCE_CAPTURE,
        json!({"kind": kind, "title": "T", "importer": "chatgpt/1", "captured_at": -5,
               "privacy_class": "private"}),
        Some(text),
    );
    let note = write(
        &["source", "capture", "--kind", "markdown_note"],
        command::SOURCE_CAPTURE,
        json!({"kind": "markdown_note"}),
        Some(""),
    );
    let (source, version) = (
        str_at(&chat, "source_id"),
        str_at(&chat, "source_version_id"),
    );
    let conversation = str_at(&chat, "conversation_id");
    write(
        &[
            "source",
            "update",
            "--source",
            source,
            "--title",
            "U",
            "--importer",
            "x",
            "--captured-at-ms",
            "7",
        ],
        command::SOURCE_UPDATE,
        json!({"source_id": source, "title": "U", "importer": "x", "captured_at": 7}),
        Some("later"),
    );
    read(&["source", "list"], command::SOURCE_LIST, json!({}));
    let list = read(
        &["source", "list", "--after", source, "--limit", "1"],
        command::SOURCE_LIST,
        json!({"after": source, "limit": 1}),
    );
    assert_eq!(
        list["result"]["sources"][0]["id"],
        note["result"]["source_id"]
    );
    read(
        &["source", "show", "--source", source],
        command::SOURCE_SHOW,
        json!({"source_id": source}),
    );
    let original = read(
        &["source", "read", "--version", version],
        command::SOURCE_READ,
        json!({"source_version_id": version}),
    );
    assert_eq!(str_at(&original, "text"), text);

    let ids = ["--conversation", conversation, "--version", version];
    let first = write(
        &[&["message", "add", "--role", "user"], &ids[..]].concat(),
        command::MESSAGE_ADD,
        json!({"conversation_id": conversation, "source_version_id": version, "role": "user"}),
        Some(text),
    );
    let m = str_at(&first, "message_id");
    write(
        &[
            &[
                "message",
                "add",
                "--role",
                "tool",
                "--parent",
                m,
                "--sent-at-ms",
                "-9",
            ],
            &ids[..],
        ]
        .concat(),
        command::MESSAGE_ADD,
        json!({"conversation_id": conversation, "source_version_id": version, "role": "tool",
               "parent": m, "sent_at": -9}),
        Some("next"),
    );
    read(
        &["message", "list", "--conversation", conversation],
        command::MESSAGE_LIST,
        json!({"conversation_id": conversation}),
    );
    read(
        &[
            "message",
            "list",
            "--conversation",
            conversation,
            "--after",
            "1",
            "--limit",
            "1",
        ],
        command::MESSAGE_LIST,
        json!({"conversation_id": conversation, "after": 1, "limit": 1}),
    );
    let shown = read(
        &["message", "show", "--message", m],
        command::MESSAGE_SHOW,
        json!({"message_id": m}),
    );
    assert_eq!(str_at(&shown, "text"), text);

    let span = write(
        &["span", "create", "--of", m, "--start", "2", "--end", "4"],
        command::SPAN_CREATE,
        json!({"of": m, "start": 2, "end": 4}),
        None,
    );
    let span = str_at(&span, "source_span_id");
    let passage = read(
        &["span", "show", "--span", span],
        command::SPAN_SHOW,
        json!({"source_span_id": span}),
    );
    assert_eq!(str_at(&passage, "text"), "as");
    let health = read(&["system", "health"], command::SYSTEM_HEALTH, json!({}));
    assert_eq!(health["result"]["state"], "healthy", "{health}");
}

/// S01.03: `rikuri import` sends the file itself, so the daemon opens none.
#[test]
fn an_import_is_the_same_through_both_adapters() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic())
        .unwrap()
        .with_importers(vec![
            Box::new(ToyChat),
            Box::new(ChatGpt),
            Box::new(Markdown),
        ]);
    let init = Request::new(command::SYSTEM_INIT, json!({}));
    same(&socket, &inproc, &step(&["init"], init)).unwrap();
    let params = json!({"name": "Personal"});
    let space = Request::new(command::SPACE_CREATE, params).with_idempotency_key("parity-space");
    let args = [
        "space",
        "create",
        "--name",
        "Personal",
        "--idempotency-key",
        "parity-space",
    ];
    same(&socket, &inproc, &step(&args, space)).unwrap();

    let file = dir.path().join("my export.txt");
    let import = |text: &str, more: &[&str], mut params: Value, key: &str| {
        std::fs::write(&file, text).unwrap();
        let mut args = vec!["import", "toychat", file.to_str().unwrap()];
        args.extend(more);
        args.extend(["--idempotency-key", key]);
        params["importer"] = json!("toychat");
        let mut request = Request::new(command::IMPORT_RUN, params).with_idempotency_key(key);
        let export = PayloadFile {
            path: "my export.txt".into(),
            bytes: text.as_bytes(),
        };
        let payload = payload::join(&[export]).unwrap();
        request.payload_bytes = Some(payload.len().try_into().unwrap());
        let mut s = step(&args, request);
        s.payload = payload;
        same(&socket, &inproc, &s).unwrap()
    };
    let long = "a caf\u{e9} \u{1f512} ".repeat(20_000);
    let export = format!("toychat 1\nchat a\tA\nmsg - user 1\t{long}\nend\n");
    let all = ["--privacy", "private", "--captured-at-ms", "-5"];
    let params = json!({"privacy_class": "private", "captured_at": -5});
    let first = import(&export, &all, params.clone(), "parity-import-1");
    assert_eq!(first["result"]["created"], 1, "{first}");
    let again = import(&export, &all, params, "parity-import-1");
    assert_eq!(again["replayed"], true, "{again}");
    // refusals: a cut export, and an ID that is not there to bring back
    let cut = &export[..export.len() - 4];
    let refused = import(cut, &[], json!({}), "parity-import-2");
    assert_eq!(refused["error"]["details"]["import"], "malformed");
    let ghosts = [
        "source_01ARZ3NDEKTSV4RRFFQ69G5FAV",
        "source_01ARZ3NDEKTSV4RRFFQ69G5FAW",
    ];
    let back = ["--bring-back", ghosts[0], "--bring-back", ghosts[1]];
    let params = json!({"bring_back": ghosts});
    let refused = import(&export, &back, params, "parity-import-3");
    assert_eq!(refused["error"]["code"], "invalid_request");

    // an export of several files goes as one import
    let parts = [
        ("conversations-000.json", chatgpt::REPRESENTATIVE),
        ("conversations-001.json", chatgpt::MINIMUM),
    ];
    let mut args = vec!["import".to_owned(), "chatgpt".into()];
    for (name, text) in parts {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        args.push(path.to_str().unwrap().into());
    }
    args.extend(["--idempotency-key".into(), "parity-import-4".into()]);
    let files = parts.map(|(name, text)| PayloadFile {
        path: name.into(),
        bytes: text.as_bytes(),
    });
    let payload = payload::join(&files).unwrap();
    let params = json!({"importer": "chatgpt"});
    let mut request =
        Request::new(command::IMPORT_RUN, params).with_idempotency_key("parity-import-4");
    request.payload_bytes = Some(payload.len().try_into().unwrap());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut s = step(&args, request);
    s.payload = payload;
    let both = same(&socket, &inproc, &s).unwrap();
    assert_eq!(both["result"]["created"], 3, "{both}");
    assert_eq!(both["result"]["left_out"]["files"], 4, "{both}");
}

/// S01.05: `rikuri import markdown FOLDER` sends the notes of the folder,
/// each with its path under the folder's name, and nothing else.
#[test]
fn a_folder_is_its_notes_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic())
        .unwrap()
        .with_importers(vec![Box::new(Markdown)]);
    let init = Request::new(command::SYSTEM_INIT, json!({}));
    same(&socket, &inproc, &step(&["init"], init)).unwrap();
    let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
        .with_idempotency_key("folder-space");
    let args = "space create --name P --idempotency-key folder-space";
    let args: Vec<_> = args.split(' ').collect();
    same(&socket, &inproc, &step(&args, space)).unwrap();

    let place = |at: &str, notes: &[(&str, &[u8])]| {
        for (path, bytes) in notes {
            let path = dir.path().join(at).join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    };
    let vault: Vec<_> = VAULT.iter().map(|(p, t)| (*p, t.as_bytes())).collect();
    place("one", &vault);
    // what stays behind: hidden, not a note, or somewhere else
    place(
        "one/Home",
        &[
            (".obsidian/plugin.md", b"\xff"),
            (".trash/Old.md", b"\xff"),
            (".hidden.md", b"\xff"),
            ("beds.png", b"\xff"),
            ("Plans/board.canvas", b"\xff"),
        ],
    );
    place(
        "elsewhere",
        &[("secret.md", b"\xff"), ("deep/x.md", b"\xff")],
    );
    let link = |to: &str, at: &str| {
        std::os::unix::fs::symlink(dir.path().join(to), dir.path().join(at)).unwrap();
    };
    link("elsewhere/secret.md", "one/Home/secret.md");
    link("elsewhere", "one/Home/elsewhere");
    link("one/Home", "one/Home/Plans/loop");
    std::os::unix::net::UnixListener::bind(dir.path().join("one/Home/pipe.md")).unwrap();

    // the same request, with these notes, to both; and what stderr says
    let import = |args: &[&str], notes: &[(&str, &[u8])], key: &str| {
        let mut notes = notes.to_vec();
        notes.sort_unstable();
        let files: Vec<_> = notes
            .iter()
            .map(|(path, bytes)| PayloadFile {
                path: (*path).into(),
                bytes,
            })
            .collect();
        let payload = payload::join(&files).unwrap();
        let mut request = Request::new(command::IMPORT_RUN, json!({"importer": "markdown"}))
            .with_idempotency_key(key);
        request.payload_bytes = Some(payload.len().try_into().unwrap());
        let mut all = vec!["import", "markdown", "--idempotency-key", key];
        all.extend(args);
        let mut s = step(&all, request);
        s.payload = payload;
        let answer = same(&socket, &inproc, &s).unwrap();
        // a retry, which changes nothing
        let again = output_of(&socket, &s).unwrap();
        (answer, String::from_utf8(again.stderr).unwrap())
    };
    let at = |path: &str| dir.path().join(path).to_str().unwrap().to_owned();
    let (r, said) = import(&[&at("one/Home")], &vault, "folder-key-1");
    assert_eq!(r["result"]["created"], 4, "{r}");
    let expected = "rikuri: not sent: files that are not notes: 3, symbolic links: 3\n";
    assert_eq!(said, expected);

    // the same vault from another place, under another name, or by a link
    std::fs::create_dir(dir.path().join("two")).unwrap();
    place("two/Copy", &vault);
    link("two/Copy/Home", "two/link");
    link("two/Copy/Home", "two/other");
    let (r, said) = import(&[&at("two/link")], &vault, "folder-key-2");
    assert_eq!(r["result"]["unchanged"], 4, "{r}");
    assert_eq!(said, "");
    let work = [("Work/Plan.md", b"ship".as_slice())];
    place("three/Home", &[("Plan.md", b"ship"), ("plan.png", b"")]);
    let named = [&at("three/Home"), "--vault", "Work"];
    let (r, said) = import(&named, &work, "folder-key-3");
    assert_eq!(r["result"]["created"], 1, "{r}");
    let one = "rikuri: not sent: files that are not notes: 1, symbolic links: 0\n";
    assert_eq!(said, one);
    std::fs::remove_file(dir.path().join("three/Home/plan.png")).unwrap();

    // a note that is not text: named for the owner, on stderr only
    place("three/Home", &[("Sub/Bad\u{1b}[2J\n計画.md", b"caf\xe9")]);
    let bad = [
        ("Home/Plan.md", b"ship".as_slice()),
        ("Home/Sub/Bad\u{1b}[2J\n計画.md", b"caf\xe9"),
    ];
    let (r, said) = import(&[&at("three/Home")], &bad, "folder-key-4");
    assert_eq!(r["error"]["details"]["import"], "malformed");
    assert_eq!(
        said,
        "rikuri: this is about \"Home/Sub/Bad\\u{1b}[2J\\n計画.md\"\n"
    );
}

/// S01.06: every `project` and `location` subcommand and option against the
/// request it stands for, and what `project resolve` adds to the answer.
#[test]
fn a_project_resolves_to_its_folder_as_it_is_now() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let init = Request::new(command::SYSTEM_INIT, json!({}));
    same(&socket, &inproc, &step(&["init"], init)).unwrap();
    let n = std::cell::Cell::new(0);
    let write = |args: &[&str], cmd: &str, params: Value| {
        n.set(n.get() + 1);
        let key = format!("key-project-{:03}", n.get());
        let args: Vec<&str> = [args, &["--idempotency-key", &key]].concat();
        let s = step(&args, Request::new(cmd, params).with_idempotency_key(&key));
        let r = same(&socket, &inproc, &s).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r["result"].clone()
    };
    let read = |args: &[&str], cmd: &str, params: Value| {
        let r = same(&socket, &inproc, &step(args, Request::new(cmd, params))).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r["result"].clone()
    };
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    let uname = Command::new("uname").arg("-n").output().unwrap();
    let here = rikuri_projects::device_name(&String::from_utf8(uname.stdout).unwrap()).unwrap();

    let p = write(
        &["project", "create", "--name", "KV cache"],
        command::PROJECT_CREATE,
        json!({"name": "KV cache"}),
    );
    let p = text(&p["project_id"]);

    // a folder on this device goes with its real path, whatever leads to it
    let root = dir.path().canonicalize().unwrap();
    let folder = root.join("kv");
    let commit = "a".repeat(40);
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    std::fs::write(folder.join(".git/HEAD"), &commit).unwrap();
    std::os::unix::fs::symlink(&folder, root.join("link")).unwrap();
    let folder = folder.to_str().unwrap().to_owned();
    let link = root.join("link").to_str().unwrap().to_owned();
    let local = write(
        &[
            "location",
            "add",
            "--project",
            &p,
            "--folder",
            &link,
            "--authoritative",
        ],
        command::LOCATION_ADD,
        json!({"project_id": p, "kind": "folder", "device": here, "address": folder,
               "authoritative": true}),
    );
    // one elsewhere is not looked for here
    let mac = write(
        &[
            "location",
            "add",
            "--project",
            &p,
            "--folder",
            "/no/such",
            "--device",
            "Mac.local",
        ],
        command::LOCATION_ADD,
        json!({"project_id": p, "kind": "folder", "device": "Mac.local", "address": "/no/such"}),
    );
    let git = write(
        &["location", "add", "--project", &p, "--git", "git@h:me/kv"],
        command::LOCATION_ADD,
        json!({"project_id": p, "kind": "git_remote", "address": "git@h:me/kv"}),
    );
    let nas = write(
        &[
            "location",
            "add",
            "--project",
            &p,
            "--storage",
            "smb://nas/kv",
        ],
        command::LOCATION_ADD,
        json!({"project_id": p, "kind": "storage", "address": "smb://nas/kv"}),
    );
    let nas = text(&nas["location_id"]);
    write(
        &["location", "retire", "--location", &nas],
        command::LOCATION_RETIRE,
        json!({"location_id": nas}),
    );
    read(&["project", "list"], command::PROJECT_LIST, json!({}));
    let one = read(
        &["project", "list", "--limit", "1"],
        command::PROJECT_LIST,
        json!({"limit": 1}),
    );
    assert_eq!(one["truncated"], true);
    read(
        &["project", "show", "--project", &p],
        command::PROJECT_SHOW,
        json!({"project_id": p}),
    );

    // resolving: the daemon's answer, and `live`
    let resolve = |args: &[&str], params: Value| {
        let args = [&["project", "resolve"], args].concat();
        let s = step(&args, Request::new(command::PROJECT_RESOLVE, params));
        let (out, code) = run_cli(&socket, &s).unwrap();
        let mut answer: Value = serde_json::from_str(&out).unwrap();
        let said = match code {
            0 => &mut answer["result"],
            _ => &mut answer["error"]["details"],
        };
        let live = said.as_object_mut().unwrap().remove("live").unwrap();
        let daemon = inproc.handle(&s.request).result.unwrap();
        assert_eq!(*said, daemon, "{out}");
        (code, live)
    };
    let by_id = || resolve(&["--project", &p], json!({"project_id": p}));
    let found = json!({"state": "found", "git": {"branch": null, "commit": commit}});
    assert_eq!(by_id(), (0, found.clone()));
    assert_eq!(
        resolve(&["--name", "kv CACHE"], json!({"name": "kv CACHE"})),
        (0, found.clone())
    );
    // the folder moves away, something else takes its place, and it comes back
    let away = root.join("moved");
    std::fs::rename(&folder, &away).unwrap();
    assert_eq!(by_id(), (3, json!({"state": "gone"})));
    std::os::unix::fs::symlink(&away, &folder).unwrap();
    assert_eq!(by_id(), (3, json!({"state": "leads_elsewhere"})));
    std::fs::remove_file(&folder).unwrap();
    std::fs::rename(&away, &folder).unwrap();
    assert_eq!(by_id(), (0, found));

    let choose = |l: &Value| {
        let l = text(&l["location_id"]);
        write(
            &["location", "choose", "--location", &l],
            command::LOCATION_CHOOSE,
            json!({"location_id": l}),
        );
    };
    choose(&mac);
    assert_eq!(
        by_id(),
        (
            0,
            json!({"state": "on_another_device", "this_device": here})
        )
    );
    choose(&git);
    let (code, live) = by_id();
    assert_eq!((code, &live["state"]), (0, &json!("not_checked")));
    // with no place that counts, the refusal is the daemon's own
    for l in [&git, &local] {
        let l = text(&l["location_id"]);
        write(
            &["location", "retire", "--location", &l],
            command::LOCATION_RETIRE,
            json!({"location_id": l}),
        );
    }
    let s = step(
        &["project", "resolve", "--project", &p],
        Request::new(command::PROJECT_RESOLVE, json!({"project_id": p})),
    );
    let none = same(&socket, &inproc, &s).unwrap();
    assert_eq!(none["error"]["code"], "invalid_state");
    let health = read(&["system", "health"], command::SYSTEM_HEALTH, json!({}));
    assert_eq!(health["state"], "healthy", "{health}");
}

/// S01.07: a search through the command line and in-process answer alike:
/// imported notes with where they came from, and a refusal.
#[test]
fn a_search_is_the_same_through_both_adapters() {
    let dir = tempfile::tempdir().unwrap();
    let cli_home = dir.path().join("cli-home");
    let socket = server::socket_path(&cli_home);
    start_daemon(cli_home, socket.clone()).unwrap();
    let inproc = Kernel::open(&dir.path().join("inproc-home"), deterministic()).unwrap();
    let vault = dir.path().join("Home");
    std::fs::create_dir(&vault).unwrap();
    let note = "The blue suitcase is behind the piano.";
    std::fs::write(vault.join("Hiding places.md"), note).unwrap();
    std::fs::write(vault.join("Other.md"), "A suitcase that is not blue").unwrap();
    let vault = vault.to_str().unwrap();
    let files = [
        ("Home/Hiding places.md", note),
        ("Home/Other.md", "A suitcase that is not blue"),
    ];
    let files = files.map(|(name, text)| PayloadFile {
        path: name.into(),
        bytes: text.as_bytes(),
    });
    let payload = payload::join(&files).unwrap();
    let mut import = Request::new(command::IMPORT_RUN, json!({"importer": "markdown"}))
        .with_idempotency_key("search-import-1");
    import.payload_bytes = Some(payload.len().try_into().unwrap());
    let mut import = step(
        &[
            "import",
            "markdown",
            vault,
            "--idempotency-key",
            "search-import-1",
        ],
        import,
    );
    import.payload = payload;
    for s in [
        step(&["init"], Request::new(command::SYSTEM_INIT, json!({}))),
        step(
            &[
                "space",
                "create",
                "--name",
                "P",
                "--idempotency-key",
                "search-space-1",
            ],
            Request::new(command::SPACE_CREATE, json!({"name": "P"}))
                .with_idempotency_key("search-space-1"),
        ),
        import,
    ] {
        let r = same(&socket, &inproc, &s).unwrap();
        assert!(r["error"].is_null(), "{r}");
    }
    let search = |args: &[&str], query: &str, limit: u32| {
        let args = [&["search"], args].concat();
        let params = json!({"query": query, "limit": limit});
        let s = step(&args, Request::new(command::SEARCH_RUN, params));
        same(&socket, &inproc, &s).unwrap()
    };
    let both = search(&["suitcase", "blue"], "suitcase blue", 20);
    assert_eq!(both["result"]["hits"].as_array().unwrap().len(), 2);
    let one = search(&["suitcase", "--limit", "1"], "suitcase", 1);
    assert_eq!(one["result"]["truncated"], true);
    let exact = search(&["\"blue suitcase\" piano"], "\"blue suitcase\" piano", 20);
    let hit = &exact["result"]["hits"][0];
    assert_eq!(hit["title"], "Home/Hiding places");
    assert_eq!(hit["passage"]["text"], note);
    let refused = search(&["?"], "?", 20);
    assert_eq!(refused["error"]["code"], "invalid_request");
}

/// S01.08: the projection's commands answer alike through the command line
/// and in-process. The folder is each home's own.
#[test]
fn the_projection_is_the_same_through_both_adapters() {
    let dir = tempfile::tempdir().unwrap();
    let homes = [dir.path().join("cli-home"), dir.path().join("inproc-home")];
    let socket = server::socket_path(&homes[0]);
    start_daemon(homes[0].clone(), socket.clone()).unwrap();
    let inproc = Kernel::open(&homes[1], deterministic()).unwrap();
    let both = |args: &[&str], request: Request| {
        let s = step(args, request);
        let r = same(&socket, &inproc, &s).unwrap();
        assert!(r["error"].is_null(), "{r}");
        r["result"].clone()
    };
    both(&["init"], Request::new(command::SYSTEM_INIT, json!({})));
    both(
        &[
            "space",
            "create",
            "--name",
            "P",
            "--idempotency-key",
            "pages-space-1",
        ],
        Request::new(command::SPACE_CREATE, json!({"name": "P"}))
            .with_idempotency_key("pages-space-1"),
    );
    // these two name the folder, which differs
    let own = |word: &str, cmd: &str| {
        let s = step(&["projection", word], Request::new(cmd, json!({})));
        let (line, _) = run_cli(&socket, &s).unwrap();
        let line: Value = serde_json::from_str(&line).unwrap();
        let direct = serde_json::to_value(inproc.handle(&s.request)).unwrap();
        let mut answers = [line, direct].map(|a| a["result"].clone());
        for (a, home) in answers.iter_mut().zip(&homes) {
            assert_eq!(a["folder"], json!(home.join("knowledge/projection")), "{a}");
            a["folder"] = json!("");
        }
        assert_eq!(answers[0], answers[1]);
        answers[0].clone()
    };
    assert_eq!(own("status", command::PROJECTION_STATUS)["built"], false);
    assert_eq!(own("build", command::PROJECTION_BUILD)["written"], 1);
    for home in &homes {
        std::fs::write(home.join("knowledge/projection/Index.md"), "mine").unwrap();
    }
    assert_eq!(own("build", command::PROJECTION_BUILD)["edits_kept"], 1);
    let edits = both(
        &["projection", "edits", "--limit", "5"],
        Request::new(command::PROJECTION_EDITS, json!({"limit": 5})),
    );
    let id = edits["edits"][0]["projection_edit_id"].as_str().unwrap();
    let edit = both(
        &["projection", "edit", id],
        Request::new(command::PROJECTION_EDIT, json!({"projection_edit_id": id})),
    );
    assert_eq!(
        (&edit["text"], &edit["path"]),
        (&json!("mine"), &json!("Index.md"))
    );
}
