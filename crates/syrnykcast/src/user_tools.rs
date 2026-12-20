//! What the streamer can do with one particular person, platform by platform.
//!
//! Platforms differ a lot: Twitch has warnings and VIPs, YouTube has neither, and this site has its
//! own roles. The list is built here so that the page can show every action, including the ones
//! that are impossible right now, together with the reason.

use serde::Serialize;
use syrnyk_core::chat::Platform;

const SCOPE_BAN: &str = "moderator:manage:banned_users";
const SCOPE_WARN: &str = "moderator:manage:warnings";
const SCOPE_SHOUTOUT: &str = "moderator:manage:shoutouts";
const SCOPE_MODERATORS: &str = "channel:manage:moderators";
const SCOPE_VIPS: &str = "channel:manage:vips";

/// Why an action cannot be used now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocked {
    /// The person using the page lacks this right.
    NoRight,
    /// The bot account is not linked.
    BotMissing,
    /// The streamer's own account is not linked.
    ChannelMissing,
    /// The account was linked before this permission existed and must be linked again.
    Relink,
    /// YouTube allows this only during a broadcast.
    NoBroadcast,
    /// The channel owner and fellow moderators are out of reach.
    Protected,
    /// The account has no profile on this site.
    NoProfile,
}

/// One action in the person's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tool {
    /// Action name the page sends back.
    pub action: &'static str,
    /// Where it takes effect.
    pub platform: Platform,
    /// Why it is unavailable, if it is.
    pub blocked: Option<Blocked>,
}

/// Rights of the person using the page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rights {
    /// May give timeouts and warnings.
    pub timeout: bool,
    /// May ban.
    pub ban: bool,
    /// May lift bans and timeouts.
    pub lift: bool,
    /// May change roles.
    pub roles: bool,
    /// May promote other channels.
    pub stream: bool,
}

/// Linked accounts. `Some` holds the granted permissions; an empty list means they are unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Links {
    /// Twitch bot.
    pub twitch_bot: Option<Vec<String>>,
    /// The streamer's Twitch account.
    pub twitch_channel: Option<Vec<String>>,
    /// YouTube bot is linked.
    pub youtube_bot: bool,
    /// YouTube has a running broadcast.
    pub youtube_live: bool,
}

/// What is known about the person.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Person {
    /// Owns the channel on this platform.
    pub is_owner: bool,
    /// Moderates the channel on this platform.
    pub is_moderator: bool,
    /// Twitch VIP.
    pub is_vip: bool,
    /// Currently banned or timed out.
    pub sanctioned: bool,
    /// May not be punished by the person using the page.
    pub protected: bool,
    /// Has a profile on this site.
    pub has_profile: bool,
    /// Holds the moderator role on this site.
    pub site_moderator: bool,
    /// Holds the VIP role on this site.
    pub site_vip: bool,
}

fn scope_gap(account: Option<&Vec<String>>, scope: &str, missing: Blocked) -> Option<Blocked> {
    match account {
        None => Some(missing),
        Some(scopes) if !scopes.is_empty() && !scopes.iter().any(|known| known == scope) => {
            Some(Blocked::Relink)
        }
        Some(_) => None,
    }
}

fn first(reasons: impl IntoIterator<Item = Option<Blocked>>) -> Option<Blocked> {
    reasons.into_iter().flatten().next()
}

const fn allowed(right: bool) -> Option<Blocked> {
    if right { None } else { Some(Blocked::NoRight) }
}

struct Builder<'a> {
    rights: Rights,
    person: Person,
    links: &'a Links,
    tools: Vec<Tool>,
}

