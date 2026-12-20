//! Who may use the streamer's stickers and emoji on this site (requirements В-745…В-747).
//!
//! The rules are in `syrnyk_core::sticker_access`; this module reads the facts they need: the
//! streamer's choices, whether the site is free, whether the fundraising goal is reached, and the
//! person's subscription. Emoji are free for everybody until the streamer keeps them for
//! subscribers; stickers keep their own choice in [`crate::stickers::StickerSettings`].
//!
//! Emoji of the channel are drawn by the viewers' pages from the channel's list. While they are
//! kept for subscribers, the pages draw a channel emoji only when the message carries it, and the
//! server adds it to the message only for an author who may use it (see
//! [`crate::packs::own_emotes`]). So a viewer without a subscription sees plain `:name:` text, as
//! on other platforms.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use syrnyk_core::sticker_access::{Access, Facts, Place, SetKind, SetTerms, Verdict, streamer_set};

/// Settings key of [`EmojiSettings`].
const KEY: &str = "emoji_access";

/// The streamer's choice for the channel's emoji.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmojiSettings {
    /// Who uses the channel's emoji; everybody by default (В-747).
    pub access: Access,
}

/// The streamer's choice for the channel's emoji.
///
/// # Errors
/// Fails when the database fails.
pub async fn emoji_settings(app: &App) -> Result<EmojiSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Stores the streamer's choice for the channel's emoji.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_emoji_settings(
    app: &App,
    actor: &str,
    value: EmojiSettings,
) -> Result<(), AppError> {
    app.save_setting(KEY, &value).await?;
    app.audit(actor, "emoji.access", "", value.access.as_str())
        .await
}

/// Who uses a set of this kind on SyrnykCast and in Lystuvalka, and the streamer's marks on it
/// (В-768, В-769): the data every set carries.
///
/// # Errors
/// Fails when the database fails.
pub async fn terms(app: &App, kind: SetKind) -> Result<SetTerms, AppError> {
    let access = match kind {
        SetKind::Emoji => emoji_settings(app).await?.access,
        SetKind::Stickers => crate::stickers::settings(app).await?.access,
    };
    Ok(SetTerms {
        marks: crate::set_marks::load(app).await?.set(kind),
        ..SetTerms::new(access)
    })
}

/// Whether the person may use sets kept for subscribers: they hold a running subscription that
/// includes this kind of picture (any tier for emoji, a tier with «Наліпки й GIF» for stickers),
/// or they are the streamer, who uses their own sets as on other platforms.
///
/// # Errors
/// Fails when the database fails.
pub async fn subscribed(app: &App, person_id: &str, kind: SetKind) -> Result<bool, AppError> {
    if let Some(status) = crate::subscriptions::status(app, person_id.to_owned()).await? {
        let includes = match kind {
            SetKind::Emoji => true,
            SetKind::Stickers => crate::subscriptions::settings(app)
                .await?
                .tiers
                .get(status.tier.saturating_sub(1))
                .is_some_and(|tier| tier.stickers),
        };
        if includes {
            return Ok(true);
        }
    }
    Ok(crate::people::viewer_by_id(app, person_id.to_owned())
        .await?
        .is_some_and(|viewer| viewer.is_owner()))
}

/// What the rules decide for this person (or a visitor who has not signed in) in the channel's
/// own chat.
///
/// # Errors
/// Fails when the database fails.
pub async fn verdict(
    app: &App,
    kind: SetKind,
    person_id: Option<&str>,
) -> Result<Verdict, AppError> {
    let terms = terms(app, kind).await?;
    // The common case needs no more reading.
    if terms.syrnykcast == Access::Everyone {
        return Ok(Verdict::Allowed);
    }
    let facts = Facts {
        free_site: app.site().free_site,
        goal_reached: crate::fund_goal::reached(app).await?,
        subscribed: match person_id {
            Some(person) => subscribed(app, person, kind).await?,
            None => false,
        },
    };
    Ok(streamer_set(kind, terms, Place::OwnChannel, facts))
}

/// Whether the channel's emoji are kept for subscribers right now: a page then draws a channel
/// emoji only when the message carries it.
///
/// # Errors
/// Fails when the database fails.
pub async fn emoji_kept_for_subscribers(app: &App) -> Result<bool, AppError> {
    Ok(verdict(app, SetKind::Emoji, None).await? == Verdict::SubscribersOnly)
}

/// The three switches of the subscription's perks that a ready rule set fills (В-774).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Switches {
    /// Who uses the channel's emoji.
    pub emoji: Access,
    /// Who sends the channel's stickers and GIF.
    pub stickers: Access,
    /// Whether subscribers make their own packs (В-747).
    pub packs: bool,
}

/// A ready rule set: one press fills the switches, and the streamer changes each by hand after
/// it (В-774).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// «Лише для передплатників» (subscribers only): the channel's emoji and stickers only for subscribers,
    /// no own packs.
    Platforms,
    /// «Більше свободи»: the defaults of В-747. Emoji for everybody, stickers free in a tier with
    /// «Наліпки й GIF» (others pay the price of the stickers card), own packs on.
    Freedom,
}

impl Preset {
    /// Every ready rule set.
    pub const ALL: [Self; 2] = [Self::Platforms, Self::Freedom];

    /// What this rule set puts in the switches.
    #[must_use]
    pub const fn switches(self) -> Switches {
        match self {
            Self::Platforms => Switches {
                emoji: Access::Subscribers,
                stickers: Access::Subscribers,
                packs: false,
            },
            Self::Freedom => Switches {
                emoji: Access::Everyone,
                stickers: Access::Everyone,
                packs: true,
            },
        }
    }

    /// The rule set the switches match now, if any.
    #[must_use]
    pub fn matching(now: Switches) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.switches() == now)
    }
}

/// The switches as they are now.
///
/// # Errors
/// Fails when the database fails.
pub async fn switches(app: &App) -> Result<Switches, AppError> {
    Ok(Switches {
        emoji: emoji_settings(app).await?.access,
        stickers: crate::stickers::settings(app).await?.access,
        packs: crate::packs::settings(app).await?.enabled,
    })
}

/// Fills the switches from a ready rule set; the price, the review of packs and their limits
/// stay as the streamer set them.
///
/// # Errors
/// Fails when the database fails.
pub async fn apply_preset(app: &App, actor: &str, preset: Preset) -> Result<Switches, AppError> {
    let wanted = preset.switches();
    save_emoji_settings(
        app,
        actor,
        EmojiSettings {
            access: wanted.emoji,
        },
    )
    .await?;
    let stickers = crate::stickers::StickerSettings {
        access: wanted.stickers,
        ..crate::stickers::settings(app).await?
    };
    crate::stickers::save_settings(app, stickers).await?;
    crate::packs::set_enabled(app, actor, wanted.packs).await?;
    let name = match preset {
        Preset::Platforms => "platforms",
        Preset::Freedom => "freedom",
    };
    app.audit(actor, "sticker_access.preset", "", name).await?;
    Ok(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freedom_is_the_default_and_each_preset_is_told_apart() {
        let defaults = Switches {
            emoji: EmojiSettings::default().access,
            stickers: crate::stickers::StickerSettings::default().access,
            packs: crate::packs::PackSettings::default().enabled,
        };
        assert_eq!(Preset::matching(defaults), Some(Preset::Freedom));
        assert_eq!(
            Preset::matching(Preset::Platforms.switches()),
            Some(Preset::Platforms)
        );
        let mixed = Switches {
            packs: true,
            ..Preset::Platforms.switches()
        };
        assert_eq!(Preset::matching(mixed), None);
    }
}
