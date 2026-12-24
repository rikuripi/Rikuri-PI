//! The CLI's documented exit codes that T00.09's parity run never reaches
//! (2026-10-08): 2 for a usage error, 4 when no daemon answers, 5 when the
//! daemon refuses to write (here: quarantined).
#![cfg(unix)]

use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use rikuri_api::{Request, command};
use rikuri_domain::{SystemClock, SystemIdSource};
use rikurid::crash::NoCrash;
use rikurid::{Idempotency, Kernel, KernelConfig, server};
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn config(idempotency: Idempotency) -> KernelConfig {
    KernelConfig {
        ids: Box::new(SystemIdSource::new()),
        clock: Box::new(SystemClock),
        crash: Box::new(NoCrash),
        idempotency,
    }
}

fn rikuri(args: &[&str]) -> TestResult<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_rikuri"))
        .args(args)
        .output()?)
}

fn envelope(out: &Output) -> TestResult<Value> {
    Ok(serde_json::from_slice(&out.stdout)?)
}

#[test]
fn a_usage_error_exits_2() {
    let out = rikuri(&["task", "create"]).unwrap(); // --title is required
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

#[test]
fn no_daemon_exits_4_with_daemon_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("nobody-listens.sock");
    let socket = socket.to_str().unwrap();
    let out = rikuri(&["--socket", socket, "state", "show"]).unwrap();
    assert_eq!(out.status.code(), Some(4), "{out:?}");
    assert_eq!(
        envelope(&out).unwrap()["error"]["code"],
        "daemon_unavailable"
    );
}

