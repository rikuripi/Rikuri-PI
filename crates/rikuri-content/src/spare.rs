//! The spare key (ADR 0020 §8): the master key as text for the owner to keep
//! away from the computer, and its way back. Works on the files, with the
//! daemon stopped: the caller's open [`Store`] holds the writer lock.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use rikuri_storage::Store;
use zeroize::Zeroizing;

use crate::cipher::{KEY_BYTES, SecretKey};
use crate::{ContentError, ContentStore, files, key_file, master_key_id};

/// What the key's digits come after, so a person can find them.
const LABEL: &str = "rikuri-spare-key-1";

const EXPLANATION: &str = "\
Rikuri spare key. Keep it away from the computer: on paper, on a USB stick or
in a password manager. It is not locked. Whoever has it and your Rikuri folder
can read everything stored there.

To use it, stop rikurid and run: rikurid key restore THIS-FILE
If you type it in again, only what follows is needed.

";

/// More than a spare needs, also with notes the owner added above the key.
const MAX_FILE_BYTES: u64 = 16 * 1024;

/// Digits of the key's name that follow the key, to catch a typing mistake.
const CHECK_DIGITS: usize = 8;

/// Beside the key file: the name of the key a spare was last seen of.
const NOTE: &str = "spare-saved";

/// What [`restore_spare`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Restored {
    /// The key file already holds this key; nothing changed.
    AlreadyThere,
    /// The key is back. What was in its place, if anything, is now `aside`.
    Placed { aside: Option<PathBuf> },
}

/// Writes the master key in `key_file` to the new file `spare`, once it is
/// known to open what `store` holds.
pub fn save_spare(key_file: &Path, spare: &Path, store: &Store) -> Result<(), ContentError> {
    let Some(key) = key_file::read(key_file)? else {
        if store.read(key_file::protects_content)? {
            return Err(ContentError::MasterKeyMissing {
                path: key_file.display().to_string(),
            });
        }
        return Err(refused(
            spare,
            "there is no key yet; starting rikurid makes one",
        ));
    };
    opens(&key, store)?;
    files::create_durably(spare, text(&key).as_bytes())?;
    if !read(spare).is_ok_and(|k| k.as_bytes() == key.as_bytes()) {
        // this call made it: an unlocked key must not be left unmentioned
        let _ = fs::remove_file(spare);
        return Err(refused(
            spare,
            "it did not read back as written; make sure no file is left there",
        ));
    }
    note(key_file, &key);
    Ok(())
}

/// Checks that the key in `spare` opens everything `store` protects or, if
/// that is nothing yet, that it is the key in `key_file`.
pub fn check_spare(spare: &Path, key_file: &Path, store: &Store) -> Result<(), ContentError> {
    let key = usable(spare, key_file, store)?;
    note(key_file, &key);
    Ok(())
}

/// Puts the key in `spare` back into `key_file`, if [`check_spare`] accepts
/// it. A crash part way leaves no key file, and running it again finishes.
pub fn restore_spare(
    spare: &Path,
    key_file: &Path,
    store: &Store,
) -> Result<Restored, ContentError> {
    let key = usable(spare, key_file, store)?;
    files::owner_only_dir(files::parent(key_file))?;
    let aside = match key_file::read(key_file) {
        Ok(Some(k)) if k.as_bytes() == key.as_bytes() => {
            note(key_file, &key);
            return Ok(Restored::AlreadyThere);
        }
        Ok(None) => None,
        // moved aside, a key that others can read would stay readable
        Err(e) if key_file::is_shared(key_file) => return Err(e),
        // another key, or something that is not one
        Ok(Some(_)) | Err(ContentError::MasterKeyFile { .. }) => Some(move_aside(key_file)?),
        Err(e) => return Err(e),
    };
    key_file::place(key_file, &key)?;
    key_file::check(key_file, &key)?;
    note(key_file, &key);
    Ok(Restored::Placed { aside })
}

/// Puts the key in `spare` into a home that has none yet, whose `store` came
/// out of a backup that this key opened (ADR 0014).
pub fn place_spare(spare: &Path, key_file: &Path, store: &Store) -> Result<(), ContentError> {
    let key = read(spare)?;
    opens(&key, store)?;
    if fs::symlink_metadata(key_file).is_ok() {
        return Err(refused(key_file, "there is a key already"));
    }
    files::owner_only_dir(files::parent(key_file))?;
    key_file::place(key_file, &key)?;
    key_file::check(key_file, &key)?;
    note(key_file, &key);
    Ok(())
}

