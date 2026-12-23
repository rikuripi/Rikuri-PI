//! The one place content meets cryptography (ADR 0020 §1, §6).

use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{Key, KeyInit, XChaCha20Poly1305, XNonce};
use zeroize::{Zeroize, Zeroizing};

use crate::ContentError;

pub const KEY_BYTES: usize = 32;
pub const NONCE_BYTES: usize = 24;
/// What authentication adds to every ciphertext.
pub const TAG_BYTES: usize = 16;

/// A 256-bit key, wiped from memory when dropped. `Debug` never shows it.
pub struct SecretKey(pub(crate) [u8; KEY_BYTES]);

impl SecretKey {
    pub fn from_bytes(bytes: [u8; KEY_BYTES]) -> SecretKey {
        SecretKey(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_BYTES] {
        &self.0
    }
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

/// An authenticated cipher (AEAD) with a 24-byte nonce, and the source of
/// its randomness. [`XChaCha`] is the only production implementation; the
/// trait exists so tests can make either fail and so a later library change
/// stays in this file.
pub trait Cipher: Send + Sync {
    /// Encrypts, appending [`TAG_BYTES`]. `bound` is authenticated, not stored.
    fn seal(
        &self,
        key: &SecretKey,
        nonce: &[u8; NONCE_BYTES],
        bound: &[u8],
        plaintext: &[u8],
    ) -> Result<Vec<u8>, ContentError>;

    /// Decrypts, or `None` if key, nonce, `bound` or ciphertext is not
    /// exactly what was sealed.
    fn open(
        &self,
        key: &SecretKey,
        nonce: &[u8; NONCE_BYTES],
        bound: &[u8],
        ciphertext: &[u8],
    ) -> Option<Zeroizing<Vec<u8>>>;

    /// Fills `buf` with cryptographically secure random bytes, or fails.
    fn random(&self, buf: &mut [u8]) -> Result<(), ContentError>;
}

/// XChaCha20-Poly1305 with the operating system's random source: format 1.
#[derive(Debug, Clone, Copy, Default)]
pub struct XChaCha;

fn keyed(key: &SecretKey) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(<&Key>::from(key.as_bytes()))
}

impl Cipher for XChaCha {
    fn seal(
        &self,
        key: &SecretKey,
        nonce: &[u8; NONCE_BYTES],
        bound: &[u8],
        plaintext: &[u8],
    ) -> Result<Vec<u8>, ContentError> {
        keyed(key)
            .encrypt(
                <&XNonce>::from(nonce),
                Payload {
                    msg: plaintext,
                    aad: bound,
                },
            )
            .map_err(|_| ContentError::Cipher("the content could not be encrypted"))
    }

    fn open(
        &self,
        key: &SecretKey,
        nonce: &[u8; NONCE_BYTES],
        bound: &[u8],
        ciphertext: &[u8],
    ) -> Option<Zeroizing<Vec<u8>>> {
        keyed(key)
            .decrypt(
                <&XNonce>::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad: bound,
                },
            )
            .ok()
            .map(Zeroizing::new)
    }

    fn random(&self, buf: &mut [u8]) -> Result<(), ContentError> {
        getrandom::fill(buf)
            .map_err(|_| ContentError::Cipher("the operating system gave no random bytes"))
    }
}
