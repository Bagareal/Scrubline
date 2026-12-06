//! Encryption of everything the app stores: the library, its index and the
//! word list (which itself contains the names to hide).
//!
//! A random 256-bit master key encrypts the data with XChaCha20-Poly1305.
//! The master key is stored wrapped with a key derived from the PIN (Argon2id).
//! Without a PIN it is wrapped with an empty PIN, which protects nothing:
//! the app tells the user to set one.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use rand::RngCore;
use zeroize::Zeroizing;

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
pub const SALT_LEN: usize = 16;

pub type MasterKey = Zeroizing<[u8; KEY_LEN]>;

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("wrong PIN or password, or damaged data")]
    Decrypt,
    #[error("key derivation failed")]
    Kdf,
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    rand::rng().fill_bytes(&mut out);
    out
}

pub fn new_master_key() -> MasterKey {
    Zeroizing::new(random_bytes::<KEY_LEN>())
}

/// Argon2id with settings that stay usable on phones (about half a second).
pub fn derive_key(secret: &str, salt: &[u8]) -> Result<MasterKey, CryptoError> {
    let params = Params::new(64 * 1024, 3, 1, Some(KEY_LEN)).map_err(|_| CryptoError::Kdf)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into(secret.as_bytes(), salt, out.as_mut())
        .map_err(|_| CryptoError::Kdf)?;
    Ok(out)
}

/// Output layout: 24-byte nonce followed by the ciphertext and its tag.
pub fn seal(key: &[u8; KEY_LEN], plain: &[u8]) -> Vec<u8> {
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let nonce = random_bytes::<NONCE_LEN>();
    let mut out = nonce.to_vec();
    out.extend(
        cipher
            .encrypt(XNonce::from_slice(&nonce), plain)
            .expect("encryption with a valid key cannot fail"),
    );
    out
}

pub fn open(key: &[u8; KEY_LEN], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if sealed.len() < NONCE_LEN + 16 {
        return Err(CryptoError::Decrypt);
    }
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    cipher
        .decrypt(
            XNonce::from_slice(&sealed[..NONCE_LEN]),
            &sealed[NONCE_LEN..],
        )
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Decrypt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_wrong_key() {
        let key = new_master_key();
        let sealed = seal(&key, b"hello");
        assert_eq!(&open(&key, &sealed).unwrap()[..], b"hello");
        let other = new_master_key();
        assert!(open(&other, &sealed).is_err());
    }

    #[test]
    fn pin_derivation_is_stable() {
        let salt = [7u8; SALT_LEN];
        assert_eq!(
            *derive_key("1234", &salt).unwrap(),
            *derive_key("1234", &salt).unwrap()
        );
        assert_ne!(
            *derive_key("1234", &salt).unwrap(),
            *derive_key("1235", &salt).unwrap()
        );
    }
}
