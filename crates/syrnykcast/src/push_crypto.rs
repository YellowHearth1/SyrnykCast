//! Encryption and signing for browser notifications (Web Push).
//!
//! The browser hands the site an address at its push service (Google, Mozilla, Apple or
//! Microsoft) and two keys. The message is encrypted for the browser by RFC 8291 (`aes128gcm`
//! from RFC 8188), so the push service only passes it along and cannot read it. The request is
//! signed by RFC 8292 (VAPID), so the push service knows which site sends it and the browser
//! accepts only this site's messages.

use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, ECDH_P256, PrivateKey, UnparsedPublicKey};
use aws_lc_rs::hkdf::{HKDF_SHA256, KeyType, Salt};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use url::Url;

/// Record size written in the header; the whole message fits in one record.
const RECORD_SIZE: u32 = 4096;
/// Bytes of an uncompressed P-256 public key.
pub const PUBLIC_KEY_BYTES: usize = 65;
/// Bytes of the browser's authentication secret.
pub const AUTH_SECRET_BYTES: usize = 16;
/// Push services must accept 4096 bytes of body. Without the 86-byte header, the padding
/// delimiter and the 16-byte tag that leaves 3993 bytes of message (RFC 8291, section 4).
pub const MAX_MESSAGE_BYTES: usize = 3993;
/// How long a signature stays valid. RFC 8292 allows at most a day; half a day leaves room for
/// clocks that are a little off.
const SIGNATURE_LIFETIME_S: u64 = 12 * 3600;

/// Why a message could not be prepared.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PushCryptoError {
    /// The browser's keys are not a valid P-256 key and a 16-byte secret.
    #[error("the browser's keys are not valid")]
    BadKey,
    /// The message does not fit in one record.
    #[error("the message is too long")]
    TooLong,
    /// The crypto library failed.
    #[error("encryption failed")]
    Internal,
}

/// Output length for HKDF.
struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

/// HKDF-SHA-256: extract with `salt`, then expand to `N` bytes with `info`.
fn hkdf<const N: usize>(
    salt: &[u8],
    secret: &[u8],
    info: &[u8],
) -> Result<[u8; N], PushCryptoError> {
    let mut out = [0_u8; N];
    let info = [info];
    Salt::new(HKDF_SHA256, salt)
        .extract(secret)
        .expand(&info, Length(N))
        .and_then(|okm| okm.fill(&mut out))
        .map_err(|_| PushCryptoError::Internal)?;
    Ok(out)
}

/// Encrypts a message for a browser with a fresh key and salt.
///
/// # Errors
/// Fails for invalid browser keys, a message longer than [`MAX_MESSAGE_BYTES`] and library failures.
pub fn encrypt(
    message: &[u8],
    browser_key: &[u8],
    auth_secret: &[u8],
) -> Result<Vec<u8>, PushCryptoError> {
    let mut salt = [0_u8; 16];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| PushCryptoError::Internal)?;
    let own_key = PrivateKey::generate(&ECDH_P256).map_err(|_| PushCryptoError::Internal)?;
    encrypt_with(message, browser_key, auth_secret, &own_key, salt)
}