impl Builder<'_> {
    fn add(&mut self, action: &'static str, platform: Platform, blocked: Option<Blocked>) {
        self.tools.push(Tool {
            action,
            platform,
            blocked,
        });
    }

    fn protection(&self) -> Option<Blocked> {
        (self.person.protected || self.person.is_owner).then_some(Blocked::Protected)
    }

    /// Timeout, ban and lifting, which exist everywhere.
    fn punishments(&mut self, platform: Platform, connection: Option<Blocked>) {
        let protection = self.protection();
        self.add(
            "timeout",
            platform,
            first([allowed(self.rights.timeout), protection, connection]),
        );
        self.add(
            "ban",
            platform,
            first([allowed(self.rights.ban), protection, connection]),
        );
        if self.person.sanctioned {
            self.add(
                "unban",
                platform,
                first([allowed(self.rights.lift), connection]),
            );
        }
    }

    fn twitch(&mut self) {
        let bot = self.links.twitch_bot.as_ref();
        let channel = self.links.twitch_channel.as_ref();
        self.punishments(
            Platform::Twitch,
            scope_gap(bot, SCOPE_BAN, Blocked::BotMissing),
        );
        let protection = self.protection();
        self.add(
            "warn",
            Platform::Twitch,
            first([
                allowed(self.rights.timeout),
                protection,
                scope_gap(bot, SCOPE_WARN, Blocked::BotMissing),
            ]),
        );
        let roles = allowed(self.rights.roles);
        let moderators = scope_gap(channel, SCOPE_MODERATORS, Blocked::ChannelMissing);
        let owner = self.person.is_owner.then_some(Blocked::Protected);
        let action = if self.person.is_moderator {
            "remove_moderator"
        } else {
            "add_moderator"
        };
        self.add(action, Platform::Twitch, first([roles, owner, moderators]));
        let vips = scope_gap(channel, SCOPE_VIPS, Blocked::ChannelMissing);
        let action = if self.person.is_vip {
            "remove_vip"
        } else {
            "add_vip"
        };
        self.add(action, Platform::Twitch, first([roles, owner, vips]));
        self.add(
            "shoutout",
            Platform::Twitch,
            first([
                allowed(self.rights.stream),
                owner,
                scope_gap(bot, SCOPE_SHOUTOUT, Blocked::BotMissing),
            ]),
        );
    }

    fn youtube(&mut self) {
        let connection = if !self.links.youtube_bot {
            Some(Blocked::BotMissing)
        } else if !self.links.youtube_live {
            Some(Blocked::NoBroadcast)
        } else {
            None
        };
        self.punishments(Platform::YouTube, connection);
        let action = if self.person.is_moderator {
            "remove_moderator"
        } else {
            "add_moderator"
        };
        let owner = self.person.is_owner.then_some(Blocked::Protected);
        self.add(
            action,
            Platform::YouTube,
            first([allowed(self.rights.roles), owner, connection]),
        );
    }

    fn site(&mut self) {
        self.punishments(Platform::SyrnykCast, None);
        let blocked = first([
            allowed(self.rights.roles),
            (!self.person.has_profile).then_some(Blocked::NoProfile),
            self.person.is_owner.then_some(Blocked::Protected),
        ]);
        let moderator = if self.person.site_moderator {
            "remove_site_moderator"
        } else {
            "add_site_moderator"
        };
        self.add(moderator, Platform::SyrnykCast, blocked);
        let vip = if self.person.site_vip {
            "remove_site_vip"
        } else {
            "add_site_vip"
        };
        self.add(vip, Platform::SyrnykCast, blocked);
    }
}

