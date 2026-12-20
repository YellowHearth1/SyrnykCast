//! Stickers in chat (requirements В-182, В-183, В-185, В-435 and В-745…В-747).
//!
//! The streamer fills the channel's own set with big pictures, still or animated: a GIF becomes an
//! animated sticker. A viewer sends one to chat; it costs a little of the channel's currency unless
//! the streamer made stickers free or the viewer's subscription tier includes them. The streamer
//! may also keep the set for subscribers alone (В-745) until a fundraising goal opens it to
//! everybody (В-746). The pictures live in the site's own store, so a sticker never makes a
//! viewer's browser contact another site.

use crate::app::{App, AppError};
use crate::chat::{self, ChatRefusal};
use crate::people::Viewer;
use crate::wallet::{self, Change};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Sticker;
use syrnyk_core::sticker_access::{Access, SetKind, Verdict};
use thiserror::Error;

/// Settings key of [`StickerSettings`].
const KEY: &str = "stickers";
/// Most stickers in one channel's set, so the menu stays quick to scroll and load.
pub const MAX_STICKERS: i64 = 200;
/// Wallet history kind of a sticker payment and of its refund.
const WALLET_KIND: &str = "sticker";

/// The streamer's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StickerSettings {
    /// Viewers may send stickers to chat.
    pub enabled: bool,
    /// Price of one sticker in the channel's currency; 0 makes stickers free for everybody.
    pub price: u32,
    /// Who may send them: everybody at the price, or subscribers alone (В-745).
    pub access: Access,
}

impl Default for StickerSettings {
    /// Off on a new site; two units of currency each, subscribers with stickers in their tier send
    /// them free (В-747).
    fn default() -> Self {
        Self {
            enabled: false,
            price: 2,
            access: Access::Everyone,
        }
    }
}

/// One sticker of the set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StickerInfo {
    /// Name, as in the emoji names: letters, digits and `_`.
    pub name: String,
    /// Content hash of the picture.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
    /// File size.
    pub bytes: i64,
}

/// Why a sticker could not be sent.
#[derive(Debug, Error)]
pub enum SendError {
    /// The streamer has not opened stickers.
    #[error("Наліпки на цьому каналі вимкнено.")]
    Closed,
    /// The streamer kept the channel's stickers for subscribers.
    #[error("Наліпки каналу — лише для передплатників. Оформіть підписку у вікні «Підписатися».")]
    SubscribersOnly,
    /// Stickers of people's packs are for subscribers.
    #[error(
        "Наліпки з пакунків надсилають лише передплатники каналу. Додати пакунок собі можна й без підписки."
    )]
    NotSubscriber,
    /// No sticker of that name.
    #[error("Такої наліпки немає. Можливо, стример її прибрав.")]
    Unknown,
    /// Moderators banned this sticker or its pack (В-771).
    #[error("Модератори заборонили цю наліпку або її пакунок у чаті.")]
    Banned,
    /// Not enough currency.
    #[error("Не вистачає: наліпка коштує {cost}, а в гаманці {balance}.")]
    NotEnoughMoney {
        /// Price.
        cost: String,
        /// What the wallet holds.
        balance: String,
    },
    /// The chat refused, as it would refuse a message.
    #[error(transparent)]
    Chat(#[from] ChatRefusal),
    /// Server failure.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for SendError {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

/// The streamer's choices.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<StickerSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Stores the streamer's choices.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_settings(app: &App, value: StickerSettings) -> Result<(), AppError> {
    app.save_setting(KEY, &value).await
}

/// The channel's set, by name.
///
/// # Errors
/// Fails when the database fails.
pub async fn list(app: &App) -> Result<Vec<StickerInfo>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db
                .prepare("SELECT name, hash, animated, bytes FROM stickers ORDER BY lower(name)")?;
            let rows = statement.query_map([], |row| {
                Ok(StickerInfo {
                    name: row.get(0)?,
                    hash: row.get(1)?,
                    animated: row.get(2)?,
                    bytes: row.get(3)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// One sticker by name.
async fn find(app: &App, name: &str) -> Result<Option<Sticker>, AppError> {
    let name = name.to_owned();
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT name, hash, animated FROM stickers WHERE name = ?1",
                [name],
                |row| {
                    Ok(Sticker {
                        name: row.get(0)?,
                        hash: row.get(1)?,
                        animated: row.get(2)?,
                        pack: None,
                        banned: false,
                    })
                },
            )
            .optional()
        })
        .await?)
}

/// Adds a sticker or replaces the picture of one with the same name. Returns `false` when the set
/// is full.
///
/// # Errors
/// Fails when the database fails.
pub async fn store(app: &App, info: StickerInfo, actor: &str) -> Result<bool, AppError> {
    let actor = actor.to_owned();
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let others: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM stickers WHERE name <> ?1",
                [&info.name],
                |row| row.get(0),
            )?;
            if others >= MAX_STICKERS {
                return Ok(false);
            }
            transaction.execute(
                "INSERT OR REPLACE INTO stickers (name, hash, animated, bytes, created_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![info.name, info.hash, info.animated, info.bytes, actor, now],
            )?;
            transaction.commit()?;
            Ok(true)
        })
        .await?)
}

/// Removes a sticker. Messages that showed it keep showing it.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove(app: &App, name: &str) -> Result<bool, AppError> {
    let name = name.to_owned();
    Ok(app
        .db
        .run(move |db| db.execute("DELETE FROM stickers WHERE name = ?1", [name]))
        .await?
        > 0)
}

