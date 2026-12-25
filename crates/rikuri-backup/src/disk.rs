//! Files of a backup folder: written so that they survive a power loss, and
//! read as something that may have been changed.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

use rikuri_content::BackupKey;
use zeroize::Zeroizing;

use crate::BackupError;

/// Called before each change to the disk. Production gives `Ok`; a test
/// stops there, or fails as a full disk would.
pub type Step<'a> = &'a dyn Fn() -> std::io::Result<()>;

/// Each sealed file begins with this and the key's public name.
const LABEL: &str = "rikuri-backup-1 ";
const ID_CHARS: usize = 32;

pub(crate) fn io(path: &Path) -> impl Fn(std::io::Error) -> BackupError {
    let path = path.display().to_string();
    move |source| BackupError::Io {
        path: path.clone(),
        source,
    }
}

pub(crate) fn damaged(path: &Path, reason: &'static str) -> BackupError {
    BackupError::Damaged {
        path: path.display().to_string(),
        reason,
    }
}

/// Writes a file that must not exist yet, and syncs it.
pub(crate) fn write_new(path: &Path, bytes: &[u8], step: Step<'_>) -> Result<(), BackupError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    step()
        .and_then(|()| options.open(path))
        .and_then(|mut file| {
            step()?;
            file.write_all(bytes)?;
            file.sync_all()
        })
        .map_err(io(path))
}

/// Writes `path` whole or not at all, replacing what is there.
pub(crate) fn replace(path: &Path, bytes: &[u8], step: Step<'_>) -> Result<(), BackupError> {
    let temp = path.with_extension("tmp");
    // left by a write that was cut short
    match fs::remove_file(&temp) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(&temp)(e)),
        _ => {}
    }
    write_new(&temp, bytes, step)?;
    rename(&temp, path, step)
}

/// Renames, durably, within one directory.
pub(crate) fn rename(from: &Path, to: &Path, step: Step<'_>) -> Result<(), BackupError> {
    step()
        .and_then(|()| fs::rename(from, to))
        .map_err(io(from))?;
    sync_dir(to.parent().unwrap_or(Path::new(".")))
}

pub(crate) fn sync_dir(dir: &Path) -> Result<(), BackupError> {
    File::open(dir).and_then(|d| d.sync_all()).map_err(io(dir))
}

/// The file's bytes. One longer than `max` is damaged.
pub(crate) fn read(path: &Path, max: u64) -> Result<Vec<u8>, BackupError> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(BackupError::Missing {
                path: path.display().to_string(),
            });
        }
        Err(e) => return Err(io(path)(e)),
    };
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(io(path))?;
    if bytes.len() as u64 > max {
        return Err(damaged(path, "it is longer than it was made"));
    }
    Ok(bytes)
}

/// `plain` as the bytes of a sealed file.
pub(crate) fn seal(key: &BackupKey, what: &str, plain: &[u8]) -> Result<Vec<u8>, BackupError> {
    let mut bytes = format!("{LABEL}{}\n", key.id()).into_bytes();
    bytes.extend(key.seal(what, plain)?);
    Ok(bytes)
}

/// Reads a sealed file, which must be `what` and nothing else.
pub(crate) fn open(
    path: &Path,
    key: &BackupKey,
    what: &str,
    max: u64,
) -> Result<Zeroizing<Vec<u8>>, BackupError> {
    let bytes = read(path, max)?;
    let (id, sealed) = bytes
        .strip_prefix(LABEL.as_bytes())
        .and_then(|rest| rest.split_at_checked(ID_CHARS))
        .and_then(|(id, rest)| Some((id, rest.strip_prefix(b"\n")?)))
        .ok_or_else(|| damaged(path, "it does not begin as a Rikuri backup file does"))?;
    if id != key.id().as_bytes() {
        return Err(BackupError::OtherKey {
            path: path.display().to_string(),
        });
    }
    key.open(what, sealed)
        .ok_or_else(|| damaged(path, "it is not what was written"))
}
