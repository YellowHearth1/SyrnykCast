//! Roles and permissions. The server checks these on every privileged action.

use serde::{Deserialize, Serialize};

/// One thing a person may be allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Ignore the word filter on this site.
    BypassWordFilter,
    /// Ignore slow mode.
    BypassSlowMode,
    /// Delete chat messages.
    DeleteMessages,
    /// Give timeouts.
    Timeout,
    /// Ban people.
    Ban,
    /// Lift bans and timeouts.
    LiftSanctions,
    /// Change the title and the current game.
    ManageStream,
    /// Edit the game catalogue.
    ManageGames,
    /// Add and remove emoji.
    ManageEmotes,
    /// Edit channel point rewards.
    ManageRewards,
    /// Assign roles.
    ManageRoles,
    /// Change word rules and bot settings.
    ManageBot,
    /// Change site appearance, sign-in keys and webhooks.
    ManageSite,
}

/// Roles every installation starts with. Owners may add their own in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinRole {
    /// The person who runs the server.
    Owner,
    /// «Редактор»: runs the channel next to the streamer.
    Editor,
    /// «Модератор»: keeps the chat in order.
    Moderator,
    /// «Митець»: maintains emoji and artwork.
    Artist,
    /// «VIP»: a trusted viewer.
    Vip,
}

impl BuiltinRole {
    /// All built-in roles, strongest first.
    pub const ALL: [Self; 5] = [
        Self::Owner,
        Self::Editor,
        Self::Moderator,
        Self::Artist,
        Self::Vip,
    ];

    /// Identifier stored in the database.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Editor => "editor",
            Self::Moderator => "moderator",
            Self::Artist => "artist",
            Self::Vip => "vip",
        }
    }

    /// Ukrainian name shown by default. Owners may rename it.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Owner => "Власник",
            Self::Editor => "Редактор",
            Self::Moderator => "Модератор",
            Self::Artist => "Митець",
            Self::Vip => "VIP",
        }
    }

    /// What the role allows.
    #[must_use]
    pub fn permissions(self) -> &'static [Permission] {
        use Permission as P;
        match self {
            Self::Owner => &[
                P::BypassWordFilter,
                P::BypassSlowMode,
                P::DeleteMessages,
                P::Timeout,
                P::Ban,
                P::LiftSanctions,
                P::ManageStream,
                P::ManageGames,
                P::ManageEmotes,
                P::ManageRewards,
                P::ManageRoles,
                P::ManageBot,
                P::ManageSite,
            ],
            Self::Editor => &[
                P::BypassSlowMode,
                P::DeleteMessages,
                P::Timeout,
                P::LiftSanctions,
                P::ManageStream,
                P::ManageGames,
                P::ManageEmotes,
                P::ManageRewards,
            ],
            Self::Moderator => &[
                P::BypassSlowMode,
                P::DeleteMessages,
                P::Timeout,
                P::Ban,
                P::LiftSanctions,
            ],
            Self::Artist => &[P::ManageEmotes],
            Self::Vip => &[P::BypassSlowMode],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owner_controls_site_and_roles() {
        for role in BuiltinRole::ALL {
            let powerful = role.permissions().contains(&Permission::ManageSite)
                || role.permissions().contains(&Permission::ManageRoles);
            assert_eq!(powerful, role == BuiltinRole::Owner, "{role:?}");
        }
    }

    #[test]
    fn vip_and_artist_cannot_moderate() {
        for role in [BuiltinRole::Vip, BuiltinRole::Artist] {
            assert!(!role.permissions().contains(&Permission::Ban));
            assert!(!role.permissions().contains(&Permission::Timeout));
            assert!(!role.permissions().contains(&Permission::DeleteMessages));
        }
    }
}
