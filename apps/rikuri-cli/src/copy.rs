//! `rikuri artifact copy`: writes the file Rikuri keeps to a place the owner
//! names. The daemon opens no path a client names (ADR 0021 §5), so this
//! does, and the artifact's own name never decides where.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rikuri_api::{ApiError, ErrorCode, Response, base64};
use serde_json::json;

/// The daemon's answer to `artifact.read`, with the bytes in a new file at
/// `to` instead. Only the owner can read that file, and one that is there
/// already is left as it is.
pub fn copied(mut response: Response, to: &Path) -> Response {
    let Some(result) = &mut response.result else {
        return response;
    };
    let written = match result["base64"].as_str().map(base64::decode) {
        Some(Some(bytes)) => write(to, &bytes).map_err(|e| {
            let why = format!("cannot write {}: {e}", to.display());
            ApiError::new(ErrorCode::InvalidRequest, why)
        }),
        Some(None) => Err(ApiError::new(
            ErrorCode::Internal,
            "the daemon's answer holds no readable bytes",
        )),
        None => Err(ApiError::new(
            ErrorCode::InvalidState,
            "the artifact was forgotten, so there is nothing to copy",
        )),
    };
    if let Err(e) = written {
        return Response::failure(response.request_id.clone(), e);
    }
    if let Some(fields) = result.as_object_mut() {
        fields.remove("base64");
        fields.insert("copied_to".into(), json!(to.to_string_lossy()));
    }
    response
}

/// A file that could not be written whole is not left behind.
fn write(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut new = OpenOptions::new();
    let mut file = new.write(true).create_new(true).mode(0o600).open(to)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        let _ = std::fs::remove_file(to);
    }
    written
}
