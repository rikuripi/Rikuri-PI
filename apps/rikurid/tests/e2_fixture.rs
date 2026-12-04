//! Real daemon-process tests for the opt-in E2 fixture, not live Pi evidence.
use std::process::Command;

#[cfg(not(feature = "e2-fixture"))]
#[test]
fn production_build_has_no_fixture_entry_point() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let home = root.path().join("unused-home");
    let output = Command::new(env!("CARGO_BIN_EXE_rikurid"))
        .env_clear()
        .env("HOME", &home)
        .arg("--e2-fixture")
        .output()?;
    assert!(!output.status.success());
    assert!(!home.exists());
    assert_eq!(std::fs::read_dir(root.path())?.count(), 0);
    Ok(())
}

#[cfg(feature = "e2-fixture")]
mod fixture {
    use super::Command;
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::process::{Child, Output, Stdio};
    use std::time::{Duration, Instant};

    type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    struct Daemon {
        root: tempfile::TempDir,
        socket: PathBuf,
        child: Option<Child>,
    }

    impl Daemon {
        fn start() -> Result<Self> {
            let root = tempfile::Builder::new().prefix("ef-").tempdir()?;
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700))?;
            let socket = root.path().join("model.sock");
            let child = Command::new(env!("CARGO_BIN_EXE_rikurid-e2-fixture"))
                .env_clear()
                .env("HOME", root.path().join("unused-home"))
                .args(["--e2-fixture", "--socket"])
                .arg(&socket)
                .args(["--task-id", "fixture-task", "--run-id", "fixture-run"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            let mut daemon = Self {
                root,
                socket,
                child: Some(child),
            };
            let deadline = Instant::now() + Duration::from_secs(5);
            while !daemon.socket.exists() && Instant::now() < deadline {
                if let Some(child) = daemon.child.as_mut()
                    && child.try_wait()?.is_some()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            if !daemon.socket.exists() {
                use std::io::Read;
                let mut diagnostics = String::new();
                if let Some(child) = daemon.child.as_mut()
                    && child.try_wait()?.is_some()
                    && let Some(mut stderr) = child.stderr.take()
                {
                    stderr.read_to_string(&mut diagnostics)?;
                }
                panic!("feature daemon did not create its fixture endpoint: {diagnostics}");
            }
            Ok(daemon)
        }

        fn call(&self, operation: &str, value: &str) -> Result<Value> {
            self.raw(
                &(serde_json::to_string(&json!({
                    "task":"fixture-task", "run":"fixture-run", "operation":operation, "value":value
                }))? + "\n"),
            )
        }

        fn raw(&self, text: &str) -> Result<Value> {
            let mut stream = UnixStream::connect(&self.socket)?;
            stream.set_read_timeout(Some(Duration::from_secs(4)))?;
            stream.write_all(text.as_bytes())?;
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line)?;
            Ok(serde_json::from_str(&line)?)
        }

        fn finish(&mut self) -> Result<Output> {
            self.finish_within(Duration::from_secs(5))
        }

        fn finish_within(&mut self, wait: Duration) -> Result<Output> {
            let deadline = Instant::now() + wait;
            while let Some(child) = self.child.as_mut() {
                if child.try_wait()?.is_some() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "fixture daemon did not stop within its test deadline"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            let child = self.child.take().ok_or("fixture child already consumed")?;
            Ok(child.wait_with_output()?)
        }

        fn complete_grant(&self) -> Result {
            self.call("tool", "e2-canary")?;
            self.call("result", "e2-result:e2-canary")?;
            self.call("cancel", "e2-canary")?;
            self.call("cancel_seen", "e2-canary")?;
            Ok(())
        }
    }

    impl Drop for Daemon {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    #[test]
    fn invalid_grants_are_refused_without_advancing_the_sequence() -> Result {
        let mut daemon = Daemon::start()?;
        for request in [
            json!({"task":"wrong","run":"fixture-run","operation":"tool","value":"e2-canary"}),
            json!({"task":"fixture-task","run":"wrong","operation":"tool","value":"e2-canary"}),
            json!({"task":"fixture-task","run":"fixture-run","operation":"result","value":"e2-result:e2-canary"}),
            json!({"task":"fixture-task","run":"fixture-run","operation":"cancel_seen","value":"e2-canary"}),
            json!({"task":"fixture-task","run":"fixture-run","operation":"tool","value":"wrong"}),
        ] {
            assert_eq!(
                daemon.raw(&(request.to_string() + "\n"))?,
                json!({"kind":"refused"})
            );
        }
        daemon.complete_grant()?;
        assert!(daemon.finish()?.status.success());
        Ok(())
    }

    #[test]
    fn malformed_kernel_and_pi_requests_cannot_use_the_fixture() -> Result {
        let mut daemon = Daemon::start()?;
        for request in [
            "[]\n",
            "{\"task\":NaN}\n",
            "{\"v\":1,\"command\":\"task.complete\",\"params\":{}}\n",
            "{\"type\":\"prompt\",\"message\":\"run shell\"}\n",
            "{\"task\":\"wrong\",\"task\":\"fixture-task\",\"run\":\"fixture-run\",\"operation\":\"tool\",\"value\":\"e2-canary\"}\n",
        ] {
            assert_eq!(daemon.raw(request)?, json!({"kind":"refused"}));
        }
        daemon.complete_grant()?;
        assert!(daemon.finish()?.status.success());
        Ok(())
    }

    #[test]
    fn oversized_request_is_refused_without_consuming_a_slot() -> Result {
        let mut daemon = Daemon::start()?;
        let request = json!({"task":"fixture-task","run":"fixture-run","operation":"tool","value":"e2-canary"});
        assert_eq!(
            daemon.raw(&(request.to_string() + &" ".repeat(4096) + "\n"))?,
            json!({"kind":"refused"})
        );
        daemon.complete_grant()?;
        assert!(daemon.finish()?.status.success());
        Ok(())
    }

    #[test]
    fn exhausted_connection_budget_stops_and_cleans_up_without_completion() -> Result {
        let mut daemon = Daemon::start()?;
        for _ in 0..16 {
            assert_eq!(daemon.raw("{}\n")?, json!({"kind":"refused"}));
        }
        let output = daemon.finish()?;
        assert!(!output.status.success());
        assert!(!daemon.socket.exists());
        assert!(!String::from_utf8(output.stdout)?.contains("COMPLETE"));
        assert!(!daemon.root.path().join("unused-home").exists());
        Ok(())
    }

    #[test]
    fn existing_socket_name_is_preserved_even_if_stale() -> Result {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        use std::os::unix::net::UnixListener;
        let root = tempfile::Builder::new().prefix("ef-").tempdir()?;
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700))?;
        let path = root.path().join("existing.sock");
        drop(UnixListener::bind(&path)?);
        let before = std::fs::symlink_metadata(&path)?.ino();
        let output = Command::new(env!("CARGO_BIN_EXE_rikurid-e2-fixture"))
            .env_clear()
            .args(["--e2-fixture", "--socket"])
            .arg(&path)
            .args(["--task-id", "t", "--run-id", "r"])
            .output()?;
        assert!(!output.status.success());
        assert_eq!(std::fs::symlink_metadata(path)?.ino(), before);
        Ok(())
    }

