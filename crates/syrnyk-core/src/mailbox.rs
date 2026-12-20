//! The site's relay for Lystuvalka messages (docs/MESSENGER-PROTOCOL.md, section 4.1, slice 3):
//! every device has a mailbox, the site keeps sealed envelopes there until the device confirms
//! them, and never longer than the owner allows. These are the owner's limits and the checks on
//! them; the server stores the envelopes.

use serde::{Deserialize, Serialize};

/// Fewest days an unconfirmed envelope is kept.
pub const MIN_RETENTION_DAYS: u32 = 1;
/// Most days.
pub const MAX_RETENTION_DAYS: u32 = 30;
/// Largest mailbox the owner may allow, in MiB.
pub const MAX_QUOTA_MIB: u32 = 500;
/// Most envelopes one mailbox may hold, as the owner's ceiling.
pub const MAX_QUOTA_ENVELOPES: u32 = 20_000;
/// Mailboxes of one person: one for each device.
pub const MAX_MAILBOXES_PER_PERSON: usize = 10;
/// Envelopes one person may send in a minute.
pub const SENDS_PER_MINUTE: usize = 30;
/// Envelopes one person may send in a day.
pub const SENDS_PER_DAY: usize = 1_000;
/// Envelopes a device takes in one read.
pub const PAGE: usize = 100;

const DAY_MS: u64 = 24 * 60 * 60 * 1_000;
const MIB: u64 = 1 << 20;

/// What the site owner sets for the relay. Messaging is experimental until slice 6 of the
/// specification, so it starts switched off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether people of this site may have mailboxes and send.
    pub enabled: bool,
    /// Days an unconfirmed envelope is kept; then it is deleted.
    pub retention_days: u32,
    /// Size of one mailbox, MiB.
    pub quota_mib: u32,
    /// Envelopes one mailbox holds.
    pub quota_envelopes: u32,
}

impl Default for Settings {
    /// Decision 3 of 8 December 2026 (`docs/MESSENGER-PROTOCOL.md`): 14 days and 50 MiB; 2000 envelopes.
    fn default() -> Self {
        Self {
            enabled: false,
            retention_days: 14,
            quota_mib: 50,
            quota_envelopes: 2_000,
        }
    }
}

impl Settings {
    /// The settings with every number brought within its limits.
    #[must_use]
    pub fn normalized(self) -> Self {
        Self {
            enabled: self.enabled,
            retention_days: self
                .retention_days
                .clamp(MIN_RETENTION_DAYS, MAX_RETENTION_DAYS),
            quota_mib: self.quota_mib.clamp(1, MAX_QUOTA_MIB),
            quota_envelopes: self.quota_envelopes.clamp(1, MAX_QUOTA_ENVELOPES),
        }
    }

    /// Envelopes received before this moment are deleted.
    #[must_use]
    pub fn expired_before(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(u64::from(self.retention_days) * DAY_MS)
    }

    /// Whether a mailbox that holds `count` envelopes of `bytes` in total takes one more of
    /// `size` bytes. A full mailbox refuses new envelopes; it never drops old ones to make room.
    #[must_use]
    pub fn has_room(&self, count: u64, bytes: u64, size: u64) -> bool {
        count < u64::from(self.quota_envelopes)
            && bytes.saturating_add(size) <= u64::from(self.quota_mib) * MIB
    }
}

/// Whether text is a mailbox identifier: 256 random bits as 64 lower-case hex digits.
#[must_use]
pub fn is_mailbox_id(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_mailbox_refuses_rather_than_forgets() {
        let settings = Settings {
            quota_mib: 1,
            quota_envelopes: 3,
            ..Settings::default()
        };
        assert!(settings.has_room(2, 0, 10));
        assert!(!settings.has_room(3, 0, 10));
        assert!(settings.has_room(0, MIB - 10, 10));
        assert!(!settings.has_room(0, MIB - 10, 11));
    }

    #[test]
    fn the_owner_stays_within_limits() {
        let wild = Settings {
            enabled: true,
            retention_days: 0,
            quota_mib: 100_000,
            quota_envelopes: 0,
        }
        .normalized();
        assert_eq!(wild.retention_days, MIN_RETENTION_DAYS);
        assert_eq!(wild.quota_mib, MAX_QUOTA_MIB);
        assert_eq!(wild.quota_envelopes, 1);
        assert!(!Settings::default().enabled);
        assert_eq!(Settings::default().expired_before(15 * DAY_MS), DAY_MS);
        assert_eq!(Settings::default().expired_before(DAY_MS), 0);
    }

    #[test]
    fn mailbox_ids_are_256_bits_of_hex() {
        assert!(is_mailbox_id(&"a1".repeat(32)));
        assert!(!is_mailbox_id(&"A1".repeat(32)));
        assert!(!is_mailbox_id(&"a1".repeat(31)));
        assert!(!is_mailbox_id(&format!("{}../", "a".repeat(61))));
    }
}