/// Whether a spare of the key in use was ever saved, checked or used here. It
/// says nothing about where that spare is now.
pub fn spare_was_saved(key_file: &Path, content: &ContentStore) -> bool {
    fs::read_to_string(key_file.with_file_name(NOTE)).is_ok_and(|id| id == content.master_id)
}

/// Remembers that a spare exists. If this fails, health goes on asking for a
/// spare, which is the safe mistake.
fn note(key_file: &Path, key: &SecretKey) {
    let path = key_file.with_file_name(NOTE);
    let temp = path.with_extension("tmp");
    let _ = fs::remove_file(&temp);
    let id = master_key_id(key);
    let _ = files::write_durably(files::parent(&path), &temp, &path, id.as_bytes());
}

fn usable(spare: &Path, key_file: &Path, store: &Store) -> Result<SecretKey, ContentError> {
    let key = read(spare)?;
    if store.read(key_file::protects_content)? {
        opens(&key, store).map_err(|e| match e {
            ContentError::WrongMasterKey => {
                refused(spare, "it is not the key of the content stored here")
            }
            other => other,
        })?;
    } else if !key_file::read(key_file)?.is_some_and(|k| k.as_bytes() == key.as_bytes()) {
        return Err(refused(
            spare,
            "it is not the key in use, and no content is stored here that could need it",
        ));
    }
    Ok(key)
}

/// Checks that `key` opens every space's key.
fn opens(key: &SecretKey, store: &Store) -> Result<(), ContentError> {
    let content = ContentStore::without_files(SecretKey::from_bytes(*key.as_bytes()));
    store.read(|tx| content.check_keys(tx))
}

/// Renames `path` to the first free `<name>.replaced-<n>`.
fn move_aside(path: &Path) -> Result<PathBuf, ContentError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut n = 1u32;
    loop {
        let aside = path.with_file_name(format!("{name}.replaced-{n}"));
        if fs::symlink_metadata(&aside).is_err() {
            files::move_durably(path, &aside)?;
            return Ok(aside);
        }
        n += 1;
    }
}

fn text(key: &SecretKey) -> Zeroizing<String> {
    // sized up front: growing would leave an unwiped copy behind
    let mut out = Zeroizing::new(String::with_capacity(EXPLANATION.len() + 256));
    out.push_str(EXPLANATION);
    out.push_str(LABEL);
    let check = master_key_id(key);
    let digits = key_file::hex(key).chain(check.chars().take(CHECK_DIGITS));
    for (i, digit) in digits.enumerate() {
        match i {
            _ if i % 24 == 0 => out.push('\n'),
            _ if i % 4 == 0 => out.push(' '),
            _ => {}
        }
        out.push(digit);
    }
    out.push('\n');
    out
}

pub(crate) fn read(spare: &Path) -> Result<SecretKey, ContentError> {
    // a pipe would wait for ever, with the store locked
    if !fs::metadata(spare)
        .map_err(|e| files::io(spare, e))?
        .is_file()
    {
        return Err(refused(spare, "it is not a file"));
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(2 * MAX_FILE_BYTES as usize));
    File::open(spare)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| files::io(spare, e))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(refused(spare, "it is too long to be one"));
    }
    parse(&bytes).map_err(|reason| refused(spare, reason))
}

/// Finds the key after the label. Spaces, dashes, line breaks and capitals
/// do not matter, so it can be typed from paper.
fn parse(bytes: &[u8]) -> Result<SecretKey, &'static str> {
    let at = bytes
        .windows(LABEL.len())
        .position(|w| w.eq_ignore_ascii_case(LABEL.as_bytes()))
        .ok_or("it does not hold a Rikuri spare key")?;
    let mut digits = Zeroizing::new(Vec::with_capacity(bytes.len()));
    digits.extend(
        bytes[at + LABEL.len()..]
            .iter()
            .filter(|b| !b.is_ascii_whitespace() && **b != b'-')
            .map(u8::to_ascii_lowercase),
    );
    if digits.len() != 2 * KEY_BYTES + CHECK_DIGITS {
        return Err("characters are missing or left over after the label");
    }
    let (key, check) = digits.split_at(2 * KEY_BYTES);
    let key = key_file::from_hex(key).ok_or("it has a character other than 0-9 and a-f")?;
    if &master_key_id(&key).as_bytes()[..CHECK_DIGITS] != check {
        return Err("a character is wrong; compare it with the original");
    }
    Ok(key)
}

fn refused(spare: &Path, reason: &'static str) -> ContentError {
    ContentError::SpareKey {
        path: spare.display().to_string(),
        reason,
    }
}