/// The encryption itself, with the key and salt given, so the RFC example can check it.
fn encrypt_with(
    message: &[u8],
    browser_key: &[u8],
    auth_secret: &[u8],
    own_key: &PrivateKey,
    salt: [u8; 16],
) -> Result<Vec<u8>, PushCryptoError> {
    if message.len() > MAX_MESSAGE_BYTES {
        return Err(PushCryptoError::TooLong);
    }
    if browser_key.len() != PUBLIC_KEY_BYTES || auth_secret.len() != AUTH_SECRET_BYTES {
        return Err(PushCryptoError::BadKey);
    }
    let own_public = own_key
        .compute_public_key()
        .map_err(|_| PushCryptoError::Internal)?;
    let own_public = own_public.as_ref();
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(browser_key);
    key_info.extend_from_slice(own_public);
    let keying: [u8; 32] = agreement::agree(
        own_key,
        UnparsedPublicKey::new(&ECDH_P256, browser_key),
        PushCryptoError::BadKey,
        |shared| hkdf(auth_secret, shared, &key_info),
    )?;
    let content_key: [u8; 16] = hkdf(&salt, &keying, b"Content-Encoding: aes128gcm\0")?;
    let nonce: [u8; 12] = hkdf(&salt, &keying, b"Content-Encoding: nonce\0")?;

    // The single record ends with the delimiter 2, «last record», and carries no padding.
    let mut record = Vec::with_capacity(message.len() + 17);
    record.extend_from_slice(message);
    record.push(2);
    let key = UnboundKey::new(&AES_128_GCM, &content_key).map_err(|_| PushCryptoError::Internal)?;
    LessSafeKey::new(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::empty(),
            &mut record,
        )
        .map_err(|_| PushCryptoError::Internal)?;

    let mut body = Vec::with_capacity(86 + record.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(u8::try_from(own_public.len()).map_err(|_| PushCryptoError::Internal)?);
    body.extend_from_slice(own_public);
    body.extend_from_slice(&record);
    Ok(body)
}

/// The site's signing key for push services.
pub struct Vapid {
    pair: EcdsaKeyPair,
}

impl Vapid {
    /// Creates a new key, returned in PKCS#8 form for encrypted storage.
    ///
    /// # Errors
    /// Fails when the crypto library fails.
    pub fn generate() -> Result<Vec<u8>, PushCryptoError> {
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .map(|document| document.as_ref().to_vec())
            .map_err(|_| PushCryptoError::Internal)
    }

    /// Loads a stored key.
    ///
    /// # Errors
    /// Fails when the stored bytes are not a P-256 key.
    pub fn from_pkcs8(bytes: &[u8]) -> Result<Self, PushCryptoError> {
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, bytes)
            .map(|pair| Self { pair })
            .map_err(|_| PushCryptoError::BadKey)
    }

    /// The public key as browsers expect it in `applicationServerKey`.
    #[must_use]
    pub fn public_key(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.pair.public_key().as_ref())
    }

    /// The `Authorization` header for a request to `endpoint`. `contact` is the site's address,
    /// which tells the push service whom to contact about this sender. RFC 8292 wants an
    /// `https:` or `mailto:` address there, so a site on plain `http:` (only ever a test on this
    /// computer) leaves it out.
    ///
    /// # Errors
    /// Fails when signing fails.
    pub fn authorization(
        &self,
        endpoint: &Url,
        contact: &str,
        now_s: u64,
    ) -> Result<String, PushCryptoError> {
        let header = URL_SAFE_NO_PAD.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let mut claims = json!({
            "aud": endpoint.origin().ascii_serialization(),
            "exp": now_s + SIGNATURE_LIFETIME_S,
        });
        if contact.starts_with("https://") || contact.starts_with("mailto:") {
            claims["sub"] = json!(contact);
        }
        let claims = URL_SAFE_NO_PAD.encode(claims.to_string());
        let signed = format!("{header}.{claims}");
        let signature = self
            .pair
            .sign(&SystemRandom::new(), signed.as_bytes())
            .map_err(|_| PushCryptoError::Internal)?;
        Ok(format!(
            "vapid t={signed}.{}, k={}",
            URL_SAFE_NO_PAD.encode(signature.as_ref()),
            self.public_key()
        ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey as SignatureKey};

    fn decode(text: &str) -> Vec<u8> {
        URL_SAFE_NO_PAD.decode(text.replace(' ', "")).unwrap()
    }

    /// The example of RFC 8291, section 5 and appendix A, byte for byte.
    #[test]
    fn the_rfc_example_encrypts_to_the_published_bytes() {
        let own_key = PrivateKey::from_private_key(
            &ECDH_P256,
            &decode("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw"),
        )
        .unwrap();
        let browser_key = decode(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        );
        let auth_secret = decode("BTBZMqHH6r4Tts7J_aSIgg");
        let salt: [u8; 16] = decode("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let body = encrypt_with(
            b"When I grow up, I want to be a watermelon",
            &browser_key,
            &auth_secret,
            &own_key,
            salt,
        )
        .unwrap();
        // The appendix gives the header and the ciphertext as two separate base64 texts.
        let mut expected = decode(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z 9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml \
             mlMoZIIgDll6e3vCYLocInmYWAmS6Tlz AC8wEqKK6PBru3jl7A8",
        );
        assert_eq!(expected.len(), 86);
        expected.extend(decode(
            "8pfeW0KbunFT06SuDKoJH9Ql87S1QUrd irN6GcG7sFz1y1sqLgVi1VhjVkHsUoEs \
             bI_0LpXMuGvnzQ",
        ));
        assert_eq!(body, expected);
    }

    #[test]
    fn bad_keys_and_long_messages_are_refused() {
        let browser_key = decode(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        );
        let auth_secret = [7_u8; 16];
        assert!(encrypt(b"hi", &browser_key, &auth_secret).is_ok());
        let mut off_curve = browser_key.clone();
        off_curve[40] ^= 1;
        assert_eq!(
            encrypt(b"hi", &off_curve, &auth_secret),
            Err(PushCryptoError::BadKey)
        );
        assert_eq!(
            encrypt(b"hi", &browser_key[..64], &auth_secret),
            Err(PushCryptoError::BadKey)
        );
        assert_eq!(
            encrypt(b"hi", &browser_key, &auth_secret[..15]),
            Err(PushCryptoError::BadKey)
        );
        let long = vec![b'a'; MAX_MESSAGE_BYTES + 1];
        assert_eq!(
            encrypt(&long, &browser_key, &auth_secret),
            Err(PushCryptoError::TooLong)
        );
        let fits = encrypt(&long[1..], &browser_key, &auth_secret).unwrap();
        assert_eq!(
            fits.len(),
            4096,
            "the longest message fills the 4096 bytes exactly"
        );
    }

    #[test]
    fn the_signature_names_the_push_service_and_verifies_with_the_public_key() {
        let vapid = Vapid::from_pkcs8(&Vapid::generate().unwrap()).unwrap();
        let endpoint = Url::parse("https://fcm.googleapis.com/fcm/send/abc").unwrap();
        let header = vapid
            .authorization(&endpoint, "https://stream.example.ua", 1_000)
            .unwrap();
        let (token, key) = header
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(key, vapid.public_key());
        let (signed, signature) = token.rsplit_once('.').unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&decode(signed.split_once('.').unwrap().1)).unwrap();
        assert_eq!(
            claims,
            json!({"aud": "https://fcm.googleapis.com", "exp": 1_000 + 12 * 3600, "sub": "https://stream.example.ua"})
        );
        SignatureKey::new(&ECDSA_P256_SHA256_FIXED, decode(key))
            .verify(signed.as_bytes(), &decode(signature))
            .unwrap();
        assert_eq!(decode(key).len(), PUBLIC_KEY_BYTES);
        let local = vapid
            .authorization(&endpoint, "http://127.0.0.1:8080", 1_000)
            .unwrap();
        let local_claims = local.split('.').nth(1).unwrap();
        let local_claims: serde_json::Value =
            serde_json::from_slice(&decode(local_claims)).unwrap();
        assert_eq!(local_claims.get("sub"), None, "{local_claims}");
        assert_eq!(
            Vapid::from_pkcs8(b"not a key").err(),
            Some(PushCryptoError::BadKey)
        );
    }
}
