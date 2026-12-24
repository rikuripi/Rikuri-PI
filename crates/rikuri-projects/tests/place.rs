//! What an address may be (S01.06).

use rikuri_projects::{Place, PlaceKind, device_name};
use serde_json::json;

use PlaceKind::{Folder, GitRemote, Storage};

fn refusal(kind: PlaceKind, device: Option<&str>, address: &str) -> String {
    match Place::new(kind, device, address) {
        Ok(_) => panic!("accepted {address}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn ordinary_places_are_accepted_as_they_are() {
    for (kind, device, address) in [
        (Folder, Some("ryzen"), "/home/me/計画 1/.config"),
        (GitRemote, None, "https://github.com/me/repo.git"),
        (GitRemote, None, "ssh://git@host.example:2222/me/repo"),
        (GitRemote, None, "git@github.com:me/repo.git"),
        (GitRemote, None, "nas:repo"),
        (Storage, None, "s3://bucket"),
        (Storage, None, "gs://bucket/a@b"),
        (Storage, None, "s3://bucket/a%40b/12:30"),
        (Storage, None, "sftp://me@nas:22/12:30"),
        (Storage, None, "smb://nas/share"),
        (Storage, None, "nfs://nas_1:2049/x"),
        (Storage, None, "sftp://me@nas/x"),
        (Storage, None, "https://drive.example/x"),
    ] {
        let place = Place::new(kind, device, address).unwrap();
        assert_eq!(
            (place.kind(), place.device(), place.address()),
            (kind, device, address)
        );
        let text = serde_json::to_string(&place).unwrap();
        assert_eq!(serde_json::from_str::<Place>(&text).unwrap(), place);
    }
}

#[test]
fn a_credential_is_refused_and_not_repeated() {
    for (kind, address) in [
        (GitRemote, "https://hunter2@github.com/me/repo"),
        (GitRemote, "https://me:hunter2@github.com/me/repo"),
        (GitRemote, "ssh://me:hunter2@host/repo"),
        (GitRemote, "me:hunter2@host:repo"),
        (GitRemote, "proxy:me%3Ahunter2%40host"),
        (GitRemote, "ssh://@host/hunter2"),
        (GitRemote, "https://host/repo?token=hunter2"),
        (GitRemote, "git@host:repo?hunter2"),
        (Storage, "https://bucket.example/x?X-Signature=hunter2"),
        (Storage, "https://drive.example/x#hunter2"),
        (Storage, "smb://me:hunter2@nas/share"),
        (Storage, "s3://hunter2@bucket/x"),
        (Storage, "sftp://me:hunter2@nas/x"),
        // further on, where a proxy's address holds another one
        (
            GitRemote,
            "https://proxy.example/https://me:hunter2@github.com/me/x",
        ),
        (
            GitRemote,
            "https://proxy.example/https://hunter2@github.com/me/x",
        ),
        (
            GitRemote,
            "https://proxy.example/https%3A//me%3Ahunter2%40github.com/x",
        ),
        // a password with a / in it
        (GitRemote, "https://me:123/hunter2@github.com/me/x"),
        (Storage, "smb://nas/me:hunter2@x"),
    ] {
        let why = refusal(kind, None, address);
        assert!(why.contains("password"), "{address}: {why}");
        assert!(!why.contains("hunter2"), "{why}");
    }
}

#[test]
fn an_address_git_would_run_or_misread_is_refused() {
    for address in [
        "ext::sh -c id",
        "ext::sh",
        "-oProxyCommand=id:x",
        "me@-oProxyCommand=id:x",
        "-me@host:x",
        "host:-x",
        "host:",
        "host",
        "",
        ":x",
        "a/b:x",
        "ssh://-host/x",
        "ssh://me@/x",
        "ssh:///x",
        "ssh://host:port/x",
        "ssh://host:70000/x",
        "ssh://host",
        "https://host/",
        "http://host/x",
        "file:///x",
        "HTTPS://host/x",
        "https://host/a b",
        "https://host/\u{1b}[2J",
        "https://host/é",
        "https://host\\x/y",
    ] {
        refusal(GitRemote, None, address);
    }
    for address in ["ssh://host/x", "file:///x", "bucket", "s3://", "s3:///x"] {
        refusal(Storage, None, address);
    }
    let long = |n: usize| format!("s3://b/{}", "x".repeat(n - 7));
    assert!(Place::new(Storage, None, &long(2048)).is_ok());
    refusal(Storage, None, &long(2049));
}

#[test]
fn a_folder_has_one_spelling_and_a_device() {
    for path in [
        "", "/", "x", "~/x", "/a/", "//a", "/a//b", "/a/./b", "/a/..", "/a\nb", "C:\\x",
    ] {
        refusal(Folder, Some("ryzen"), path);
    }
    assert!(Place::new(Folder, Some("r"), &format!("/{}", "x".repeat(4095))).is_ok());
    refusal(Folder, Some("r"), &format!("/{}", "x".repeat(4096)));
    refusal(Folder, None, "/a");
    refusal(GitRemote, Some("ryzen"), "git@host:x");

    assert_eq!(
        device_name("Henrys-MacBook_1.local\n").unwrap(),
        "henrys-macbook_1"
    );
    assert!(device_name(&"x".repeat(63)).is_ok());
    for name in ["", ".local", "a b", "é", &"x".repeat(64)] {
        assert!(device_name(name).is_err(), "{name}");
    }
}

/// A row somebody changed by hand does not become a place.
#[test]
fn a_stored_place_is_checked_again() {
    for bad in [
        json!({"kind": "folder", "device": "ryzen", "address": "/a/../b"}),
        json!({"kind": "folder", "device": null, "address": "/a"}),
        json!({"kind": "git_remote", "device": null, "address": "https://t@h/x"}),
        json!({"kind": "git_remote", "device": null, "address": "h:x", "trusted": true}),
        json!({"kind": "elsewhere", "device": null, "address": "h:x"}),
    ] {
        assert!(
            serde_json::from_value::<Place>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}
