//! `rikurid key save|check|restore FILE`: the spare of the master key (ADR
//! 0020 §8). Not commands of the daemon: whatever can reach its socket could
//! ask for the key. They work on the files, and the store's writer lock makes
//! sure no daemon is running on them.

use std::path::Path;

use rikuri_content::{ContentError, Restored};
use rikuri_domain::SystemClock;
use rikuri_storage::{StorageError, Store};

use crate::kernel::{database_path, master_key_path, migrations};

/// What to do with the spare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCommand {
    Save,
    Check,
    Restore,
}

impl KeyCommand {
    pub fn parse(verb: &str) -> Option<KeyCommand> {
        match verb {
            "save" => Some(KeyCommand::Save),
            "check" => Some(KeyCommand::Check),
            "restore" => Some(KeyCommand::Restore),
            _ => None,
        }
    }
}

/// Carries out `command` on the Rikuri home `home` and says what happened.
/// Neither the answer nor an error holds the key.
pub fn run(command: KeyCommand, home: &Path, spare: &Path) -> Result<String, String> {
    let store = open_stopped(home)?;
    let key_file = master_key_path(home);
    let shown = spare.display();
    let done = match command {
        KeyCommand::Save => {
            outside(home, spare, "the spare key")?;
            rikuri_content::save_spare(&key_file, spare, &store).map(|()| {
                format!(
                    "saved the spare key to {shown}\n\
                     It is not locked. Move it off this computer, and delete it here if this is \
                     not its final place."
                )
            })
        }
        KeyCommand::Check => {
            outside(home, spare, "the spare key")?;
            rikuri_content::check_spare(spare, &key_file, &store)
                .map(|()| format!("{shown} is good: it is the key of this Rikuri home"))
        }
        KeyCommand::Restore => {
            rikuri_content::restore_spare(spare, &key_file, &store).map(|r| match r {
                Restored::AlreadyThere => {
                    "nothing to do: the key file already holds this key".into()
                }
                Restored::Placed { aside: None } => {
                    format!("the key is back in {}", key_file.display())
                }
                Restored::Placed { aside: Some(old) } => format!(
                    "the key is back in {}\nWhat was there before is kept in {}",
                    key_file.display(),
                    old.display()
                ),
            })
        }
    };
    done.map_err(|e: ContentError| e.to_string())
}

/// The store of the home, which must exist, with its daemon stopped.
pub(crate) fn open_stopped(home: &Path) -> Result<Store, String> {
    let db = database_path(home);
    // opening would make one, and a mistyped --home would look like success
    if !db.is_file() {
        return Err(format!("there is no Rikuri home at {}", home.display()));
    }
    Store::open(&db, Box::new(SystemClock), migrations()).map_err(|e| match e {
        StorageError::InUse { .. } => "rikurid is running on this home; stop it first".into(),
        other => other.to_string(),
    })
}

/// Refuses `what`, a spare or a backup, inside the home: both would be lost
/// together, and a copy of the home would carry its key along.
pub(crate) fn outside(home: &Path, spare: &Path, what: &str) -> Result<(), String> {
    let dir = match spare.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let real = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("cannot use {}: {e}", p.display()))
    };
    let dir = real(dir)?;
    // `keys` may be a link to another place, and is missing if it was lost
    let keys = master_key_path(home).parent().map(real);
    if dir.starts_with(real(home)?) || matches!(&keys, Some(Ok(k)) if dir.starts_with(k)) {
        return Err(format!("{what} must not be kept inside the Rikuri home"));
    }
    Ok(())
}
