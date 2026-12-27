//! The local-socket client: one request line out, one response line in.
//! Used by the CLI and by test harnesses, so every caller speaks the
//! protocol the same way. The daemon is reached through a Unix domain socket
//! in the owner-only data directory. An import's files follow its line.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use crate::{ApiError, ErrorCode, MAX_REQUEST_BYTES, Request, Response, command};

/// How long a client waits for the daemon's answer.
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long it waits for the answer to a request with a payload.
pub const PAYLOAD_RESPONSE_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// How long it waits for a search: the first one after the daemon starts reads
/// every stored text to build the index.
pub const SEARCH_RESPONSE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// How long it waits for the generated pages to be written or compared.
pub const PROJECTION_RESPONSE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Sends `request` to the daemon listening on `socket` and returns its
/// response. Any failure to connect, write or read a complete response is a
/// client-side `daemon_unavailable` response: whether the command was applied
/// is then unknown, and the caller retries with the same idempotency key. A
/// request over a size limit, or whose payload is not the length it
/// announces, is never sent and is `invalid_request`.
pub fn send(socket: &Path, request: &Request) -> Response {
    send_with(socket, request, &[])
}

/// As [`send`], with the payload that [`Request::payload_bytes`] announces.
pub fn send_with(socket: &Path, request: &Request, payload: &[u8]) -> Response {
    let line = match serde_json::to_string(request) {
        Ok(line) if line.len() <= MAX_REQUEST_BYTES => line,
        Ok(line) => {
            return Response::failure(
                request.request_id.clone(),
                ApiError::new(
                    ErrorCode::InvalidRequest,
                    format!(
                        "the request is {} bytes and was not sent; the limit is {MAX_REQUEST_BYTES}",
                        line.len()
                    ),
                ),
            );
        }
        Err(e) => {
            return Response::failure(
                request.request_id.clone(),
                ApiError::new(ErrorCode::InvalidRequest, e.to_string()),
            );
        }
    };
    // the daemon would wait for bytes that never come
    let announced = request
        .payload_len()
        .and_then(|n| match n == payload.len() {
            true => Ok(()),
            false => Err(ApiError::new(
                ErrorCode::InvalidRequest,
                format!(
                    "the request announces a payload of {n} bytes, not {}, and was not sent",
                    payload.len()
                ),
            )),
        });
    if let Err(e) = announced {
        return Response::failure(request.request_id.clone(), e);
    }
    match exchange(socket, line, payload, timeout_for(request, payload)) {
        Ok(response) => response,
        Err(reason) => Response::failure(
            request.request_id.clone(),
            ApiError::new(
                ErrorCode::DaemonUnavailable,
                format!("no response from rikurid at {}: {reason}", socket.display()),
            ),
        ),
    }
}

fn timeout_for(request: &Request, payload: &[u8]) -> Duration {
    match payload {
        [] if request.command == command::SEARCH_RUN => SEARCH_RESPONSE_TIMEOUT,
        [] if matches!(
            request.command.as_str(),
            command::PROJECTION_BUILD | command::PROJECTION_STATUS | command::ARTIFACT_READ
        ) =>
        {
            PROJECTION_RESPONSE_TIMEOUT
        }
        [] => RESPONSE_TIMEOUT,
        _ => PAYLOAD_RESPONSE_TIMEOUT,
    }
}

fn exchange(
    socket: &Path,
    mut line: String,
    payload: &[u8],
    timeout: Duration,
) -> Result<Response, String> {
    line.push('\n');
    let mut stream = UnixStream::connect(socket).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    // a daemon that refuses the request line reads no payload: its answer
    // says why, and a broken pipe does not
    let sent = stream.write_all(payload).and_then(|()| stream.flush());
    let mut reader = BufReader::new(stream);
    let mut answer = String::new();
    let read = reader.read_line(&mut answer);
    if answer.is_empty() {
        sent.map_err(|e| e.to_string())?;
    }
    let n = read.map_err(|e| e.to_string())?;
    if n == 0 || !answer.ends_with('\n') {
        return Err("connection closed before a complete response".into());
    }
    serde_json::from_str(answer.trim_end()).map_err(|e| format!("malformed response: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_long_work_is_waited_for_longer() {
        let request = |command| Request::new(command, serde_json::json!({}));
        let health = request(command::SYSTEM_HEALTH);
        assert_eq!(timeout_for(&health, b""), RESPONSE_TIMEOUT);
        assert_eq!(timeout_for(&health, b"x"), Duration::from_secs(3600));
        let search = request(command::SEARCH_RUN);
        assert_eq!(timeout_for(&search, b""), Duration::from_secs(600));
        for command in [
            command::PROJECTION_BUILD,
            command::PROJECTION_STATUS,
            command::ARTIFACT_READ,
        ] {
            assert_eq!(
                timeout_for(&request(command), b""),
                Duration::from_secs(600)
            );
        }
        let edits = request(command::PROJECTION_EDITS);
        assert_eq!(timeout_for(&edits, b""), RESPONSE_TIMEOUT);
        assert!(RESPONSE_TIMEOUT < SEARCH_RESPONSE_TIMEOUT);
    }
}
