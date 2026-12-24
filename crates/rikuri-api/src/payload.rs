//! The files of an export, sent after the request line that names their
//! length ([`crate::Request::payload_bytes`]). The client reads the files, so
//! the daemon needs no access to them and opens no path a client names.
//!
//! Each file is one JSON line, `{"path": "...", "bytes": N}`, and then its N
//! bytes. A path is only a name inside the export.

use serde::{Deserialize, Serialize};

use crate::{ApiError, ErrorCode};

/// The most bytes in one payload. The daemon holds all of it in memory.
pub const MAX_PAYLOAD_BYTES: usize = 512 * 1024 * 1024;

/// The longest path of a file, in bytes.
pub const MAX_PATH_BYTES: usize = 4096;

/// One file of an export.
#[derive(Clone, PartialEq, Eq)]
pub struct PayloadFile<'a> {
    /// Relative to the export, with `/` between names.
    pub path: String,
    pub bytes: &'a [u8],
}

/// Never shows the path or what is in the file.
impl std::fmt::Debug for PayloadFile<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PayloadFile")
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    path: String,
    bytes: usize,
}

fn refuse(why: &str) -> ApiError {
    ApiError::new(ErrorCode::InvalidRequest, format!("the payload {why}"))
}

/// Puts files into one payload.
pub fn join(files: &[PayloadFile<'_>]) -> Result<Vec<u8>, ApiError> {
    let mut out = vec![];
    for file in files {
        let header = Header {
            path: file.path.clone(),
            bytes: file.bytes.len(),
        };
        serde_json::to_writer(&mut out, &header).map_err(|_| refuse("cannot be written"))?;
        out.push(b'\n');
        out.extend_from_slice(file.bytes);
    }
    Ok(out)
}

/// The files of a payload, in the order they were sent.
pub fn split(mut payload: &[u8]) -> Result<Vec<PayloadFile<'_>>, ApiError> {
    let mut files = vec![];
    let mut paths = std::collections::HashSet::new();
    while !payload.is_empty() {
        let line_end = payload
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(|| refuse("has a file without a header line"))?;
        let (line, rest) = payload.split_at(line_end);
        let header: Header =
            serde_json::from_slice(line).map_err(|_| refuse("has a malformed file header"))?;
        if !is_path(&header.path) {
            return Err(refuse(
                "names a file by something other than a relative path",
            ));
        }
        let (bytes, rest) = rest
            .get(1..)
            .and_then(|rest| rest.split_at_checked(header.bytes))
            .ok_or_else(|| refuse("ends inside a file"))?;
        if !paths.insert(header.path.clone()) {
            return Err(refuse("has two files with the same path"));
        }
        files.push(PayloadFile {
            path: header.path,
            bytes,
        });
        payload = rest;
    }
    Ok(files)
}

/// Whether `path` names a place inside the export.
fn is_path(path: &str) -> bool {
    path.len() <= MAX_PATH_BYTES
        && !path.contains('\0')
        && path.split('/').all(|name| !matches!(name, "" | "." | ".."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file<'a>(path: &str, bytes: &'a [u8]) -> PayloadFile<'a> {
        PayloadFile {
            path: path.into(),
            bytes,
        }
    }

    #[test]
    fn the_limit_is_the_documented_one() {
        assert_eq!(MAX_PAYLOAD_BYTES, 536_870_912);
    }

    #[test]
    fn files_come_back_as_they_were_sent() {
        let files = [
            file("a.json", b"{}\n{\"path\":\"x\",\"bytes\":1}\nz"),
            file("empty", b""),
            file("d \"q\"/\u{1f512}\n.md", &[0, 255, 10]),
        ];
        assert_eq!(split(&join(&files).unwrap()).unwrap(), files);
        assert_eq!(split(b"").unwrap(), []);
    }

    #[test]
    fn a_payload_cut_anywhere_is_refused_or_has_fewer_files() {
        let whole = join(&[file("a", b"one\n"), file("b", b"two")]).unwrap();
        let first = join(&[file("a", b"one\n")]).unwrap().len();
        for cut in 1..whole.len() {
            let r = split(&whole[..cut]);
            assert_eq!(r.is_ok(), cut == first, "cut at {cut}: {r:?}");
        }
    }

    #[test]
    fn a_path_must_stay_inside_the_export() {
        let long = "x".repeat(MAX_PATH_BYTES);
        for (path, fine) in [
            ("a/b..c/.d", true),
            (long.as_str(), true),
            (&format!("{long}x"), false),
            ("", false),
            ("/etc/passwd", false),
            ("a//b", false),
            ("a/", false),
            ("./a", false),
            ("a/../b", false),
            ("a\0b", false),
        ] {
            let r = split(&join(&[file(path, b"")]).unwrap()).map(|f| f.len());
            assert_eq!(r.is_ok(), fine, "{path:?}: {r:?}");
        }
    }

    #[test]
    fn two_files_with_one_path_and_bad_headers_are_refused() {
        let twice = join(&[file("a", b"1"), file("a", b"2")]).unwrap();
        for bytes in [
            &twice[..],
            b"\n",
            b"{\"path\":\"a\"}\n",
            b"{\"path\":\"a\",\"bytes\":-1}\n",
            b"{\"path\":\"a\",\"bytes\":0,\"mode\":7}\n",
        ] {
            let e = split(bytes).unwrap_err();
            assert_eq!(e.code, ErrorCode::InvalidRequest);
        }
        let shown = format!("{:?}", file("secret", b"hidden"));
        assert_eq!(shown, "PayloadFile { bytes: 6, .. }");
    }
}