/// Serves a home whose state and history disagree, so the daemon starts
/// quarantined; waits for the socket.
fn serve_quarantined(home: PathBuf, socket: PathBuf) -> TestResult {
    {
        // the T00.08 shape: idempotency off, the same key applied twice
        let k = Kernel::open(&home, config(Idempotency::DisabledForRegressionTest))?;
        k.handle(&Request::new(command::SYSTEM_INIT, json!({})));
        for _ in 0..2 {
            k.handle(
                &Request::new(command::TASK_CREATE, json!({"title": "a"}))
                    .with_idempotency_key("key-dup-000001"),
            );
        }
    }
    let ready = socket.clone();
    std::thread::spawn(move || {
        // A `rikuri` that another test starts right now holds a copy of the
        // first kernel's file lock until it runs, so the first try can fail.
        let start = Instant::now();
        let kernel = loop {
            match Kernel::open(&home, config(Idempotency::Enforced)) {
                Ok(kernel) => break kernel,
                Err(_) if start.elapsed() < Duration::from_secs(5) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return,
            }
        };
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

#[test]
fn a_refused_write_exits_5() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let socket = server::socket_path(&home);
    serve_quarantined(home, socket.clone()).unwrap();
    let socket = socket.to_str().unwrap();
    let out = rikuri(&[
        "--socket",
        socket,
        "task",
        "create",
        "--title",
        "b",
        "--idempotency-key",
        "key-create-0002",
    ])
    .unwrap();
    assert_eq!(out.status.code(), Some(5), "{out:?}");
    assert_eq!(envelope(&out).unwrap()["error"]["code"], "quarantined");
}

/// A text over the request limit is refused before anything is sent: there
/// is no daemon here, and the answer is not "no daemon".
#[test]
fn a_text_that_does_not_fit_one_request_exits_3() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rikuri"))
        .arg("--socket")
        .arg(dir.path().join("nobody-listens.sock"))
        .args(["content", "put"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let text = "x".repeat(rikuri_api::MAX_REQUEST_BYTES);
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(text.as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    let answer = envelope(&out).unwrap();
    assert_eq!(answer["error"]["code"], "invalid_request");
    assert!(!answer.to_string().contains("xxx"), "the text was echoed");
}

/// An export the CLI cannot read, or that is too large, is refused before
/// anything is sent: there is no daemon here.
#[test]
fn an_export_that_cannot_be_sent_exits_3() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("nobody-listens.sock");
    let large = dir.path().join("large");
    // sparse: it takes no space on disk
    let file = std::fs::File::create(&large).unwrap();
    file.set_len(rikuri_api::payload::MAX_PAYLOAD_BYTES as u64 + 1)
        .unwrap();
    let missing = dir.path().join("missing");
    // too large only together
    let half = dir.path().join("half");
    let file = std::fs::File::create(&half).unwrap();
    file.set_len(rikuri_api::payload::MAX_PAYLOAD_BYTES as u64 / 2)
        .unwrap();
    for (paths, why) in [
        (vec![&missing], "cannot read"),
        (vec![&half, &missing], "cannot read"),
        (vec![&large], "bytes"),
        (vec![&half, &half], "bytes"),
    ] {
        let mut args = vec!["--socket", socket.to_str().unwrap(), "import", "toychat"];
        args.extend(paths.iter().map(|p| p.to_str().unwrap()));
        let out = rikuri(&args).unwrap();
        assert_eq!(out.status.code(), Some(3), "{paths:?}");
        let answer = envelope(&out).unwrap();
        assert_eq!(answer["error"]["code"], "invalid_request");
        let message = answer["error"]["message"].as_str().unwrap();
        assert!(message.contains(why), "{message}");
    }
}

/// A folder the CLI cannot send as one vault is refused before anything is
/// sent.
#[test]
fn a_folder_that_cannot_be_sent_exits_3() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("nobody-listens.sock");
    let (empty, vault) = (dir.path().join("empty"), dir.path().join("vault"));
    let note = vault.join("a.md");
    std::fs::create_dir(&empty).unwrap();
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(&note, "a").unwrap();
    std::fs::write(empty.join("a.txt"), "a").unwrap();
    let [empty, vault, note] = [&empty, &vault, &note].map(|p| p.to_str().unwrap());
    let refused = |args: &[&str], code: i32, error: &str, why: &str| {
        let socket = socket.to_str().unwrap();
        let args = [&["--socket", socket, "import", "markdown"], args].concat();
        let out = rikuri(&args).unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        let answer = envelope(&out).unwrap();
        assert_eq!(answer["error"]["code"], error, "{args:?}");
        let message = answer["error"]["message"].as_str().unwrap();
        assert!(message.contains(why), "{message}");
    };
    let invalid = |args: &[&str], why: &str| refused(args, 3, "invalid_request", why);
    invalid(&[empty], "no note");
    invalid(&[vault, vault], "one folder");
    invalid(&[note, vault], "one folder");
    invalid(&[note, note, "--vault", "V"], "only for a folder");
    invalid(&[note, "--vault", "V"], "cannot read");
    invalid(&["/no/such/folder", "--vault", "V"], "cannot read");
    for name in ["", ".", "..", "a/b"] {
        invalid(&[vault, "--vault", name], "one name");
    }
    invalid(&["/", "--vault", "a/b"], "one name");
    // sent, but nobody is there
    refused(&[vault], 4, "daemon_unavailable", "");
    refused(&[vault, "--vault", "V"], 4, "daemon_unavailable", "");
}

/// Linux lets a name be any bytes. One that is not text stops the import
/// if it is a note's or a folder's, and not if it is another file's.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_text_matters_only_for_notes() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("nobody-listens.sock");
    let vault = dir.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(vault.join("a.md"), "a").unwrap();
    let code = || {
        let args = [
            socket.to_str().unwrap(),
            "import",
            "markdown",
            vault.to_str().unwrap(),
        ];
        let out = rikuri(&[&["--socket"], args.as_slice()].concat()).unwrap();
        out.status.code()
    };
    std::fs::write(vault.join(OsStr::from_bytes(b"\xff.png")), "").unwrap();
    assert_eq!(code(), Some(4));
    std::fs::write(vault.join(OsStr::from_bytes(b"\xff.md")), "").unwrap();
    assert_eq!(code(), Some(3));
}

/// S01.06: a folder of this device that cannot be used, or a device whose
/// name is no name, is refused before anything is sent; a place is exactly
/// one kind of place.
#[test]
fn a_place_that_cannot_be_added_is_not_sent() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "").unwrap();
    let at = |p: &std::path::Path| p.to_str().unwrap().to_owned();
    let (here, file, gone) = (at(dir.path()), at(&file), at(&dir.path().join("gone")));
    let add = |device: Option<&str>, more: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rikuri"));
        cmd.args(["--socket", "/nobody-listens", "location", "add"]);
        cmd.args(["--project", "p", "--idempotency-key", "key-place-0001"]);
        if let Some(d) = device {
            cmd.env("RIKURI_DEVICE", d);
        }
        cmd.args(more).output().unwrap()
    };
    for (device, folder, said) in [
        (None, &gone, "cannot find"),
        (None, &file, "not a folder"),
        (Some("no name"), &here, "set RIKURI_DEVICE"),
    ] {
        let out = add(device, &["--folder", folder]);
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        let message = envelope(&out).unwrap()["error"]["message"].to_string();
        assert!(message.contains(said), "{message}");
    }
    // these get as far as the daemon, which is not there
    for (device, more) in [
        (Some("My-Mac.local"), vec!["--folder", &here]),
        (Some("no name"), vec!["--folder", &gone, "--device", "x"]),
        (None, vec!["--git", "h:x"]),
    ] {
        let out = add(device, &more);
        assert_eq!(out.status.code(), Some(4), "{out:?}");
    }
    for more in [
        vec![],
        vec!["--git", "h:x", "--storage", "s3://x"],
        vec!["--git", "h:x", "--device", "x"],
    ] {
        assert_eq!(add(None, &more).status.code(), Some(2), "{more:?}");
    }
    for more in [vec![], vec!["--project", "p", "--name", "n"]] {
        let out = rikuri(&[&["project", "resolve"], &more[..]].concat()).unwrap();
        assert_eq!(out.status.code(), Some(2), "{more:?}");
    }
}
