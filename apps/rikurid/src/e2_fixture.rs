//! Linux-only, feature-gated E2 fixture process. No kernel, store or provider.
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

mod wire;
pub use wire::{CallId, Canary, FixtureReply, ResultText, ToolArguments, ToolMode, ToolName};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    task: String,
    run: String,
    operation: String,
    value: String,
}

const LIFETIME: Duration = Duration::from_secs(45);
const CLIENT_WAIT: Duration = Duration::from_secs(3);
const MAX_LINE: usize = 4096;
const MAX_CONNECTIONS: usize = 16;

struct Config {
    socket: PathBuf,
    task: String,
    run: String,
}

impl Config {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let (mut socket, mut task, mut run) = (None, None, None);
        let mut args = args;
        while let Some(flag) = args.next() {
            let value = args.next().ok_or("incomplete E2 fixture options")?;
            match flag.as_str() {
                "--socket" if socket.is_none() => socket = Some(PathBuf::from(value)),
                "--task-id" if task.is_none() => task = Some(value),
                "--run-id" if run.is_none() => run = Some(value),
                _ => {
                    return Err(
                        "invalid E2 fixture options; no home/kernel access permitted".into(),
                    );
                }
            }
        }
        let config = Self {
            socket: socket.ok_or("E2 fixture requires --socket")?,
            task: task.ok_or("E2 fixture requires --task-id")?,
            run: run.ok_or("E2 fixture requires --run-id")?,
        };
        for id in [&config.task, &config.run] {
            if id.is_empty()
                || id.len() > 64
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            {
                return Err("invalid E2 fixture identity".into());
            }
        }
        if !config.socket.is_absolute()
            || config.socket.as_os_str().len() > crate::server::MAX_SOCKET_PATH_BYTES
        {
            return Err("invalid E2 fixture socket path".into());
        }
        Ok(config)
    }
}

struct OwnedSocket {
    path: PathBuf,
    identity: Option<(u64, u64)>,
}

impl OwnedSocket {
    fn bind(path: &Path) -> io::Result<(UnixListener, Self)> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("missing socket directory"))?;
        let directory = fs::symlink_metadata(parent)?;
        let uid = fs::metadata("/proc/self")?.uid();
        if !directory.is_dir()
            || directory.permissions().mode() & 0o077 != 0
            || directory.uid() != uid
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "E2 socket directory must exist, be owner-only and owned by this user",
            ));
        }
        // Unlike the kernel's stale-socket path, bind never unlinks an existing name.
        let listener = UnixListener::bind(path)?;
        let metadata = fs::symlink_metadata(path)?;
        let guard = Self {
            path: path.into(),
            identity: Some((metadata.dev(), metadata.ino())),
        };
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok((listener, guard))
    }

    fn cleanup(&mut self) -> io::Result<()> {
        if let Some(identity) = self.identity {
            let metadata = fs::symlink_metadata(&self.path)?;
            if !metadata.file_type().is_socket() || (metadata.dev(), metadata.ino()) != identity {
                return Err(io::Error::other("E2 socket identity changed; not removed"));
            }
            fs::remove_file(&self.path)?;
            self.identity = None;
            match fs::symlink_metadata(&self.path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                _ => return Err(io::Error::other("E2 socket cleanup not verified")),
            }
        }
        Ok(())
    }
}

impl Drop for OwnedSocket {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

fn reply(request: &Request, config: &Config, sequence: &mut usize) -> Option<FixtureReply> {
    let operations = ["tool", "result", "cancel", "cancel_seen"];
    if *sequence >= operations.len()
        || request.task != config.task
        || request.run != config.run
        || request.operation != operations[*sequence]
        || request.value
            != if *sequence == 1 {
                "e2-result:e2-canary"
            } else {
                "e2-canary"
            }
    {
        return None;
    }
    let response = match *sequence {
        0 | 2 => FixtureReply::Tool {
            id: if *sequence == 0 {
                CallId::Normal
            } else {
                CallId::Cancel
            },
            name: ToolName::Fixture,
            arguments: ToolArguments {
                mode: if *sequence == 0 {
                    ToolMode::Normal
                } else {
                    ToolMode::Block
                },
                value: Canary::Value,
            },
        },
        1 => FixtureReply::Text {
            text: ResultText::Verified,
        },
        _ => FixtureReply::Ack {},
    };
    *sequence += 1; // Reserve before any response can be sent.
    Some(response)
}

fn read_request(stream: &mut UnixStream, deadline: Instant) -> Option<Request> {
    let mut line = Vec::new();
    while line.len() < MAX_LINE {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        stream
            .set_read_timeout(Some(CLIENT_WAIT.min(remaining)))
            .ok()?;
        let mut byte = [0];
        if stream.read(&mut byte).ok()? != 1 {
            return None;
        }
        line.push(byte[0]);
        if byte[0] == b'\n' {
            return serde_json::from_slice(&line).ok();
        }
    }
    None
}

fn connection(
    mut stream: UnixStream,
    config: &Config,
    sequence: &mut usize,
    deadline: Instant,
) -> io::Result<bool> {
    let request = read_request(&mut stream, deadline);
    let remaining = deadline.saturating_duration_since(Instant::now());
    // A timeout can produce a refusal only while a small bounded reply window remains.
    // Once the absolute deadline has elapsed, close rather than extending its budget.
    if remaining.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "E2 lifetime expired",
        ));
    }
    stream.set_write_timeout(Some(CLIENT_WAIT.min(remaining)))?;
    let response = request.and_then(|request| reply(&request, config, sequence));
    let valid = response.is_some();
    let response = response.unwrap_or(FixtureReply::Refused {});
    let mut data = serde_json::to_vec(&response)?;
    data.push(b'\n');
    stream.write_all(&data)?;
    Ok(valid)
}

