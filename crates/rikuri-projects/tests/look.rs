//! A look at a project's folder (S01.06): what is there now, and nothing of
//! it run or followed.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rikuri_projects::{Found, Git, Miss, look};

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[cfg(test)]
mod support {
    use super::*;

    /// A folder under its real path, holding these files.
    pub fn folder(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap().join("p");
        fs::create_dir(&real).unwrap();
        for (path, text) in files {
            put(&real.join(path), text);
        }
        (dir, real)
    }

    pub fn put(file: &Path, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    pub fn git(at: &Path) -> (Option<String>, Option<String>) {
        let Git { branch, commit } = look(at).unwrap().git.unwrap();
        (branch, commit)
    }

    pub fn some(s: &str) -> Option<String> {
        Some(s.to_owned())
    }
}
use support::*;

#[test]
fn a_folder_says_what_is_checked_out() {
    let (_d, plain) = folder(&[("a.txt", "a")]);
    assert_eq!(look(&plain), Ok(Found { git: None }));

    let (_d, repo) = folder(&[
        (".git/HEAD", "ref: refs/heads/feat/x\n"),
        (".git/refs/heads/feat/x", &format!("{A}\n")),
        (
            ".git/packed-refs",
            &format!("# pack-refs\n{B} refs/heads/feat/x\n^{B}\n"),
        ),
    ]);
    // the branch's own file is newer than the packed one
    assert_eq!(git(&repo), (some("feat/x"), some(A)));
    fs::remove_file(repo.join(".git/refs/heads/feat/x")).unwrap();
    assert_eq!(git(&repo), (some("feat/x"), some(B)));
    // a big repository has a long list
    let many = format!("{A} refs/tags/t\n").repeat(50_000);
    let packed = format!("{many}{B} refs/heads/feat/x\n");
    put(&repo.join(".git/packed-refs"), &packed);
    assert_eq!(git(&repo), (some("feat/x"), some(B)));
    // a new branch has no commit
    put(&repo.join(".git/HEAD"), "ref: refs/heads/feat\n");
    assert_eq!(git(&repo), (some("feat"), None));
    for id in [A.to_owned(), "c".repeat(64)] {
        put(&repo.join(".git/HEAD"), &format!("{id}\n"));
        assert_eq!(git(&repo), (None, some(&id)));
    }
}

/// What a hostile or unusual repository says is not passed on, and no file
/// outside it is read.
#[test]
fn what_git_would_not_write_is_not_known() {
    let (_d, repo) = folder(&[
        (".git/HEAD", ""),
        ("outside", A),
        (".git/refs/heads/x", "not a commit"),
        (".git/refs/heads/link", ""),
    ]);
    fs::remove_file(repo.join(".git/refs/heads/link")).unwrap();
    symlink(repo.join("outside"), repo.join(".git/refs/heads/link")).unwrap();
    let unknown = (None, None);
    for head in [
        "",
        "hello",
        &"z".repeat(40),
        &"a".repeat(41),
        "ref: refs/heads/../../../outside",
        "ref: refs/heads/.invalid",
        "ref: refs/heads/",
        "ref: refs/heads/a//b",
        "ref: refs/heads/a\u{1b}[2J",
        "ref: refs/heads/a\u{202e}b",
        "ref: refs/heads/a\u{200b}b",
        "ref: refs/heads/a\u{61c}b",
        "ref: ../outside",
        "ref: refs/tags/x",
        &format!("{A}{}", "\n".repeat(4096)),
    ] {
        put(&repo.join(".git/HEAD"), head);
        assert_eq!(git(&repo), unknown, "{head:?}");
    }
    for branch in ["x", "link"] {
        put(
            &repo.join(".git/HEAD"),
            &format!("ref: refs/heads/{branch}"),
        );
        assert_eq!(git(&repo), (some(branch), None));
    }
    // as long as a file may be, and one more
    put(
        &repo.join(".git/HEAD"),
        &format!("{A}{}", "\n".repeat(4056)),
    );
    assert_eq!(git(&repo), (None, some(A)));
    put(
        &repo.join(".git/HEAD"),
        &format!("{A}{}", "\n".repeat(4057)),
    );
    assert_eq!(git(&repo), unknown);

    // a HEAD that would make a reader wait for ever
    fs::remove_file(repo.join(".git/HEAD")).unwrap();
    let mut mkfifo = std::process::Command::new("mkfifo");
    let made = mkfifo.arg(repo.join(".git/HEAD")).status().unwrap();
    assert!(made.success());
    assert_eq!(git(&repo), unknown);

    // a linked worktree points somewhere else: not followed
    fs::remove_dir_all(repo.join(".git")).unwrap();
    put(&repo.join(".git"), "gitdir: /somewhere/else");
    assert_eq!(git(&repo), unknown);
    // nor is a link to another repository's folder
    fs::remove_file(repo.join(".git")).unwrap();
    put(&repo.join("other/HEAD"), A);
    symlink(repo.join("other"), repo.join(".git")).unwrap();
    assert_eq!(git(&repo), unknown);
}

#[test]
fn a_folder_that_is_not_there_is_a_miss() {
    let (_d, at) = folder(&[("file", ""), ("real/inner/x", "")]);
    assert_eq!(look(&at.join("gone")), Err(Miss::Gone));
    assert_eq!(look(&at.join("file/x")), Err(Miss::Gone));
    assert_eq!(look(&at.join("file")), Err(Miss::NotAFolder));
    symlink(at.join("real"), at.join("link")).unwrap();
    // the folder itself, or one above it
    assert_eq!(look(&at.join("link")), Err(Miss::LeadsElsewhere));
    assert_eq!(look(&at.join("link/inner")), Err(Miss::LeadsElsewhere));
    symlink(at.join("loop"), at.join("loop")).unwrap();
    assert_eq!(look(&at.join("loop")), Err(Miss::Unreadable));
    let names = [
        Miss::Gone,
        Miss::NotAFolder,
        Miss::LeadsElsewhere,
        Miss::Unreadable,
    ];
    assert_eq!(
        names.map(Miss::as_str),
        ["gone", "not_a_folder", "leads_elsewhere", "unreadable"]
    );
}

/// Root reads everything, so there this shows only the honest half.
#[test]
fn a_folder_that_may_not_be_read_is_a_miss() {
    let (_d, at) = folder(&[(".git/HEAD", A)]);
    let mode = |m| fs::set_permissions(&at, fs::Permissions::from_mode(m)).unwrap();
    for m in [0o000, 0o300, 0o600] {
        mode(m);
        let root = fs::read_dir(&at).is_ok() && at.join(".git").symlink_metadata().is_ok();
        let seen = look(&at);
        mode(0o700);
        match root {
            true => assert!(seen.is_ok()),
            false => assert_eq!(seen, Err(Miss::Unreadable), "{m:o}"),
        }
    }
}

/// The real Git agrees, and a repository's own settings start nothing.
#[test]
fn it_agrees_with_git_and_runs_nothing() {
    let (_d, repo) = folder(&[("a", "a")]);
    let ran = repo.parent().unwrap().join("ran");
    let git_says = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git_says(&["init", "-q", "-b", "main"]);
    assert_eq!(git(&repo), (some("main"), None));
    git_says(&["add", "a"]);
    git_says(&["commit", "-q", "-m", "a", "--no-gpg-sign"]);
    let head = git_says(&["rev-parse", "HEAD"]);
    let hook = format!("touch '{}'", ran.display());
    git_says(&["config", "core.fsmonitor", &hook]);
    assert_eq!(git(&repo), (some("main"), some(&head)));
    git_says(&["-c", "core.fsmonitor=false", "pack-refs", "--all"]);
    assert_eq!(git(&repo), (some("main"), some(&head)));
    assert!(!ran.exists());
}

/// A link anywhere on the way to a Git file could pick a key outside the
/// project and have it shown as a commit.
#[test]
fn a_link_inside_git_is_not_followed() {
    for link in [
        ".git/refs",
        ".git/refs/heads",
        ".git/refs/heads/a",
        ".git/packed-refs",
    ] {
        let (_d, repo) = folder(&[(".git/HEAD", "ref: refs/heads/a/key")]);
        let outside = repo.parent().unwrap().join("outside");
        for file in ["key", "a/key", "heads/a/key"] {
            put(&outside.join(file), B);
        }
        put(&outside.join("list"), &format!("{B} refs/heads/a/key\n"));
        let to = match link {
            ".git/packed-refs" => outside.join("list"),
            ".git/refs/heads/a" => outside.join("a"),
            _ => outside,
        };
        let link = repo.join(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(to, &link).unwrap();
        assert_eq!(git(&repo), (some("a/key"), None), "{link:?}");
    }
}
