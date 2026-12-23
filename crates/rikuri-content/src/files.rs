//! Ciphertext files: one per content item, owner-only, durable before
//! anything refers to them. The master key's file is written the same way.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use rikuri_domain::ContentId;

use crate::ContentError;

const SUFFIX: &str = ".blob";
const TEMP_SUFFIX: &str = ".tmp";

#[derive(Debug)]
pub(crate) struct BlobDir(PathBuf);

pub(crate) fn io(path: &Path, source: std::io::Error) -> ContentError {
    ContentError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// The content ID a file name stands for, if it is one of ours.
pub(crate) fn content_id_of(name: &str) -> Option<ContentId> {
    name.strip_suffix(SUFFIX)?.parse().ok()
}

/// Makes sure `dir` exists, durably, and refuses one that group or others can
/// access.
pub(crate) fn owner_only_dir(dir: &Path) -> Result<(), ContentError> {
    if !dir.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        let existing = dir.ancestors().find(|a| a.exists());
        builder.create(dir).map_err(|e| io(dir, e))?;
        // the new directories' own names must survive a power loss too
        for parent in dir.ancestors().skip(1) {
            let parent = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            sync_dir(parent).map_err(|e| io(parent, e))?;
            if existing.is_none_or(|e| e == parent) {
                break;
            }
        }
    }
    check_owner_only(dir)
}

/// Refuses a directory that is gone or that group or others can access.
pub(crate) fn check_owner_only(dir: &Path) -> Result<(), ContentError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir)
            .map_err(|e| io(dir, e))?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(io(
                dir,
                std::io::Error::new(
                    ErrorKind::PermissionDenied,
                    "group or others can access this directory; Rikuri requires owner-only (chmod 700)",
                ),
            ));
        }
    }
    Ok(())
}

impl BlobDir {
    /// For checking keys only: there are no files behind it.
    pub(crate) fn none() -> BlobDir {
        BlobDir(PathBuf::new())
    }

    pub(crate) fn check(&self) -> Result<(), ContentError> {
        check_owner_only(&self.0)
    }

    pub(crate) fn open(dir: &Path) -> Result<BlobDir, ContentError> {
        owner_only_dir(dir)?;
        Ok(BlobDir(dir.to_path_buf()))
    }

    fn path(&self, id: ContentId) -> PathBuf {
        self.0.join(format!("{id}{SUFFIX}"))
    }

    /// Writes a new file and returns once it would survive a power loss:
    /// temporary name, sync, rename, directory sync. Never replaces a file.
    pub(crate) fn write(&self, id: ContentId, bytes: &[u8]) -> Result<(), ContentError> {
        let path = self.path(id);
        if path.exists() {
            return Err(io(&path, ErrorKind::AlreadyExists.into()));
        }
        let temp = self.0.join(format!("{id}{TEMP_SUFFIX}"));
        write_durably(&self.0, &temp, &path, bytes)
    }

    /// The file's bytes, or `None` if it is missing or longer than `max`.
    pub(crate) fn read(&self, id: ContentId, max: usize) -> Result<Option<Vec<u8>>, ContentError> {
        let path = self.path(id);
        let file = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(&path, e)),
        };
        let mut bytes = Vec::new();
        file.take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io(&path, e))?;
        Ok((bytes.len() <= max).then_some(bytes))
    }

    /// Deletes the files that exist and makes that durable.
    pub(crate) fn remove(&self, ids: &[ContentId]) -> Result<(), ContentError> {
        for id in ids {
            let path = self.path(*id);
            match fs::remove_file(&path) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(io(&path, e)),
                _ => {}
            }
        }
        self.sync().map_err(|e| io(&self.0, e))
    }

    /// Every name in the directory, sorted.
    pub(crate) fn list(&self) -> Result<Vec<String>, ContentError> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.0).map_err(|e| io(&self.0, e))? {
            let entry = entry.map_err(|e| io(&self.0, e))?;
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }

    fn sync(&self) -> std::io::Result<()> {
        sync_dir(&self.0)
    }
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    File::open(dir)?.sync_all()
}

/// Writes `path` in `dir` through `temp`: synced, renamed, directory synced.
/// A failure removes only what this call made.
pub(crate) fn write_durably(
    dir: &Path,
    temp: &Path,
    path: &Path,
    bytes: &[u8],
) -> Result<(), ContentError> {
    write_new(temp, bytes)
        .and_then(|()| undo(temp, fs::rename(temp, path)))
        .and_then(|()| undo(path, sync_dir(dir)))
        .map_err(|e| io(path, e))
}

/// Removes `made`, which the caller just made, if the step after it failed.
/// If that fails too, a file is left: an orphan, listed.
fn undo(made: &Path, step: std::io::Result<()>) -> std::io::Result<()> {
    if step.is_err() {
        let _ = fs::remove_file(made);
    }
    step
}

/// Writes a file that must not exist yet, synced with its directory. A
/// failure removes only what this call made.
pub(crate) fn create_durably(path: &Path, bytes: &[u8]) -> Result<(), ContentError> {
    write_new(path, bytes)
        .and_then(|()| undo(path, sync_dir(parent(path))))
        .map_err(|e| io(path, e))
}

/// Renames `from` to `to`, durably.
pub(crate) fn move_durably(from: &Path, to: &Path) -> Result<(), ContentError> {
    fs::rename(from, to)
        .and_then(|()| sync_dir(parent(to)))
        .map_err(|e| io(from, e))
}

/// The directory `path` is in.
pub(crate) fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Creates `path`, never replacing one. Only once it is created does a
/// failure remove it.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    undo(path, file.write_all(bytes).and_then(|()| file.sync_all()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    const CHILD: &str = "RIKURI_TEST_OUT_OF_FILES";
    const NAME: &str = "files::tests::a_failed_open_deletes_nothing";

    /// The open fails for want of a file handle, with the file there. Runs
    /// itself again under a small limit, so no other test is starved.
    #[test]
    fn a_failed_open_deletes_nothing() {
        if std::env::var_os(CHILD).is_none() {
            let out = Command::new("sh")
                .args(["-c", "ulimit -n 64 && exec \"$0\" --exact \"$1\""])
                .arg(std::env::current_exe().unwrap())
                .arg(NAME)
                .env(CHILD, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success(), "{said}");
            assert!(said.contains("1 passed"), "{said}");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (mine, temp) = (dir.path().join("mine"), dir.path().join("temp"));
        fs::write(&mine, "mine").unwrap();
        fs::write(&temp, "mine too").unwrap();
        let mut held = vec![];
        while let Ok(f) = File::open("/dev/null") {
            held.push(f);
        }
        let created = create_durably(&mine, b"new");
        let written = write_durably(dir.path(), &temp, &mine, b"new");
        drop(held);
        for r in [created, written] {
            let e = r.unwrap_err().to_string();
            assert!(e.contains("open files"), "{e}");
        }
        assert_eq!(fs::read(&mine).unwrap(), b"mine");
        assert_eq!(fs::read(&temp).unwrap(), b"mine too");
    }

    #[test]
    fn a_failed_later_step_is_reported_and_undoes_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let (taken, temp) = (dir.path().join("taken"), dir.path().join("temp"));
        fs::create_dir(&taken).unwrap(); // a file cannot be renamed over it
        assert!(write_durably(dir.path(), &temp, &taken, b"new").is_err());
        assert!(taken.is_dir() && !temp.exists());
    }
}
