//! Small wrappers around vetted cryptography. Nothing here invents an algorithm.

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use subtle::ConstantTimeEq;
use thiserror::Error;

const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 24;
/// Format marker of sealed values, so the scheme can change later.
const SEALED_VERSION: u8 = 1;
/// Owner-only file permissions.
const PRIVATE_FILE_MODE: u32 = 0o600;

/// A cryptographic operation failed.
#[derive(Debug, Error)]
pub enum CryptoError {
    /// The system random source failed.
    #[error("the system random source is unavailable")]
    Random,
    /// Sealed data is damaged or belongs to another key.
    #[error("stored secret cannot be decrypted")]
    Sealed,
    /// The password could not be hashed.
    #[error("password hashing failed")]
    Password,
    /// The key file could not be used.
    #[error("key file error: {0}")]
    KeyFile(#[from] std::io::Error),
}

/// Fills a fixed array with secure random bytes.
///
/// # Errors
/// Returns [`CryptoError::Random`] when the operating system cannot provide randomness.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::Random)?;
    Ok(bytes)
}

/// A 256-bit random token in URL-safe text.
///
/// # Errors
/// Returns [`CryptoError::Random`] when randomness is unavailable.
pub fn random_token() -> Result<String, CryptoError> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes::<32>()?))
}

/// A 128-bit random identifier in lowercase hexadecimal.
///
/// # Errors
/// Returns [`CryptoError::Random`] when randomness is unavailable.
pub fn random_id() -> Result<String, CryptoError> {
    Ok(hex::encode(random_bytes::<16>()?))
}

/// SHA-256 as lowercase hexadecimal.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// PKCE S256 challenge for a verifier (RFC 7636).
#[must_use]
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// HMAC-SHA-256 as lowercase hexadecimal.
///
/// # Errors
/// Returns [`CryptoError::Sealed`] if the key is rejected, which HMAC does not do in practice.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> Result<String, CryptoError> {
    let mut mac =
        <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).map_err(|_| CryptoError::Sealed)?;
    mac.update(message);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// Compares two secrets without leaking where they differ.
#[must_use]
pub fn secrets_equal(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}

/// Hashes a password with Argon2id.
///
/// # Errors
/// Returns [`CryptoError::Password`] when hashing fails.
pub fn hash_password(password: &str) -> Result<String, CryptoError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|_| CryptoError::Password)
}

/// Checks a password against a stored Argon2id hash.
#[must_use]
pub fn verify_password(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

/// Encrypts tokens and API keys stored in the database.
pub struct SecretBox {
    cipher: XChaCha20Poly1305,
}

impl SecretBox {
    /// Reads the key file, creating it with owner-only permissions on first start.
    ///
    /// # Errors
    /// Fails when the file cannot be read or created, or has the wrong size.
    pub fn load_or_create(path: &Path) -> Result<Self, CryptoError> {
        let key = match OpenOptions::new().read(true).open(path) {
            Ok(mut file) => {
                let mut key = Vec::with_capacity(KEY_BYTES);
                file.read_to_end(&mut key)?;
                key
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let key = random_bytes::<KEY_BYTES>()?;
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(PRIVATE_FILE_MODE)
                    .open(path)?;
                file.write_all(&key)?;
                file.sync_all()?;
                key.to_vec()
            }
            Err(error) => return Err(error.into()),
        };
        let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| CryptoError::Sealed)?;
        Ok(Self { cipher })
    }

    /// Encrypts a value. `label` binds it to its purpose, so values cannot be swapped.
    ///
    /// # Errors
    /// Fails when randomness or encryption fails.
    pub fn seal(&self, label: &str, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let nonce_bytes = random_bytes::<NONCE_BYTES>()?;
        let nonce = XNonce::from(nonce_bytes);
        let sealed = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: label.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::Sealed)?;
        let mut out = Vec::with_capacity(1 + NONCE_BYTES + sealed.len());
        out.push(SEALED_VERSION);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    /// Decrypts a value made by [`SecretBox::seal`] with the same label.
    ///
    /// # Errors
    /// Fails when the data is damaged, has another label or another key.
    pub fn open(&self, label: &str, sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let (&version, rest) = sealed.split_first().ok_or(CryptoError::Sealed)?;
        if version != SEALED_VERSION || rest.len() < NONCE_BYTES {
            return Err(CryptoError::Sealed);
        }
        let (nonce_bytes, ciphertext) = rest.split_at(NONCE_BYTES);
        let nonce_bytes: [u8; NONCE_BYTES] =
            nonce_bytes.try_into().map_err(|_| CryptoError::Sealed)?;
        self.cipher
            .decrypt(
                &XNonce::from(nonce_bytes),
                Payload {
                    msg: ciphertext,
                    aad: label.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::Sealed)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn secret_box() -> (SecretBox, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("syrnyk-key-{}", random_id().unwrap()));
        (SecretBox::load_or_create(&path).unwrap(), path)
    }

    #[test]
    fn key_file_is_private_and_reused() {
        use std::os::unix::fs::PermissionsExt;
        let (first, path) = secret_box();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, PRIVATE_FILE_MODE);
        let sealed = first.seal("a", b"data").unwrap();
        let second = SecretBox::load_or_create(&path).unwrap();
        assert_eq!(second.open("a", &sealed).unwrap(), b"data");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn tampering_and_wrong_labels_are_detected() {
        let (secrets, path) = secret_box();
        let sealed = secrets.seal("token", b"value").unwrap();
        assert!(secrets.open("other", &sealed).is_err());
        for index in 0..sealed.len() {
            let mut damaged = sealed.clone();
            damaged[index] ^= 1;
            assert!(secrets.open("token", &damaged).is_err(), "byte {index}");
        }
        for length in 0..sealed.len() {
            assert!(
                secrets.open("token", &sealed[..length]).is_err(),
                "length {length}"
            );
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn hmac_matches_rfc_4231_case_2() {
        let value = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?").unwrap();
        assert_eq!(
            value,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn pkce_matches_rfc_7636_appendix_b() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn password_hash_round_trip() {
        let hash = hash_password("довгий пароль стримера").unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("довгий пароль стримера", &hash));
        assert!(!verify_password("інший пароль", &hash));
        assert!(!verify_password("x", "not a hash"));
    }
}
