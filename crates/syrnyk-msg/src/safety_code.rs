//! The safety code two people compare to check that each sees the other's real identity key
//! (docs/MESSENGER-PROTOCOL.md, section 2.5).
//!
//! The code is 60 digits in 12 groups of 5. Each person's identity identifier gives 30 of them;
//! the two halves stand in ascending order, so both people see the same code whoever computes it.
//! The QR code carries the same 60 digits, so scanning and reading aloud check the same thing.
//!
//! Each half is SHA-384 repeated 5200 times over the labelled identifier, as Signal's numeric
//! fingerprint repeats SHA-512: someone who wants a key of their own to show the same 30 digits
//! has to make about 10^30 identity keys and pay for every round with each one.

use sha2::{Digest, Sha384};

use crate::IdentityId;

/// Digits in a safety code.
pub const SAFETY_CODE_DIGITS: usize = 60;
/// Digits in one group, as the code is shown and read aloud.
pub const SAFETY_CODE_GROUP: usize = 5;

/// Rounds of SHA-384 for each half.
const ROUNDS: u32 = 5200;
/// The label of the first round; the identity hashes use the same prefix (section 2.1).
const LABEL: &[u8] = b"Lystuvalka 1 safety code";
/// Bytes of the hash turned into digits: six groups of five bytes, each giving five digits.
const HALF_BYTES: usize = 30;
const HALF_DIGITS: usize = SAFETY_CODE_DIGITS / 2;

// The label and the identifier fit the one-byte length prefix of RFC 9420 (2.1.2).
const _: () = assert!(LABEL.len() < 64);

/// The safety code of a conversation between two identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyCode(String);

impl SafetyCode {
    /// The code for `mine` and `theirs`. The order of the two does not matter.
    #[must_use]
    pub fn new(mine: &IdentityId, theirs: &IdentityId) -> Self {
        let mut halves = [half(mine), half(theirs)];
        halves.sort();
        Self(halves.concat())
    }

    /// The 60 digits without spaces, as the QR code carries them.
    #[must_use]
    pub fn digits(&self) -> &str {
        &self.0
    }

    /// The 12 groups of five digits, as the screen shows them.
    pub fn groups(&self) -> impl Iterator<Item = &str> {
        // The code holds ASCII digits only, so every split falls on a character boundary.
        (0..SAFETY_CODE_DIGITS / SAFETY_CODE_GROUP)
            .map(|index| &self.0[index * SAFETY_CODE_GROUP..(index + 1) * SAFETY_CODE_GROUP])
    }

    /// Whether a scanned or typed code is this one. Spaces and line breaks between the groups are
    /// ignored; anything else that differs, a missing digit included, is a mismatch.
    #[must_use]
    pub fn matches(&self, other: &str) -> bool {
        let mut given = other.chars().filter(|c| !c.is_whitespace());
        self.0.chars().all(|digit| given.next() == Some(digit)) && given.next().is_none()
    }
}

impl std::fmt::Display for SafetyCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, group) in self.groups().enumerate() {
            if index > 0 {
                formatter.write_str(" ")?;
            }
            formatter.write_str(group)?;
        }
        Ok(())
    }
}

/// Thirty digits from one identity identifier.
fn half(id: &IdentityId) -> String {
    let mut first = Vec::with_capacity(2 + LABEL.len() + id.0.len());
    // The casts cannot truncate: the assertion above and the 48-byte identifier keep both short.
    first.push(LABEL.len() as u8);
    first.extend_from_slice(LABEL);
    first.push(id.0.len() as u8);
    first.extend_from_slice(&id.0);
    let mut hash = Sha384::digest(&first);
    for _ in 1..ROUNDS {
        let mut round = Sha384::new();
        round.update(hash);
        round.update(id.0);
        hash = round.finalize();
    }
    let mut digits = String::with_capacity(HALF_DIGITS);
    for chunk in hash[..HALF_BYTES].as_chunks::<5>().0 {
        let value = chunk
            .iter()
            .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte));
        digits.push_str(&format!("{:05}", value % 100_000));
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_people_see_the_same_code_in_twelve_groups() {
        let alice = IdentityId([1; 48]);
        let bohdan = IdentityId([2; 48]);
        let code = SafetyCode::new(&alice, &bohdan);
        assert_eq!(code, SafetyCode::new(&bohdan, &alice));
        assert_eq!(code.digits().len(), SAFETY_CODE_DIGITS);
        assert!(code.digits().bytes().all(|byte| byte.is_ascii_digit()));
        assert_eq!(code.groups().count(), 12);
        assert_eq!(code.to_string().split(' ').count(), 12);
    }

    /// Worked out separately with Python's `hashlib` from the description in section 2.5, so a
    /// change to the derivation cannot pass unnoticed.
    #[test]
    fn the_code_follows_the_specification() {
        let code = SafetyCode::new(&IdentityId([1; 48]), &IdentityId([2; 48]));
        assert_eq!(
            code.digits(),
            "266640614451460414098388771806442002428989344929128961395663"
        );
    }

    #[test]
    fn a_different_key_on_either_side_changes_the_code() {
        let alice = IdentityId([1; 48]);
        let bohdan = IdentityId([2; 48]);
        let mut other = bohdan;
        other.0[47] ^= 1;
        let code = SafetyCode::new(&alice, &bohdan);
        assert_ne!(code, SafetyCode::new(&alice, &other));
        let mut other_alice = alice;
        other_alice.0[0] ^= 0x80;
        assert_ne!(code, SafetyCode::new(&other_alice, &bohdan));
    }

    #[test]
    fn a_scanned_code_matches_only_when_every_digit_does() {
        let code = SafetyCode::new(&IdentityId([3; 48]), &IdentityId([4; 48]));
        assert!(code.matches(code.digits()));
        assert!(code.matches(&code.to_string()));
        assert!(code.matches(&format!("{code}\n")));
        assert!(!code.matches(&code.digits()[..59]));
        assert!(!code.matches(&format!("{}0", code.digits())));
        let mut changed = code.digits().to_owned().into_bytes();
        changed[30] = if changed[30] == b'9' {
            b'0'
        } else {
            changed[30] + 1
        };
        assert!(!code.matches(&String::from_utf8_lossy(&changed)));
        assert!(!code.matches(""));
    }
}
