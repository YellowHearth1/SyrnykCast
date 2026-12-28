//! Unified chat types: one message shape for every platform.

use crate::alerts::Sound;
use serde::{Deserialize, Serialize};

/// A chat platform the bridge can talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    /// The self-hosted site itself.
    SyrnykCast,
    /// twitch.tv.
    Twitch,
    /// youtube.com live chat.
    YouTube,
}

impl Platform {
    /// Every supported platform, in display order.
    pub const ALL: [Self; 3] = [Self::SyrnykCast, Self::Twitch, Self::YouTube];

    /// Stable lowercase identifier used in the database and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SyrnykCast => "syrnykcast",
            Self::Twitch => "twitch",
            Self::YouTube => "youtube",
        }
    }

    /// Short tag put in front of relayed messages.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::SyrnykCast => "SC",
            Self::Twitch => "TW",
            Self::YouTube => "YT",
        }
    }

    /// Parses the identifier produced by [`Platform::as_str`].
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }
}

/// Who wrote a message, as the source platform reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAuthor {
    /// Stable account id on the source platform. Never a display name.
    pub platform_user_id: String,
    /// Name shown in chat.
    pub display_name: String,
    /// SyrnykCast person this account is linked to, when known.
    pub person_id: Option<String>,
    /// The author owns the channel on the source platform.
    pub is_owner: bool,
    /// The author moderates the channel on the source platform.
    pub is_moderator: bool,
    /// Name used to mention this account on its platform, such as a Twitch login.
    #[serde(default)]
    pub handle: String,
    /// Marks the platform gives this account.
    #[serde(default)]
    pub badges: Vec<AuthorBadge>,
    /// Name colour the account chose on its platform (Twitch), `#RRGGBB`. A colour chosen on the
    /// site wins; pages make either readable on their theme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Version of the platform's subscriber badge (Twitch: months and tier, such as `3` or
    /// `2012`), whose picture the server keeps; `None` for people who show none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_badge: Option<String>,
}

/// A badge version as Twitch writes it: up to eight digits, or `None` for anything else.
#[must_use]
pub fn badge_version(raw: &str) -> Option<String> {
    ((1..=8).contains(&raw.len()) && raw.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| raw.to_owned())
}

/// A platform's name colour as `#RRGGBB`, or `None` for anything else, such as Twitch's empty
/// colour for people who never chose one.
#[must_use]
pub fn platform_color(raw: &str) -> Option<String> {
    let digits = raw.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| format!("#{}", digits.to_ascii_uppercase()))
}

/// A mark next to a name, as the source platform reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorBadge {
    /// Twitch subscriber.
    Subscriber,
    /// Twitch VIP.
    Vip,
    /// YouTube channel member.
    Member,
    /// Identity confirmed by the platform.
    Verified,
    /// The channel's own bot, shown under the name the streamer gave it.
    Bot,
}

/// What kind of channel event a notice describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    /// A new or renewed subscription.
    Subscription,
    /// Gifted subscriptions or memberships.
    Gift,
    /// Another channel brought its viewers.
    Raid,
    /// A highlighted message from the channel's staff.
    Announcement,
    /// Money or bits: Super Chat, Super Sticker, YouTube gifts, charity.
    Support,
    /// A new YouTube channel member.
    Membership,
    /// A long-time supporter marks an anniversary.
    Milestone,
    /// Another event the platform shows in its chat.
    Other,
    /// Someone started following the channel on Twitch or subscribed to it on YouTube.
    Follow,
    /// A person of this site changed their name; `detail` holds the old one.
    Rename,
}

/// A sticker sent instead of text (requirement В-182): a picture from the channel's own set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sticker {
    /// Name in the channel's set.
    pub name: String,
    /// Content hash of the picture in the site's store.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
    /// The subscriber's pack it came from (В-457), so a moderator can ban the whole pack (В-771).
    /// Missing for the channel's own stickers and for saved ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    /// A moderator banned this picture after it was sent (В-771): pages show «Наліпку заборонено»
    /// in its place and never load it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub banned: bool,
}

/// A clip kept on the site, shown in its chat as a card (requirements В-119, В-121): a frame,
/// the title and the length; the video loads only when someone presses the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipCard {
    /// The kept clip's number on the site.
    pub id: i64,
    /// The title its author gave it, after the word filter.
    pub title: String,
    /// Length in milliseconds.
    pub duration_ms: u64,
}