    #[test]
    fn shared_directory_is_refused_without_a_socket() -> Result {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::Builder::new().prefix("ef-").tempdir()?;
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o755))?;
        let path = root.path().join("refused.sock");
        let output = Command::new(env!("CARGO_BIN_EXE_rikurid-e2-fixture"))
            .env_clear()
            .args(["--e2-fixture", "--socket"])
            .arg(&path)
            .args(["--task-id", "t", "--run-id", "r"])
            .output()?;
        assert!(!output.status.success());
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn idle_process_stops_at_the_fixed_lifetime_without_completion() -> Result {
        let started = Instant::now();
        let mut daemon = Daemon::start()?;
        let output = daemon.finish_within(Duration::from_secs(50))?;
        assert!(!output.status.success());
        assert!(
            started.elapsed() >= Duration::from_secs(44),
            "fixture did not retain its fixed lifetime"
        );
        assert!(!daemon.socket.exists());
        assert!(!String::from_utf8(output.stdout)?.contains("COMPLETE"));
        assert!(!daemon.root.path().join("unused-home").exists());
        Ok(())
    }

    #[test]
    fn failed_reply_delivery_cannot_report_completion() -> Result {
        use std::net::Shutdown;
        let mut daemon = Daemon::start()?;
        let mut stream = UnixStream::connect(&daemon.socket)?;
        stream.shutdown(Shutdown::Read)?;
        stream.write_all(b"{\"task\":\"fixture-task\",\"run\":\"fixture-run\",\"operation\":\"tool\",\"value\":\"e2-canary\"}\n")?;
        stream.shutdown(Shutdown::Write)?;
        daemon.call("result", "e2-result:e2-canary")?;
        daemon.call("cancel", "e2-canary")?;
        daemon.call("cancel_seen", "e2-canary")?;
        let output = daemon.finish()?;
        assert!(
            !output.status.success(),
            "lost response delivery was counted as completion"
        );
        assert!(!String::from_utf8(output.stdout)?.contains("COMPLETE"));
        assert!(!daemon.socket.exists());
        Ok(())
    }

    #[test]
    fn opt_in_fixture_does_not_replace_the_normal_daemon_entry() -> Result {
        let output = Command::new(env!("CARGO_BIN_EXE_rikurid"))
            .arg("--help")
            .output()?;
        assert!(output.status.success());
        assert!(
            String::from_utf8(output.stdout)?.contains("[--home DIR]"),
            "fixture feature replaced production CLI"
        );
        Ok(())
    }

    #[test]
    fn fixture_build_never_falls_back_to_the_kernel() -> Result {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::Builder::new().prefix("ef-").tempdir()?;
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700))?;
        let home = root.path().join("forbidden-home");
        let socket = root.path().join("kernel.sock");
        let child = Command::new(env!("CARGO_BIN_EXE_rikurid-e2-fixture"))
            .env_clear()
            .env("HOME", &home)
            .arg("--home")
            .arg(&home)
            .arg("--socket")
            .arg(&socket)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut daemon = Daemon {
            root,
            socket,
            child: Some(child),
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let child = daemon.child.as_mut().ok_or("missing child")?;
            if child.try_wait()?.is_some() || home.exists() || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let stopped = daemon.child.as_mut().ok_or("missing child")?.try_wait()?;
        assert!(
            stopped.is_some(),
            "fixture build entered normal kernel startup"
        );
        assert!(!home.exists(), "fixture build touched a canonical home");
        assert!(!daemon.finish()?.status.success());
        Ok(())
    }

    #[test]
    fn external_rust_consumer_uses_only_the_neutral_reply_contract() -> Result {
        use rikurid::e2_fixture::{FixtureReply, ToolMode};
        let mut daemon = Daemon::start()?;
        let actual = daemon.call("tool", "e2-canary")?;
        let typed: FixtureReply = serde_json::from_value(actual.clone())?;
        match &typed {
            FixtureReply::Tool { arguments, .. } => assert_eq!(arguments.mode, ToolMode::Normal),
            other => panic!("expected neutral tool reply, got {other:?}"),
        }
        assert_eq!(serde_json::to_value(typed)?, actual);
        assert!(
            serde_json::from_str::<FixtureReply>(r#"{"type":"response","success":true}"#).is_err()
        );
        assert!(
            serde_json::from_str::<FixtureReply>(r#"{"kind":"ack","sdk_type":"PiSession"}"#)
                .is_err()
        );
        daemon.call("result", "e2-result:e2-canary")?;
        daemon.call("cancel", "e2-canary")?;
        daemon.call("cancel_seen", "e2-canary")?;
        assert!(daemon.finish()?.status.success());
        Ok(())
    }

    #[test]
    fn unknown_fields_are_refused_before_the_grant_changes() -> Result {
        let mut daemon = Daemon::start()?;
        assert_eq!(daemon.raw(r#"{"task":"fixture-task","run":"fixture-run","operation":"tool","value":"e2-canary","authority":"all"}
"#)?, json!({"kind":"refused"}));
        daemon.complete_grant()?;
        assert!(daemon.finish()?.status.success());
        Ok(())
    }

    #[test]
    fn actual_feature_daemon_completes_only_its_fixed_grant() -> Result {
        use std::os::unix::fs::PermissionsExt;
        let mut daemon = Daemon::start()?;
        let reply = daemon.call("tool", "e2-canary")?;
        assert_eq!(
            reply,
            json!({"kind":"tool", "id":"e2-normal", "name":"rikuri_e2",
            "arguments":{"mode":"normal", "value":"e2-canary"}})
        );
        assert_eq!(
            std::fs::metadata(&daemon.socket)?.permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            daemon.call("result", "e2-result:e2-canary")?,
            json!({"kind":"text","text":"E2_RESULT_OK"})
        );
        assert_eq!(
            daemon.call("cancel", "e2-canary")?,
            json!({"kind":"tool", "id":"e2-cancel", "name":"rikuri_e2",
            "arguments":{"mode":"block", "value":"e2-canary"}})
        );
        assert_eq!(
            daemon.call("cancel_seen", "e2-canary")?,
            json!({"kind":"ack"})
        );
        let output = daemon.finish()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!daemon.socket.exists());
        assert!(!daemon.root.path().join("unused-home").exists());
        let summaries: Vec<Value> = String::from_utf8(output.stdout)?
            .lines()
            .map(serde_json::from_str)
            .collect::<std::result::Result<_, _>>()?;
        let summary = summaries.last().ok_or("missing fixture summary")?;
        assert_eq!(summary["status"], "COMPLETE");
        assert_eq!(summary["model_responses"], 3);
        assert_eq!(summary["cancellation_acks"], 1);
        assert_eq!(summary["kernel_opened"], false);
        assert_eq!(summary["provider_calls"], 0);
        assert_eq!(summary["cleanup_verified"], true);
        Ok(())
    }
}