/// What one sticker costs this person: nothing when stickers are free, the whole site is free
/// (requirement В-588), the fundraising goal is reached (В-746) or their tier includes them.
///
/// # Errors
/// Fails when the database fails.
pub async fn price_for(
    app: &App,
    settings: StickerSettings,
    person_id: &str,
) -> Result<i64, AppError> {
    if settings.price == 0 || app.site().free_site || crate::fund_goal::reached(app).await? {
        return Ok(0);
    }
    if let Some(status) = crate::subscriptions::status(app, person_id.to_owned()).await? {
        let tiers = crate::subscriptions::settings(app).await?.tiers;
        if tiers
            .get(status.tier.saturating_sub(1))
            .is_some_and(|tier| tier.stickers)
        {
            return Ok(0);
        }
    }
    Ok(i64::from(settings.price))
}

/// Takes `amount` from the wallet, or puts it back when `amount` is negative.
async fn change_wallet(
    app: &App,
    person_id: &str,
    amount: i64,
    name: &str,
) -> Result<Result<(), i64>, AppError> {
    let person_id = person_id.to_owned();
    let detail = json!({ "name": name });
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let change = Change {
                person_id: &person_id,
                amount: -amount,
                kind: WALLET_KIND,
                reference: "",
                detail,
            };
            if let Err(balance) = wallet::apply(&transaction, &change, now)? {
                return Ok(Err(balance));
            }
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?)
}

/// Sends a sticker to chat for the viewer. Returns what it cost.
///
/// # Errors
/// Refuses when stickers are off, the sticker is gone, the wallet holds too little, or the chat
/// would refuse a message from this person (rules not accepted, a ban, writing too fast).
pub async fn send(app: &App, viewer: &Viewer, name: &str) -> Result<i64, SendError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Err(SendError::Closed);
    }
    let sticker = find(app, name).await?.ok_or(SendError::Unknown)?;
    if crate::sticker_access::verdict(app, SetKind::Stickers, Some(&viewer.id)).await?
        != Verdict::Allowed
    {
        return Err(SendError::SubscribersOnly);
    }
    deliver(app, viewer, settings, sticker).await
}

/// Sends a sticker from a subscriber's own pack or one they added (В-457, В-458), at the
/// price of the channel's stickers. Returns what it cost.
///
/// # Errors
/// Refuses when packs are off for this person, the sticker is gone, the wallet holds too little,
/// or the chat would refuse a message from this person.
pub async fn send_from_pack(
    app: &App,
    viewer: &Viewer,
    pack_id: &str,
    name: &str,
) -> Result<i64, SendError> {
    match crate::packs::allowed(app, &viewer.id).await? {
        Ok(()) => {}
        Err(crate::packs::PackError::NotSubscriber) => return Err(SendError::NotSubscriber),
        Err(_) => return Err(SendError::Closed),
    }
    let sticker =
        crate::packs::find_sticker(app, viewer.id.clone(), pack_id.to_owned(), name.to_owned())
            .await?
            .ok_or(SendError::Unknown)?;
    deliver(app, viewer, settings(app).await?, sticker).await
}

/// Sends a sticker the person saved from the chat (В-453), at the price of the channel's stickers.
/// Returns what it cost.
///
/// # Errors
/// Refuses when saving is off for this person, the sticker is not among their saved ones, the
/// wallet holds too little, or the chat would refuse a message from this person.
pub async fn send_saved(app: &App, viewer: &Viewer, hash: &str) -> Result<i64, SendError> {
    if crate::packs::allowed(app, &viewer.id).await?.is_err() {
        return Err(SendError::Closed);
    }
    let sticker = crate::packs::find_saved(app, viewer.id.clone(), hash.to_owned())
        .await?
        .ok_or(SendError::Unknown)?;
    deliver(app, viewer, settings(app).await?, sticker).await
}

/// Checks the chat, takes the price and publishes; the price goes back when publishing fails.
async fn deliver(
    app: &App,
    viewer: &Viewer,
    settings: StickerSettings,
    sticker: Sticker,
) -> Result<i64, SendError> {
    // Everything the chat would refuse is checked before any money moves.
    if crate::sticker_bans::is_banned(app, &sticker.hash, sticker.pack.as_deref()).await? {
        return Err(SendError::Banned);
    }
    chat::check_can_post(app, viewer).await?;
    chat::check_shield(app, viewer, syrnyk_core::chat_shield::Post::Sticker).await?;
    // The streamer never pays for their own channel's stickers.
    let cost = if viewer.is_owner() {
        0
    } else {
        price_for(app, settings, &viewer.id).await?
    };
    if cost > 0
        && let Err(balance) = change_wallet(app, &viewer.id, cost, &sticker.name).await?
    {
        let currency = wallet::settings(app).await?;
        return Err(SendError::NotEnoughMoney {
            cost: currency.amount(cost),
            balance: currency.amount(balance),
        });
    }
    let sticker_name = sticker.name.clone();
    if let Err(error) = chat::publish_sticker(app, viewer, sticker).await {
        if cost > 0 {
            // Putting money back cannot run short, so its result needs no check.
            let _refunded = change_wallet(app, &viewer.id, -cost, &sticker_name).await?;
        }
        return Err(error.into());
    }
    Ok(cost)
}
