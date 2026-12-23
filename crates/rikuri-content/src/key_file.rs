//! The master key's file (ADR 0020 §7): one line of text, readable only by
//! the owner, made once and never replaced.

use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;

use rikuri_storage::{Store, Tx};
use zeroize::Zeroizing;

use crate::cipher::{Cipher, KEY_BYTES, SecretKey, XChaCha};
use crate::{ContentError, files};

/// What the line starts with, so the file says what it is.
const LABEL: &str = "rikuri-master-key-1 ";

/// More than a key's line needs; a longer file is not one.
const MAX_FILE_BYTES: u64 = 256;

/// The master key kept in `path`. If there is no file and `store` protects
/// no content yet, makes a new key there first, durable before it is used.
/// If content is already protected, a missing file is
/// [`ContentError::MasterKeyMissing`]: a new key could not open that content.
///
/// The caller holds `store` open, whose writer lock keeps a second daemon
/// from making another key at the same time.
pub fn master_key(path: &Path, store: &Store) -> Result<SecretKey, ContentError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    files::owner_only_dir(dir)?;
    if let Some(key) = read(path)? {
        return Ok(key);
    }
    if store.read(protects_content)? {
        return Err(ContentError::MasterKeyMissing {
            path: path.display().to_string(),
        });
    }
    let mut key = SecretKey([0u8; KEY_BYTES]);
    XChaCha.random(&mut key.0)?;
    place(path, &key)?;
    // what later starts will read, not what was meant to be written
    read(path)?.ok_or_else(|| files::io(path, ErrorKind::NotFound.into()))
}

/// Writes `key` to `path`, where the caller has seen that nothing is.
pub(crate) fn place(path: &Path, key: &SecretKey) -> Result<(), ContentError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let temp = path.with_extension("tmp");
    // left by a crash before the rename: never the only copy of a key in use
    if temp.exists() {
        fs::remove_file(&temp).map_err(|e| files::io(&temp, e))?;
    }
    files::write_durably(dir, &temp, path, line(key).as_bytes())
}

/// Whether the file is one that group or others can access.
pub(crate) fn is_shared(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o077 != 0)
    }
    #[cfg(not(unix))]
    false
}

/// Checks that the file still holds `key`, and only for the owner. Makes and
/// changes nothing.
pub(crate) fn check(path: &Path, key: &SecretKey) -> Result<(), ContentError> {
    let stored = read(path)?.ok_or_else(|| ContentError::MasterKeyMissing {
        path: path.display().to_string(),
    })?;
    if stored.as_bytes() != key.as_bytes() {
        return Err(ContentError::MasterKeyFile {
            path: path.display().to_string(),
            reason: "it is not the key in use",
        });
    }
    files::check_owner_only(path.parent().unwrap_or(Path::new(".")))
}

/// Whether any space already has a key wrapped by some master key.
pub(crate) fn protects_content(tx: &Tx<'_>) -> Result<bool, ContentError> {
    Ok(
        tx.query_row("SELECT EXISTS (SELECT 1 FROM content_space_key)", [], |r| {
            r.get(0)
        })?,
    )
}

fn line(key: &SecretKey) -> Zeroizing<String> {
    let mut line = Zeroizing::new(String::with_capacity(LABEL.len() + 2 * KEY_BYTES + 1));
    line.push_str(LABEL);
    for digit in hex(key) {
        line.push(digit);
    }
    line.push('\n');
    line
}

/// The key's 64 hexadecimal digits.
pub(crate) fn hex(key: &SecretKey) -> impl Iterator<Item = char> + '_ {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    key.as_bytes()
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|d| char::from(DIGITS[usize::from(d)]))
}

/// The key in the file, `None` if there is no file.
pub(crate) fn read(path: &Path) -> Result<Option<SecretKey>, ContentError> {
    let refused = |reason| ContentError::MasterKeyFile {
        path: path.display().to_string(),
        reason,
    };
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(files::io(path, e)),
    };
    if !meta.is_file() {
        return Err(refused("it is not a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(refused(
                "group or others can access it; Rikuri requires owner-only (chmod 600)",
            ));
        }
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(512));
    File::open(path)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| files::io(path, e))?;
    parse(&bytes)
        .map(Some)
        .ok_or_else(|| refused("it does not hold a Rikuri master key"))
}

fn parse(bytes: &[u8]) -> Option<SecretKey> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let digits = std::str::from_utf8(bytes)
        .ok()?
        .trim_end()
        .strip_prefix(LABEL)?
        .as_bytes();
    from_hex(digits)
}

pub(crate) fn from_hex(digits: &[u8]) -> Option<SecretKey> {
    if digits.len() != 2 * KEY_BYTES {
        return None;
    }
    let digit = |b: u8| u8::try_from(char::from(b).to_digit(16)?).ok();
    let mut key = SecretKey([0u8; KEY_BYTES]);
    for (byte, pair) in key.0.iter_mut().zip(digits.as_chunks::<2>().0) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(key)
}
