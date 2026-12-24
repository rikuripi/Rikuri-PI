//! The local socket server: one JSON request line per connection, then its
//! payload if it announces one, and one JSON response line back
//! (`rikuri-api`). The socket lives in an owner-only directory and is itself
//! owner-only. Requests are logged by command and outcome only, never by
//! parameters, which can hold owner content.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rikuri_api::{ApiError, ErrorCode, MAX_REQUEST_BYTES, Request, Response};
use rikuri_domain::bounded;

use crate::Kernel;

/// How long the server waits for a client to send its request line.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// The socket path inside a Rikuri home directory.
pub fn socket_path(home: &Path) -> PathBuf {
    home.join("run").join("rikurid.sock")
}

/// The longest socket path accepted. Unix socket addresses hold about 104
/// bytes on macOS and 108 on Linux; the smaller limit keeps both working.
pub const MAX_SOCKET_PATH_BYTES: usize = 103;

/// Binds the socket. Refuses if another daemon answers on it; replaces a
/// stale socket left by a daemon that died; refuses, and never deletes,
/// anything at the path that is not a socket (a regular file, a directory,
/// a symlink).
pub fn bind(socket: &Path) -> io::Result<UnixListener> {
    let len = socket.as_os_str().len();
    if len > MAX_SOCKET_PATH_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "socket path is {len} bytes; Unix sockets allow at most {MAX_SOCKET_PATH_BYTES} here. \
                 Pass --socket with a shorter path (for example under $XDG_RUNTIME_DIR)"
            ),
        ));
    }
    // The directory must be owner-only: the socket exists with the umask's
    // mode between `bind` and the `chmod` below, and the directory is what
    // keeps others out in that window. Checked after creating too, since a
    // recursive create succeeds on a directory that appeared meanwhile.
    let dir = match socket.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    if !dir.exists() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(dir)?;
    }
    refuse_if_shared(dir)?;
    match std::fs::symlink_metadata(socket) {
        Ok(meta) => {
            use std::os::unix::fs::FileTypeExt;
            if !meta.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!(
                        "{} exists and is not a socket; refusing to replace it",
                        socket.display()
                    ),
                ));
            }
            if UnixStream::connect(socket).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!("another rikurid is already serving {}", socket.display()),
                ));
            }
            std::fs::remove_file(socket)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(socket)?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(listener)
}

/// Serves connections one at a time until the listener fails.
pub fn serve(kernel: &Kernel, listener: &UnixListener, log: &mut dyn Write) -> io::Result<()> {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                if let Err(e) = handle_connection(kernel, stream, log) {
                    let _ = writeln!(log, "rikurid: connection error: {e}");
                }
            }
            Err(e) => {
                let _ = writeln!(log, "rikurid: accept failed: {e}");
            }
        }
    }
    Ok(())
}

fn handle_connection(kernel: &Kernel, stream: UnixStream, log: &mut dyn Write) -> io::Result<()> {
    stream.set_read_timeout(Some(REQUEST_TIMEOUT))?;
    let writer = stream.try_clone()?;
    let limit = u64::try_from(MAX_REQUEST_BYTES + 1).unwrap_or(u64::MAX);
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let read = (&mut reader).take(limit).read_line(&mut line);
    let response = match read {
        Ok(_) if !line.ends_with('\n') => refuse(format!(
            "request must be one JSON line of at most {MAX_REQUEST_BYTES} bytes"
        )),
        Ok(_) => match serde_json::from_str::<Request>(line.trim_end()) {
            Ok(req) => {
                // refused before any of the payload is read
                let response = match req.payload_len() {
                    Ok(n) => match payload(&mut reader, n) {
                        Ok(payload) => kernel.handle_with(&req, &payload),
                        Err(e) => Response::failure(req.request_id.clone(), e),
                    },
                    Err(e) => Response::failure(req.request_id.clone(), e),
                };
                // the command name is client text: escaped and bounded so it
                // cannot forge or flood log lines
                log_outcome(log, &bounded(&req.command), &response);
                return send(writer, &response);
            }
            Err(e) => refuse(format!(
                "malformed request envelope: {}",
                bounded(&e.to_string())
            )),
        },
        Err(e) => refuse(format!(
            "could not read the request: {}",
            bounded(&e.to_string())
        )),
    };
    log_outcome(log, "(unparsed request)", &response);
    send(writer, &response)
}

/// Reads the `n` bytes a request announced. They are held in memory as they
/// come, so announcing many costs nothing.
fn payload(reader: &mut impl Read, n: usize) -> Result<Vec<u8>, ApiError> {
    let mut bytes = vec![];
    let limit = u64::try_from(n).unwrap_or(u64::MAX);
    let read = reader.take(limit).read_to_end(&mut bytes);
    match read {
        Ok(got) if got == n => Ok(bytes),
        Ok(got) => Err(format!("ended after {got} of {n} bytes")),
        Err(e) => Err(format!("could not be read: {}", bounded(&e.to_string()))),
    }
    .map_err(|why| ApiError::new(ErrorCode::InvalidRequest, format!("the payload {why}")))
}

/// Logs a request by command and outcome only, never by parameters. A refused
/// export also names its importer, code and item (Architecture §41.7): all
/// of them fixed words of the program or a number.
fn log_outcome(log: &mut dyn Write, command: &str, response: &Response) {
    let outcome = response.error.as_ref().map_or("ok", |e| e.code.as_str());
    let details = response.error.as_ref().map(|e| &e.details);
    let of = |field: &str| details.and_then(|d| d.get(field)).filter(|v| !v.is_null());
    let word = |field: &str| of(field).and_then(|v| v.as_str());
    let mut why = String::new();
    if let (Some(importer), Some(code)) = (word("importer"), word("import")) {
        let item = of("item").map(|i| format!(" at item {i}"));
        why = format!(" ({importer}: {code}{})", item.unwrap_or_default());
    }
    let _ = writeln!(log, "rikurid: {command} -> {outcome}{why}");
}

fn send(mut writer: UnixStream, response: &Response) -> io::Result<()> {
    let mut out = serde_json::to_string(response).map_err(io::Error::other)?;
    out.push('\n');
    writer.write_all(out.as_bytes())?;
    writer.flush()
}

/// Refuses a socket directory that group or others can access.
fn refuse_if_shared(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir)?.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "the socket directory {} has mode {mode:o}, so group or others can access it; \
                 Rikuri requires an owner-only directory (chmod 700), or pass --socket with a \
                 path in one",
                dir.display()
            ),
        ));
    }
    Ok(())
}

fn refuse(message: String) -> Response {
    Response::failure(None, ApiError::new(ErrorCode::InvalidRequest, message))
}
