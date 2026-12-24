//! One place a project can be, and the rules of its address.

use rikuri_domain::wire_enum;
use serde::{Deserialize, Serialize};

wire_enum! {
    /// What kind of place it is.
    pub enum PlaceKind {
        /// A folder on one device.
        Folder => "folder",
        /// A Git repository on a server.
        GitRemote => "git_remote",
        /// A shared drive or cloud storage.
        Storage => "storage",
    }
}

/// Why an address is refused. A fixed reason: the address can hold a
/// password, so it is never repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PlaceError(&'static str);

/// A place whose address keeps the rules. It cannot be made, or read back
/// from the store, any other way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Raw")]
pub struct Place {
    kind: PlaceKind,
    /// The device a folder is on; none for the other kinds.
    device: Option<String>,
    address: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    kind: PlaceKind,
    device: Option<String>,
    address: String,
}

impl TryFrom<Raw> for Place {
    type Error = PlaceError;

    fn try_from(r: Raw) -> Result<Place, PlaceError> {
        Place::new(r.kind, r.device.as_deref(), &r.address)
    }
}

const MAX_PATH_BYTES: usize = 4096;
const MAX_URL_BYTES: usize = 2048;
const MAX_DEVICE_BYTES: usize = 63;

impl Place {
    pub fn new(kind: PlaceKind, device: Option<&str>, address: &str) -> Result<Place, PlaceError> {
        let device = match (kind, device) {
            (PlaceKind::Folder, None) => {
                return Err(PlaceError("a folder needs the name of its device"));
            }
            (PlaceKind::Folder, Some(d)) => Some(device_name(d)?),
            (_, None) => None,
            (_, Some(_)) => return Err(PlaceError("only a folder is on a device")),
        };
        match kind {
            PlaceKind::Folder => folder(address)?,
            PlaceKind::GitRemote => git_remote(address)?,
            PlaceKind::Storage => {
                url(address, &["https", "s3", "gs", "smb", "nfs", "sftp"])?;
            }
        }
        Ok(Place {
            kind,
            device,
            address: address.to_owned(),
        })
    }

    pub fn kind(&self) -> PlaceKind {
        self.kind
    }

    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    pub fn address(&self) -> &str {
        &self.address
    }
}

/// A device's name as places keep it: small letters, without the network's
/// part, because macOS adds and changes `.local` and the like.
pub fn device_name(name: &str) -> Result<String, PlaceError> {
    let first = name.trim().split('.').next().unwrap_or_default();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if first.is_empty() || first.len() > MAX_DEVICE_BYTES || !first.chars().all(plain) {
        return Err(PlaceError(
            "a device's name is 1–63 letters, digits, - or _, as `uname -n` prints it",
        ));
    }
    Ok(first.to_ascii_lowercase())
}

/// An absolute path with nothing to work out: no `.`, `..` or empty part, so
/// one folder has one spelling.
fn folder(path: &str) -> Result<(), PlaceError> {
    if path.len() > MAX_PATH_BYTES || path.chars().any(char::is_control) {
        return Err(PlaceError(
            "a folder's path is at most 4096 bytes, without control characters",
        ));
    }
    let parts = path.strip_prefix('/').map(|p| p.split('/'));
    if parts.is_none_or(|mut p| p.any(|part| matches!(part, "" | "." | ".."))) {
        return Err(PlaceError(
            "a folder's path starts with /, is not / itself, and has no empty, . or .. part",
        ));
    }
    Ok(())
}

/// `https://`, `ssh://`, or the short `user@host:path`. Git runs commands
/// for some other forms (`ext::`), and reads one that starts with `-` as an
/// option.
fn git_remote(address: &str) -> Result<(), PlaceError> {
    if address.contains("://") {
        let path = url(address, &["https", "ssh"])?;
        return match path {
            "" | "/" => Err(PlaceError("a Git address names a repository")),
            _ => Ok(()),
        };
    }
    plain_address(address)?;
    let (place, path) = address.split_once(':').ok_or(PlaceError(
        "a Git address is https://…, ssh://… or user@host:path",
    ))?;
    if path.is_empty() || path.starts_with(['-', ':']) {
        return Err(PlaceError("a Git address names a repository"));
    }
    // `me:password@host:path` reads as server `me` and this path
    if hides_login(address) {
        return Err(CREDENTIAL);
    }
    match place.split_once('@') {
        Some((u, h)) => user(u).and_then(|()| host(h)),
        None => host(place),
    }
}

/// Checks a URL of one of `schemes`; returns its path.
fn url<'a>(address: &'a str, schemes: &[&str]) -> Result<&'a str, PlaceError> {
    plain_address(address)?;
    let (scheme, rest) = address
        .split_once("://")
        .filter(|(scheme, _)| schemes.contains(scheme))
        .ok_or(PlaceError(
            "this kind of address does not start like that; see `rikuri location add --help`",
        ))?;
    if hides_login(rest) {
        return Err(CREDENTIAL);
    }
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let server = match authority.split_once('@') {
        None => authority,
        // SSH takes a user's name there; elsewhere a token can stand alone
        Some((u, server)) if matches!(scheme, "ssh" | "sftp") => {
            user(u)?;
            server
        }
        Some(_) => return Err(CREDENTIAL),
    };
    match server.split_once(':') {
        None => host(server)?,
        Some((h, port)) => {
            host(h)?;
            port.parse::<u16>()
                .map_err(|_| PlaceError("the port in this address is not a number"))?;
        }
    }
    Ok(path)
}

/// Whether a `:` comes before an `@`, as in `me:password@host`, anywhere: a
/// proxy's address can hold another address, and a password can hold a `/`.
fn hides_login(rest: &str) -> bool {
    let plain = rest.to_ascii_lowercase();
    let plain = plain.replace("%3a", ":").replace("%40", "@");
    plain
        .rsplit_once('@')
        .is_some_and(|(before, _)| before.contains(':'))
}

const CREDENTIAL: PlaceError = PlaceError(
    "an address may not hold a password, token or user (except an SSH user's name); \
     leave it out, and let Git or the drive ask for it",
);

/// What no address may have. A `?` or `#` part can be a signature that opens
/// the file for anyone.
fn plain_address(address: &str) -> Result<(), PlaceError> {
    if address.len() > MAX_URL_BYTES || !address.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(PlaceError(
            "an address is at most 2048 plain characters, without spaces",
        ));
    }
    if address.contains(['?', '#']) {
        return Err(CREDENTIAL);
    }
    if address.contains('\\') {
        return Err(PlaceError("an address has no \\"));
    }
    Ok(())
}

fn user(name: &str) -> Result<(), PlaceError> {
    word(name).ok_or(CREDENTIAL)
}

fn host(name: &str) -> Result<(), PlaceError> {
    word(name).ok_or(PlaceError("an address names its server"))
}

/// Letters, digits, `.`, `-` and `_`, not starting with `-`.
fn word(w: &str) -> Option<()> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    (!w.is_empty() && !w.starts_with('-') && w.chars().all(plain)).then_some(())
}
