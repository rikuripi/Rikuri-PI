//! The key that closes and opens backups (ADR 0014). It is derived from the
//! master key, so the spare key alone opens a backup, and nothing new has to
//! be kept safe.

use std::path::Path;

use zeroize::Zeroizing;

use crate::cipher::{Cipher, NONCE_BYTES, SecretKey, XChaCha};
use crate::{ContentError, spare};

/// Seals the parts of a backup. `Debug` shows only its public name.
#[derive(Debug)]
pub struct BackupKey {
    key: SecretKey,
    id: String,
}

impl BackupKey {
    pub(crate) fn of(master: &SecretKey) -> BackupKey {
        let key = SecretKey(blake3::derive_key(
            "rikuri-content 2026-12-25 backup key v1",
            master.as_bytes(),
        ));
        let id = blake3::derive_key("rikuri-content 2026-12-25 backup key id v1", key.as_bytes());
        BackupKey {
            id: blake3::Hash::from_bytes(id).to_hex()[..32].to_owned(),
            key,
        }
    }

    /// The key for the backups of the home whose spare key is in `spare`.
    pub fn from_spare(spare: &Path) -> Result<BackupKey, ContentError> {
        Ok(BackupKey::of(&spare::read(spare)?))
    }

    /// A one-way fingerprint, to tell another home's backup from damage.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Encrypts `plain`, bound to `what` it is: a nonce, then the ciphertext.
    pub fn seal(&self, what: &str, plain: &[u8]) -> Result<Vec<u8>, ContentError> {
        let mut nonce = [0u8; NONCE_BYTES];
        XChaCha.random(&mut nonce)?;
        let mut sealed = nonce.to_vec();
        sealed.extend(XChaCha.seal(&self.key, &nonce, &bound(what), plain)?);
        Ok(sealed)
    }

    /// Decrypts what [`BackupKey::seal`] gave for the same `what`, or `None`
    /// if it is anything else.
    pub fn open(&self, what: &str, sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE_BYTES>()?;
        XChaCha.open(&self.key, nonce, &bound(what), sealed)
    }
}

fn bound(what: &str) -> Vec<u8> {
    format!("rikuri-backup/1\n{what}").into_bytes()
}