/// A channel event shown in chat instead of an ordinary message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatNotice {
    /// What happened.
    pub kind: NoticeKind,
    /// Number that belongs to the event: months, gifts or raiders; 1 on support that is paid every
    /// month. Zero when there is none.
    #[serde(default)]
    pub count: u32,
    /// Amount as the platform writes it, for example `5,00 €`.
    #[serde(default)]
    pub amount: String,
    /// Membership level or subscription tier.
    #[serde(default)]
    pub level: String,
    /// The platform's own description, used when nothing better is known.
    #[serde(default)]
    pub detail: String,
    /// Who received a gift subscription, when it is known.
    #[serde(default)]
    pub recipient: String,
    /// What the donor chose for the alert with a code in the comment of a jar top-up; the pages
    /// for OBS show it, the chat does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<Box<NoticeChoice>>,
}

/// A picture and a sound from the streamer's own library for one alert.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeChoice {
    /// Stored hash of the picture shown in place of the alert's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The sound played in place of the alert's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound>,
}

impl ChatNotice {
    /// One gender-neutral line describing the event.
    #[must_use]
    pub fn summary(&self, name: &str) -> String {
        let level = if self.level.is_empty() {
            String::new()
        } else {
            format!(" ({})", self.level)
        };
        match self.kind {
            NoticeKind::Subscription if self.count > 1 => {
                format!("Підписка {} міс.: {name}{level}", self.count)
            }
            NoticeKind::Subscription => format!("Нова підписка: {name}{level}"),
            NoticeKind::Gift if !self.recipient.is_empty() => {
                format!("{name} дарує підписку{level}: {}", self.recipient)
            }
            NoticeKind::Gift if self.count > 0 => {
                format!("Подаровані підписки: {name}, {}", self.count)
            }
            NoticeKind::Gift => format!("Подарована підписка: {name}"),
            NoticeKind::Raid if self.count > 0 => {
                format!("Рейд: {name}, глядачів: {}", self.count)
            }
            NoticeKind::Raid => format!("Рейд: {name}"),
            NoticeKind::Announcement => format!("Оголошення: {name}"),
            NoticeKind::Support if self.count > 0 && !self.amount.is_empty() => {
                format!("Щомісячна підтримка: {name}, {}", self.amount)
            }
            NoticeKind::Support if !self.amount.is_empty() => {
                format!("Підтримка: {name}, {}", self.amount)
            }
            NoticeKind::Support => format!("Підтримка: {name}"),
            NoticeKind::Membership => format!("Новий учасник каналу: {name}{level}"),
            NoticeKind::Milestone if self.count > 0 => {
                format!("{name}: {} міс. на каналі{level}", self.count)
            }
            NoticeKind::Milestone => format!("Річниця на каналі: {name}{level}"),
            NoticeKind::Other if !self.detail.is_empty() => format!("{name}: {}", self.detail),
            NoticeKind::Other => format!("Подія на каналі: {name}"),
            NoticeKind::Follow => format!("Новий послідовник: {name}. Дякуємо!"),
            NoticeKind::Rename => format!("«{}» змінює ім'я на «{name}»", self.detail),
        }
    }
}

/// What a platform said about the message being answered, when SyrnykCast has no copy of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyHint {
    /// Name of the person answered.
    pub author: String,
    /// Their mention name.
    pub handle: String,
    /// Start of their message.
    pub excerpt: String,
}

/// One chat message in the unified timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Id inside SyrnykCast.
    pub id: String,
    /// Where the message was written.
    pub platform: Platform,
    /// Id on the source platform, needed to reply to or delete it there.
    pub platform_message_id: Option<String>,
    /// Author of the message.
    pub author: ChatAuthor,
    /// Message text as it is shown in the unified chat.
    pub text: String,
    /// Unified id of the message this one answers.
    pub reply_to: Option<String>,
    /// Details of the answered message when it is not stored here.
    #[serde(default)]
    pub reply_hint: Option<ReplyHint>,
    /// Set when this entry is a channel event; `text` is then the person's own comment.
    #[serde(default)]
    pub notice: Option<ChatNotice>,
    /// Set when the message is a sticker; `text` then names it for places that show text only.
    #[serde(default)]
    pub sticker: Option<Sticker>,
    /// Set when the message shows a clip kept on the site; `text` then names it for places that
    /// show text only.
    #[serde(default)]
    pub clip: Option<ClipCard>,
    /// Unix time in milliseconds.
    pub sent_at_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_versions_are_plain_digits() {
        assert_eq!(badge_version("2012").as_deref(), Some("2012"));
        for wrong in ["", "../x", "1a", "123456789", "-1"] {
            assert_eq!(badge_version(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn platform_colours_are_taken_only_as_plain_hex() {
        assert_eq!(platform_color("#1e90ff").as_deref(), Some("#1E90FF"));
        for wrong in [
            "",
            "#",
            "1E90FF",
            "#1E90F",
            "#1E90FFAA",
            "#GGGGGG",
            "red",
            "#1E90FF;x",
        ] {
            assert_eq!(platform_color(wrong), None, "{wrong}");
        }
    }
}