/// Lists every action for a person who wrote on `platform`.
#[must_use]
pub fn tools_for(platform: Platform, person: Person, rights: Rights, links: &Links) -> Vec<Tool> {
    let mut builder = Builder {
        rights,
        person,
        links,
        tools: Vec::new(),
    };
    match platform {
        Platform::Twitch => builder.twitch(),
        Platform::YouTube => builder.youtube(),
        Platform::SyrnykCast => {}
    }
    builder.site();
    builder.tools
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const ALL: Rights = Rights {
        timeout: true,
        ban: true,
        lift: true,
        roles: true,
        stream: true,
    };

    fn linked() -> Links {
        Links {
            twitch_bot: Some(Vec::new()),
            twitch_channel: Some(Vec::new()),
            youtube_bot: true,
            youtube_live: true,
        }
    }

    fn find(tools: &[Tool], platform: Platform, action: &str) -> Option<Blocked> {
        tools
            .iter()
            .find(|tool| tool.platform == platform && tool.action == action)
            .unwrap_or_else(|| panic!("{action} is missing"))
            .blocked
    }

    fn has(tools: &[Tool], platform: Platform, action: &str) -> bool {
        tools
            .iter()
            .any(|tool| tool.platform == platform && tool.action == action)
    }

    #[test]
    fn each_platform_offers_what_it_really_has() {
        let twitch = tools_for(Platform::Twitch, Person::default(), ALL, &linked());
        for action in [
            "timeout",
            "ban",
            "warn",
            "add_moderator",
            "add_vip",
            "shoutout",
        ] {
            assert_eq!(find(&twitch, Platform::Twitch, action), None, "{action}");
        }
        let youtube = tools_for(Platform::YouTube, Person::default(), ALL, &linked());
        assert!(has(&youtube, Platform::YouTube, "add_moderator"));
        for action in ["warn", "add_vip", "shoutout"] {
            assert!(!has(&youtube, Platform::YouTube, action), "{action}");
        }
        let site = tools_for(Platform::SyrnykCast, Person::default(), ALL, &linked());
        assert!(
            site.iter()
                .all(|tool| tool.platform == Platform::SyrnykCast)
        );
    }

    #[test]
    fn the_page_is_told_why_something_is_impossible() {
        let tools = tools_for(Platform::Twitch, Person::default(), ALL, &Links::default());
        assert_eq!(
            find(&tools, Platform::Twitch, "ban"),
            Some(Blocked::BotMissing)
        );
        assert_eq!(
            find(&tools, Platform::Twitch, "add_vip"),
            Some(Blocked::ChannelMissing)
        );
        let idle = Links {
            youtube_live: false,
            ..linked()
        };
        let tools = tools_for(Platform::YouTube, Person::default(), ALL, &idle);
        assert_eq!(
            find(&tools, Platform::YouTube, "ban"),
            Some(Blocked::NoBroadcast)
        );
    }

    #[test]
    fn accounts_linked_before_a_permission_existed_are_asked_to_relink() {
        let links = Links {
            twitch_bot: Some(vec![SCOPE_BAN.to_owned()]),
            ..linked()
        };
        let tools = tools_for(Platform::Twitch, Person::default(), ALL, &links);
        assert_eq!(find(&tools, Platform::Twitch, "ban"), None);
        assert_eq!(
            find(&tools, Platform::Twitch, "warn"),
            Some(Blocked::Relink)
        );
    }

    #[test]
    fn roles_and_protection_are_respected() {
        let moderator = Rights {
            timeout: true,
            ..Rights::default()
        };
        let tools = tools_for(Platform::Twitch, Person::default(), moderator, &linked());
        assert_eq!(find(&tools, Platform::Twitch, "timeout"), None);
        assert_eq!(
            find(&tools, Platform::Twitch, "ban"),
            Some(Blocked::NoRight)
        );
        assert_eq!(
            find(&tools, Platform::Twitch, "add_vip"),
            Some(Blocked::NoRight)
        );
        let owner = Person {
            is_owner: true,
            ..Person::default()
        };
        let tools = tools_for(Platform::Twitch, owner, ALL, &linked());
        assert_eq!(
            find(&tools, Platform::Twitch, "ban"),
            Some(Blocked::Protected)
        );
    }

    #[test]
    fn current_state_decides_which_way_a_toggle_goes() {
        let person = Person {
            is_moderator: true,
            is_vip: true,
            sanctioned: true,
            has_profile: true,
            site_vip: true,
            ..Person::default()
        };
        let tools = tools_for(Platform::Twitch, person, ALL, &linked());
        for action in ["remove_moderator", "remove_vip", "unban"] {
            assert!(has(&tools, Platform::Twitch, action), "{action}");
        }
        assert!(has(&tools, Platform::SyrnykCast, "remove_site_vip"));
        assert!(has(&tools, Platform::SyrnykCast, "add_site_moderator"));
    }

    #[test]
    fn site_roles_need_a_profile() {
        let tools = tools_for(Platform::YouTube, Person::default(), ALL, &linked());
        assert_eq!(
            find(&tools, Platform::SyrnykCast, "add_site_vip"),
            Some(Blocked::NoProfile)
        );
    }
}
