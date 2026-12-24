//! What is in a project's folder now.
//!
//! Git can run commands that a repository's own settings name, so Git is not
//! asked: the few small files that say which commit is checked out are read
//! directly, and what they say is checked before it is passed on.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

use serde::Serialize;

/// A folder that is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    /// None if the folder itself has no `.git`.
    pub git: Option<Git>,
}

/// What a Git folder has checked out. `None` means not known: a new branch
/// without a commit, a linked worktree, or a way of storing it that is not
/// read here. Changes that are not committed are not looked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Git {
    pub branch: Option<String>,
    pub commit: Option<String>,
}

/// Why a folder cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Miss {
    #[error("there is nothing at this path any more")]
    Gone,
    #[error("this path is not a folder")]
    NotAFolder,
    #[error("this path leads somewhere else now, through a symbolic link")]
    LeadsElsewhere,
    #[error("this folder cannot be read")]
    Unreadable,
}

impl Miss {
    pub const fn as_str(self) -> &'static str {
        match self {
            Miss::Gone => "gone",
            Miss::NotAFolder => "not_a_folder",
            Miss::LeadsElsewhere => "leads_elsewhere",
            Miss::Unreadable => "unreadable",
        }
    }
}

/// Looks at `folder`, which must be a real path: one that no symbolic link
/// is part of.
pub fn look(folder: &Path) -> Result<Found, Miss> {
    let real = folder.canonicalize().map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Miss::Gone,
        _ => Miss::Unreadable,
    })?;
    if real != folder {
        return Err(Miss::LeadsElsewhere);
    }
    if !real.is_dir() {
        return Err(Miss::NotAFolder);
    }
    // without this right, a repository would look like a plain folder
    std::fs::read_dir(&real).map_err(|_| Miss::Unreadable)?;
    let git = real.join(".git");
    let git = match git.symlink_metadata() {
        // of one that is a file or a link, nothing below is read
        Ok(_) => Some(checked_out(&git)),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => return Err(Miss::Unreadable),
    };
    Ok(Found { git })
}

const MAX_SMALL: u64 = 4096;
const MAX_PACKED: u64 = 64 * 1024 * 1024;

fn checked_out(git: &Path) -> Git {
    let head = text(&git.join("HEAD"), MAX_SMALL).unwrap_or_default();
    let head = head.trim_end();
    let Some(name) = head.strip_prefix("ref: ") else {
        return Git {
            branch: None,
            commit: commit(head),
        };
    };
    let Some(branch) = name.strip_prefix("refs/heads/").filter(|b| is_branch(b)) else {
        return Git::default();
    };
    let loose = text(&git.join(name), MAX_SMALL).and_then(|t| commit(t.trim_end()));
    Git {
        branch: Some(branch.to_owned()),
        commit: loose.or_else(|| packed(git, name)),
    }
}

/// The commit of ref `name` in the file Git moves old refs to.
fn packed(git: &Path, name: &str) -> Option<String> {
    let refs = text(&git.join("packed-refs"), MAX_PACKED)?;
    let mut lines = refs.lines().filter_map(|l| l.split_once(' '));
    lines.find(|(_, n)| *n == name).and_then(|(c, _)| commit(c))
}

/// A regular file's text, if it is no longer than `limit`. Anything else (a
/// pipe that would wait for ever) is not read, nor is a file that a link
/// leads to, wherever on the way: it could be any file on the device.
fn text(file: &Path, limit: u64) -> Option<String> {
    if file.canonicalize().ok()? != file || !file.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let mut read = File::open(file).ok()?.take(limit + 1);
    read.read_to_string(&mut text).ok()?;
    (u64::try_from(text.len()).ok()? <= limit).then_some(text)
}

/// A commit's ID: SHA-1 or SHA-256 in hexadecimal.
fn commit(text: &str) -> Option<String> {
    let hex = matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| text.to_owned())
}

/// A name Git allows, as far as it matters here: no part leaves the folder,
/// and nothing in it is a command to a terminal, invisible, or turns the
/// direction of what follows.
fn is_branch(name: &str) -> bool {
    let unseen = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    !name.chars().any(unseen)
        && name
            .split('/')
            .all(|p| !p.is_empty() && !p.starts_with('.'))
}