/// Entry selected before normal args, home resolution or kernel construction.
/// This feature-only API is not a production model service.
pub fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let config = Config::parse(args)?;
    let (listener, mut owned) = OwnedSocket::bind(&config.socket).map_err(|e| e.to_string())?;
    let mut output = io::stdout().lock();
    writeln!(output, "{}", json!({"schema":1,"status":"READY","mode":"e2-fixture","kernel_opened":false,"provider_calls":0})).map_err(|e| e.to_string())?;
    output.flush().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + LIFETIME;
    let (mut sequence, mut delivered, mut connections, mut refused) = (0, 0, 0, 0);
    while sequence < 4 && connections < MAX_CONNECTIONS && Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                connections += 1;
                if matches!(
                    connection(stream, &config, &mut sequence, deadline),
                    Ok(true)
                ) {
                    delivered += 1;
                } else {
                    refused += 1;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5))
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    drop(listener);
    owned.cleanup().map_err(|e| e.to_string())?;
    if sequence != 4 || delivered != 4 {
        return Err("E2 fixture incomplete; connection/lifetime grant exhausted".into());
    }
    writeln!(
        output,
        "{}",
        json!({"schema":1,"status":"COMPLETE","mode":"e2-fixture",
        "model_responses":3,"cancellation_acks":1,"requests_refused":refused,
        "kernel_opened":false,"provider_calls":0,"cleanup_verified":true})
    )
    .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn cleanup_preserves_a_replacement_socket() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::Builder::new().prefix("ef-").tempdir()?;
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700))?;
        let path = root.path().join("owned.sock");
        let (original, mut owned) = OwnedSocket::bind(&path)?;
        fs::remove_file(&path)?;
        let replacement = UnixListener::bind(&path)?;
        let identity = fs::symlink_metadata(&path)?.ino();
        assert!(owned.cleanup().is_err());
        drop(owned);
        assert_eq!(fs::symlink_metadata(&path)?.ino(), identity);
        drop((original, replacement));
        Ok(())
    }

    #[test]
    fn cleanup_preserves_a_replacement_regular_file() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::Builder::new().prefix("ef-").tempdir()?;
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700))?;
        let path = root.path().join("owned.sock");
        let (original, mut owned) = OwnedSocket::bind(&path)?;
        fs::remove_file(&path)?;
        fs::write(&path, "preserve owned test fixture")?;
        assert!(owned.cleanup().is_err());
        drop(owned);
        assert_eq!(fs::read_to_string(&path)?, "preserve owned test fixture");
        drop(original);
        Ok(())
    }

    #[test]
    fn slow_client_cannot_extend_the_absolute_deadline() -> Result<(), Box<dyn std::error::Error>> {
        let (server, client) = UnixStream::pair()?;
        let config = Config {
            socket: PathBuf::from("/unused"),
            task: "t".into(),
            run: "r".into(),
        };
        let deadline = Instant::now() + Duration::from_millis(40);
        let server_thread =
            std::thread::spawn(move || connection(server, &config, &mut 0, deadline));
        let mut writer = client.try_clone()?;
        let writer_thread = std::thread::spawn(move || {
            for byte in
                b"{\"task\":\"t\",\"run\":\"r\",\"operation\":\"tool\",\"value\":\"e2-canary\"}\n"
            {
                if writer.write_all(&[*byte]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        client.set_read_timeout(Some(Duration::from_millis(400)))?;
        let mut line = String::new();
        let received = BufReader::new(client).read_line(&mut line);
        writer_thread.join().map_err(|_| "writer panicked")?;
        let server_result = server_thread.join().map_err(|_| "server panicked")?;
        let promptly_closed = matches!(&received, Ok(0))
            || matches!(&received, Err(error) if error.kind() == io::ErrorKind::ConnectionReset);
        assert!(
            promptly_closed,
            "slow client extended the fixed lifetime: {received:?}"
        );
        assert!(
            line.is_empty(),
            "expired connection wrote data after its deadline"
        );
        assert_eq!(
            server_result.err().map(|e| e.kind()),
            Some(io::ErrorKind::TimedOut)
        );
        Ok(())
    }
}
