//! Video and music requests from YouTube: the queue, the minutes and the request player in OBS.
//! The rules live in `syrnyk_core::media_requests`.
//!
//! A viewer pastes a link and chooses the fragment; the server asks YouTube's open oEmbed address
//! (no key) whether the video exists and may be shown on other sites, takes the minutes and puts
//! the request in the queue. The player page in OBS asks for the next request with its own secret
//! key, plays it in YouTube's privacy-enhanced player and reports how much it played; what was not
//! played goes back to the viewer. Nothing is downloaded from YouTube: its terms forbid that.
//!
//! Instant playback (В-503) is paid with channel points and plays at once: it
//! goes before the queue, and a regular request that was playing pauses and later goes on from
//! where it stopped. One instant playback runs at a time, and only while the player answers, so
//! nobody pays for something that will not play; what was not played comes back as points.
//!
//! A video chosen with a donation (`donatello_media`) waits in the same queue. Its donor may be
//! nobody the site knows, and nothing was taken for it here, so nothing comes back.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::{random_id, random_token, secrets_equal};
use crate::people::Viewer;
use crate::wallet::{self, Change};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::NoticeKind;
use syrnyk_core::media_requests::{
    self as rules, Charge, FragmentError, RequestSettings, SettingsError, format_time,
    instant_cost, instant_refund,
};
use thiserror::Error;

/// Settings key of [`RequestSettings`].
const KEY: &str = "media_requests";
/// Encrypted storage key of the player's secret.
const PLAYER_KEY: &str = "media_player";
/// A request the player stopped reporting about ends this long after it should have.
const GRACE_MS: i64 = 60_000;
/// Longest title kept from YouTube.
const MAX_TITLE_CHARS: usize = 120;
/// Most blocks of minutes bought at once.
pub const MAX_BLOCKS: u32 = 12;
/// The idle player asks for work every 5 seconds (`requests-player.js`); silence this long means
/// it is not running.
const PLAYER_SILENCE_MS: i64 = 20_000;
/// An instant playback the player has not started this long after it was paid for is refunded.
const INSTANT_PICKUP: Duration = Duration::from_secs(30);

/// Why a request or a purchase did not go through; the text is for the viewer.
#[derive(Debug, Error)]
pub enum Refusal {
    /// The streamer has not opened requests.
    #[error("Замовлення відео на цьому каналі зараз закриті.")]
    Closed,
    /// A free site sells no minutes: requests take none.
    #[error("На цьому сайті замовлення безплатні: хвилини купувати не треба.")]
    FreeSite,
    /// Requests are taken during the stream only.
    #[error("Замовлення приймаються лише під час етеру.")]
    NotLive,
    /// Not a YouTube link.
    #[error(
        "Це не схоже на посилання на відео YouTube. Скопіюйте адресу відео з браузера чи кнопки «Поділитися»."
    )]
    BadLink,
    /// The fragment is wrong.
    #[error(transparent)]
    Fragment(#[from] FragmentError),
    /// YouTube does not know the video or does not let other sites show it.
    #[error(
        "YouTube не знайшов це відео або не дозволяє показувати його на інших сайтах. Спробуйте інше."
    )]
    NoVideo,
    /// The queue is full.
    #[error("Черга заповнена. Спробуйте, коли щось дограє.")]
    QueueFull,
    /// The person already has as many requests waiting as allowed.
    #[error("У вас уже {0} замовлень у черзі. Дочекайтеся, поки вони заграють.")]
    TooMany(u32),
    /// Not enough minutes.
    #[error(
        "Не вистачає хвилин: фрагмент триває {needed}, а у вас лишилося {left}. Докупіть хвилини або виберіть коротший фрагмент."
    )]
    NotEnoughTime {
        /// Length of the fragment.
        needed: String,
        /// Minutes left.
        left: String,
    },
    /// The wallet holds less than the price.
    #[error("Не вистачає: хвилини коштують {cost}, а в гаманці {balance}.")]
    NotEnoughMoney {
        /// Price.
        cost: String,
        /// What the wallet holds.
        balance: String,
    },
    /// The number of blocks is wrong.
    #[error("Можна купити від 1 до {MAX_BLOCKS} блоків за раз.")]
    BadBlocks,
    /// The settings are wrong.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// The streamer has not set a price for instant playback, or points are off.
    #[error("Миттєве відтворення на цьому каналі зараз вимкнене.")]
    InstantOff,
    /// The fragment is longer than the streamer allows for instant playback.
    #[error("Миттєве відтворення триває щонайбільше {0}. Виберіть коротший фрагмент.")]
    InstantTooLong(String),
    /// Another instant playback is waiting or playing.
    #[error("Зараз грає інше миттєве відтворення. Спробуйте через {0}.")]
    InstantBusy(String),
    /// The player in OBS does not answer, so nothing would play.
    #[error(
        "Програвач в OBS зараз не відповідає, тож миттєво відтворити не вийде. Бали не списано."
    )]
    PlayerOffline,
    /// Not enough points.
    #[error("Бракує балів: потрібно {need}, у вас {have}.")]
    NotEnoughPoints {
        /// Price, written out.
        need: String,
        /// Balance, written out.
        have: String,
    },
    /// The viewer is banned or muted.
    #[error("{0}")]
    Blocked(String),
    /// Server failure.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for Refusal {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

/// The player's secret, kept encrypted.
#[derive(Serialize, Deserialize)]
struct PlayerKey {
    key: String,
}

impl fmt::Debug for PlayerKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PlayerKey(<hidden>)")
    }
}

/// One request as the queue, the studio and the player see it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Item {
    /// Request id.
    pub id: String,
    /// YouTube video id.
    pub video_id: String,
    /// Title YouTube gave.
    pub title: String,
    /// Channel YouTube gave.
    pub author: String,
    /// From this second.
    pub start_s: i64,
    /// Up to this second.
    pub end_s: i64,
    /// Who ordered it, by name in chat.
    pub person_name: String,
    /// `queued` or `playing`.
    pub state: String,
    /// When it started playing, Unix milliseconds, or 0.
    pub started_at: i64,
    /// Instant playback paid with points: it goes before the queue.
    pub instant: bool,
}

/// Minutes a person has for requests.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub struct TimeLeft {
    /// Left of this month's subscription allowance, seconds.
    pub subscription_s: i64,
    /// Bought minutes, seconds.
    pub bought_s: i64,
}

impl TimeLeft {
    /// Seconds in all.
    #[must_use]
    pub const fn total(self) -> i64 {
        self.subscription_s + self.bought_s
    }
}

/// What YouTube says about a video.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Preview {
    /// Video id.
    pub video_id: String,
    /// Title.
    pub title: String,
    /// Channel.
    pub author: String,
    /// The moment the link starts at, if it says so.
    pub start_hint: Option<i64>,
}

/// The streamer's settings.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<RequestSettings, AppError> {
    let stored: Option<RequestSettings> = app.load_setting(KEY).await?;
    Ok(stored.unwrap_or_default())
}

/// Checks and stores the streamer's settings.
///
/// # Errors
/// Fails on unusable settings or database errors.
pub async fn save_settings(
    app: &App,
    settings: RequestSettings,
) -> Result<RequestSettings, Refusal> {
    let settings = rules::normalize(settings)?;
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::RequestsChanged);
    Ok(settings)
}

/// The player page's secret; made on first use.
///
/// # Errors
/// Fails when the database or the random source fails.
pub async fn player_key(app: &App) -> Result<String, AppError> {
    if let Some(stored) = app.load_secret::<PlayerKey>(PLAYER_KEY.into()).await? {
        return Ok(stored.key);
    }
    rotate_player_key(app).await
}

/// A new secret for the player page; the old address stops working.
///
/// # Errors
/// Fails when the database or the random source fails.
pub async fn rotate_player_key(app: &App) -> Result<String, AppError> {
    let key = random_token()?;
    app.save_secret(PLAYER_KEY.into(), &PlayerKey { key: key.clone() })
        .await?;
    Ok(key)
}

/// Whether `given` is the player's secret.
///
/// # Errors
/// Fails when the database fails.
pub async fn player_allowed(app: &App, given: &str) -> Result<bool, AppError> {
    Ok(!given.is_empty() && secrets_equal(given, &player_key(app).await?))
}

/// Minutes the person has now.
///
/// # Errors
/// Fails when the database fails.
pub async fn time_left(app: &App, person_id: String) -> Result<TimeLeft, AppError> {
    let subscriptions = crate::subscriptions::settings(app).await?;
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            crate::subscriptions::refresh_allowance(db, &subscriptions, &person_id, now)?;
            read_time(db, &person_id, now)
        })
        .await?)
}

fn read_time(db: &rusqlite::Connection, person_id: &str, now: i64) -> rusqlite::Result<TimeLeft> {
    let subscription_s: i64 = db
        .query_row(
            "SELECT request_seconds FROM subscriptions WHERE person_id = ?1 AND expires_at > ?2",
            params![person_id, now],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let bought_s: i64 = db
        .query_row(
            "SELECT seconds FROM request_time WHERE person_id = ?1",
            [person_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    Ok(TimeLeft {
        subscription_s: subscription_s.max(0),
        bought_s: bought_s.max(0),
    })
}

/// Asks YouTube's open oEmbed address about the video: it answers without a key, and refuses
/// videos that do not exist or may not be shown on other sites.
///
/// # Errors
/// Fails when the link is not a YouTube video or YouTube refuses it.
pub async fn preview(app: &App, link: &str) -> Result<Preview, Refusal> {
    let video_id = rules::video_id(link).ok_or(Refusal::BadLink)?;
    let watch = format!("https://www.youtube.com/watch?v={video_id}");
    let response = app
        .http
        .get(&app.endpoints.youtube_oembed)
        .query(&[("url", watch.as_str()), ("format", "json")])
        .send()
        .await
        .map_err(|_| Refusal::NoVideo)?;
    if !response.status().is_success() {
        return Err(Refusal::NoVideo);
    }
    let answer: Value = crate::netguard::read_json(response)
        .await
        .map_err(|_| Refusal::NoVideo)?;
    let text = |field: &str| -> String {
        answer[field]
            .as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_TITLE_CHARS)
            .collect()
    };
    Ok(Preview {
        video_id,
        title: text("title"),
        author: text("author_name"),
        start_hint: rules::link_start(link),
    })
}

/// Orders a fragment of a YouTube video for the person.
///
/// # Errors
/// Fails when requests are closed, the link or the fragment is wrong, the queue is full, or the
/// person lacks minutes.
pub async fn order(
    app: &App,
    viewer: &Viewer,
    link: &str,
    start_s: i64,
    end_s: i64,
) -> Result<Item, Refusal> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Err(Refusal::Closed);
    }
    if settings.only_live && !crate::lifecycle::public_status(app).live {
        return Err(Refusal::NotLive);
    }
    if let Some(reason) = crate::moderation::block_reason(app, &viewer.id).await? {
        return Err(Refusal::Blocked(reason));
    }
    let fragment = rules::fragment(start_s, end_s)?;
    let found = preview(app, link).await?;
    let subscriptions = crate::subscriptions::settings(app).await?;
    // A free site counts no minutes (requirement В-588); the queue limits still apply.
    let free_site = app.site().free_site;
    let now = now_ms();
    let id = format!("rq-{}", random_id().map_err(AppError::from)?);
    let person_id = viewer.id.clone();
    let person_name = viewer.display_name.clone();
    let item = Item {
        id,
        video_id: found.video_id,
        title: found.title,
        author: found.author,
        start_s: fragment.start_s,
        end_s: fragment.end_s,
        person_name,
        state: "queued".into(),
        started_at: 0,
        instant: false,
    };
    let stored = item.clone();
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let waiting: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM media_requests WHERE state IN ('queued', 'playing')",
                [],
                |row| row.get(0),
            )?;
            if waiting >= i64::from(settings.max_queue) {
                return Ok(Err(Refusal::QueueFull));
            }
            let mine: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM media_requests WHERE person_id = ?1 AND state IN ('queued', 'playing')",
                [&person_id],
                |row| row.get(0),
            )?;
            if mine >= i64::from(settings.max_per_person) {
                return Ok(Err(Refusal::TooMany(settings.max_per_person)));
            }
            crate::subscriptions::refresh_allowance(&transaction, &subscriptions, &person_id, now)?;
            let left = read_time(&transaction, &person_id, now)?;
            let charge = if free_site {
                Some(rules::Charge::default())
            } else {
                rules::charge(fragment.seconds(), left.subscription_s, left.bought_s)
            };
            let Some(charge) = charge else {
                return Ok(Err(Refusal::NotEnoughTime {
                    needed: format_time(fragment.seconds()),
                    left: format_time(left.total()),
                }));
            };
            spend(&transaction, &person_id, charge, now)?;
            transaction.execute(
                "INSERT INTO media_requests (id, person_id, person_name, video_id, title, author, start_s, end_s,
                 charged_subscription, charged_bought, state, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'queued', ?11)",
                params![
                    stored.id,
                    person_id,
                    stored.person_name,
                    stored.video_id,
                    stored.title,
                    stored.author,
                    stored.start_s,
                    stored.end_s,
                    charge.subscription,
                    charge.bought,
                    now
                ],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?;
    outcome?;
    app.publish(ServerEvent::RequestsChanged);
    Ok(item)
}

/// A video that came with a donation.
#[derive(Debug, Clone)]
pub struct FromDonation {
    /// The donation's id on the site: one donation orders one video, however often it is sent.
    pub donation_id: String,
    /// The donor, when their wallet code stands in the donation.
    pub person_id: Option<String>,
    /// Name for the queue and the caption, already checked.
    pub person_name: String,
    /// The second to start from.
    pub start_s: i64,
    /// Longest fragment, in seconds; a shorter video simply ends.
    pub seconds: i64,
}

/// The settings when requests are open to this person now.
///
/// # Errors
/// Fails when requests are off or only for a live stream, or the person is blocked.
pub(crate) async fn open_for(
    app: &App,
    person_id: Option<&str>,
) -> Result<RequestSettings, Refusal> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Err(Refusal::Closed);
    }
    if settings.only_live && !crate::lifecycle::public_status(app).live {
        return Err(Refusal::NotLive);
    }
    if let Some(person) = person_id
        && let Some(reason) = crate::moderation::block_reason(app, person).await?
    {
        return Err(Refusal::Blocked(reason));
    }
    Ok(settings)
}

/// Whether the queue has room for one more request of this person.
pub(crate) fn room(
    db: &rusqlite::Connection,
    settings: &RequestSettings,
    person_id: Option<&str>,
) -> rusqlite::Result<Result<(), Refusal>> {
    let (waiting, theirs): (i64, i64) = db.query_row(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE person_id = ?1) FROM media_requests \
         WHERE state IN ('queued', 'playing')",
        [person_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(if waiting >= i64::from(settings.max_queue) {
        Err(Refusal::QueueFull)
    } else if theirs >= i64::from(settings.max_per_person) {
        Err(Refusal::TooMany(settings.max_per_person))
    } else {
        Ok(())
    })
}

/// Puts the video of a donation in the queue, with the checks of [`order`] but without minutes:
/// the donor has paid already. `None` when this donation ordered its video before.
///
/// # Errors
/// Fails when requests are closed, the link is wrong, the queue is full, or the donor is blocked.
pub async fn order_from_donation(
    app: &App,
    link: &str,
    donation: FromDonation,
) -> Result<Option<Item>, Refusal> {
    let id = format!("rq-{}", donation.donation_id);
    let known = id.clone();
    let ordered: bool = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM media_requests WHERE id = ?1)",
                [&known],
                |row| row.get(0),
            )
        })
        .await?;
    if ordered {
        return Ok(None);
    }
    let settings = open_for(app, donation.person_id.as_deref()).await?;
    let fragment = rules::fragment(donation.start_s, donation.start_s + donation.seconds)?;
    let found = preview(app, link).await?;
    let item = Item {
        id,
        video_id: found.video_id,
        title: found.title,
        author: found.author,
        start_s: fragment.start_s,
        end_s: fragment.end_s,
        person_name: donation.person_name,
        state: "queued".into(),
        started_at: 0,
        instant: false,
    };
    let stored = item.clone();
    let person_id = donation.person_id;
    let now = now_ms();
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            if let Err(refusal) = room(&transaction, &settings, person_id.as_deref())? {
                return Ok(Err(refusal));
            }
            let added = transaction.execute(
                "INSERT OR IGNORE INTO media_requests (id, person_id, person_name, video_id, title, author, \
                 start_s, end_s, state, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'queued', ?9)",
                params![
                    stored.id,
                    person_id,
                    stored.person_name,
                    stored.video_id,
                    stored.title,
                    stored.author,
                    stored.start_s,
                    stored.end_s,
                    now
                ],
            )?;
            transaction.commit()?;
            Ok(Ok(added > 0))
        })
        .await?;
    if !outcome? {
        return Ok(None);
    }
    app.publish(ServerEvent::RequestsChanged);
    Ok(Some(item))
}

/// Takes the charged seconds; negative amounts give them back.
fn spend(
    db: &rusqlite::Connection,
    person_id: &str,
    charge: Charge,
    now: i64,
) -> rusqlite::Result<()> {
    if charge.subscription != 0 {
        db.execute(
            "UPDATE subscriptions SET request_seconds = MAX(request_seconds - ?2, 0), updated_at = ?3 WHERE person_id = ?1",
            params![person_id, charge.subscription, now],
        )?;
    }
    if charge.bought != 0 {
        db.execute(
            "INSERT INTO request_time (person_id, seconds, updated_at) VALUES (?1, MAX(-?2, 0), ?3)
             ON CONFLICT(person_id) DO UPDATE SET seconds = MAX(seconds - ?2, 0), updated_at = ?3",
            params![person_id, charge.bought, now],
        )?;
    }
    Ok(())
}

/// Buys `blocks` blocks of minutes with the channel's currency.
///
/// # Errors
/// Fails when requests are closed, the number is wrong or the wallet holds too little.
pub async fn buy_time(app: &App, person_id: String, blocks: u32) -> Result<TimeLeft, Refusal> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Err(Refusal::Closed);
    }
    if app.site().free_site {
        return Err(Refusal::FreeSite);
    }
    if !(1..=MAX_BLOCKS).contains(&blocks) {
        return Err(Refusal::BadBlocks);
    }
    let cost = rules::price(&settings, blocks).ok_or(Refusal::BadBlocks)?;
    let seconds = i64::from(blocks) * i64::from(settings.block_minutes) * 60;
    let currency = wallet::settings(app).await?;
    let subscriptions = crate::subscriptions::settings(app).await?;
    let now = now_ms();
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let change = Change {
                person_id: &person_id,
                amount: -cost,
                kind: "requests",
                reference: "",
                detail: json!({ "minutes": seconds / 60 }),
            };
            if let Err(balance) = wallet::apply(&transaction, &change, now)? {
                return Ok(Err(balance));
            }
            spend(
                &transaction,
                &person_id,
                Charge {
                    subscription: 0,
                    bought: -seconds,
                },
                now,
            )?;
            crate::subscriptions::refresh_allowance(&transaction, &subscriptions, &person_id, now)?;
            let left = read_time(&transaction, &person_id, now)?;
            transaction.commit()?;
            Ok(Ok(left))
        })
        .await?;
    outcome.map_err(|balance| Refusal::NotEnoughMoney {
        cost: currency.amount(cost),
        balance: currency.amount(balance),
    })
}

/// The player in OBS asked for work: it is running.
pub fn player_heard(app: &App) {
    app.request_player_seen.store(now_ms(), Ordering::Relaxed);
}

/// Whether the player in OBS is running: it asked recently, or a request it started is still
/// within its time (a playing player asks only when something changes).
///
/// # Errors
/// Fails when the database fails.
pub async fn player_online(app: &App, now: i64) -> Result<bool, AppError> {
    if now - app.request_player_seen.load(Ordering::Relaxed) < PLAYER_SILENCE_MS {
        return Ok(true);
    }
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT COUNT(*) FROM media_requests WHERE state = 'playing' \
                 AND ?1 - started_at < (end_s - start_s) * 1000 + ?2",
                params![now, GRACE_MS],
                |row| row.get::<_, i64>(0),
            )
        })
        .await?
        > 0)
}

/// Orders instant playback paid with points (В-503): it plays at once, before
/// the queue. The points are taken in the same transaction that records the order.
///
/// # Errors
/// Fails when instant playback is off, the stream is not live, the viewer is blocked, the link or
/// the fragment is wrong, another instant playback runs, the player does not answer, or the viewer
/// lacks points.
pub async fn order_instant(
    app: &Arc<App>,
    viewer: &Viewer,
    link: &str,
    start_s: i64,
    end_s: i64,
) -> Result<Item, Refusal> {
    let settings = settings(app).await?;
    let points = crate::rewards::points_settings_plain(app).await?;
    if settings.instant_price <= 0 || !points.enabled {
        return Err(Refusal::InstantOff);
    }
    if settings.only_live && !crate::lifecycle::public_status(app).live {
        return Err(Refusal::NotLive);
    }
    if let Some(reason) = crate::moderation::block_reason(app, &viewer.id).await? {
        return Err(Refusal::Blocked(reason));
    }
    let fragment = rules::fragment(start_s, end_s)?;
    if fragment.seconds() > settings.instant_max_s {
        return Err(Refusal::InstantTooLong(format_time(settings.instant_max_s)));
    }
    let cost =
        instant_cost(settings.instant_price, fragment.seconds()).ok_or(Refusal::InstantOff)?;
    let now = now_ms();
    if !player_online(app, now).await? {
        return Err(Refusal::PlayerOffline);
    }
    let found = preview(app, link).await?;
    let item = Item {
        id: format!("rq-{}", random_id().map_err(AppError::from)?),
        video_id: found.video_id,
        title: found.title,
        author: found.author,
        start_s: fragment.start_s,
        end_s: fragment.end_s,
        person_name: viewer.display_name.clone(),
        state: "queued".into(),
        started_at: 0,
        instant: true,
    };
    let stored = item.clone();
    let person_id = viewer.id.clone();
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let running: Option<(i64, i64)> = transaction
                .query_row(
                    "SELECT started_at, end_s - start_s FROM media_requests \
                     WHERE instant = 1 AND state IN ('queued', 'playing')",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            if let Some((started_at, length)) = running {
                let ends = if started_at > 0 { started_at } else { now } + length * 1_000;
                return Ok(Err(Refusal::InstantBusy(format_time(
                    ((ends - now) / 1_000).max(1),
                ))));
            }
            let balance: i64 = transaction
                .query_row(
                    "SELECT points FROM people WHERE id = ?1",
                    [&person_id],
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or(0);
            if balance < cost {
                return Ok(Err(Refusal::NotEnoughPoints {
                    need: points.amount(cost),
                    have: points.amount(balance),
                }));
            }
            transaction.execute(
                "UPDATE people SET points = points - ?2 WHERE id = ?1",
                params![person_id, cost],
            )?;
            transaction.execute(
                "INSERT INTO media_requests (id, person_id, person_name, video_id, title, author, start_s, end_s,
                 state, instant, points_paid, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'queued', 1, ?9, ?10)",
                params![
                    stored.id,
                    person_id,
                    stored.person_name,
                    stored.video_id,
                    stored.title,
                    stored.author,
                    stored.start_s,
                    stored.end_s,
                    cost,
                    now
                ],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?;
    outcome?;
    app.publish(ServerEvent::RequestsChanged);
    watch_pickup(app, item.id.clone());
    Ok(item)
}

/// Refunds an instant playback the player did not start in time, for example because OBS was
/// closed right after the order.
fn watch_pickup(app: &Arc<App>, id: String) {
    let app = Arc::clone(app);
    tokio::spawn(async move {
        tokio::time::sleep(INSTANT_PICKUP).await;
        if let Err(error) = drop_waiting_instant(&app, Some(id)).await {
            tracing::error!(%error, "could not refund an instant playback");
        }
    });
}

/// Refunds instant playback still waiting: one by id, or every one (`None`).
async fn drop_waiting_instant(app: &App, id: Option<String>) -> Result<(), AppError> {
    let now = now_ms();
    let dropped = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let waiting: Vec<Item> = {
                let mut statement = transaction.prepare(&format!(
                    "SELECT {ITEM_COLUMNS} FROM media_requests \
                     WHERE instant = 1 AND state = 'queued' AND (?1 IS NULL OR id = ?1)"
                ))?;
                statement
                    .query_map([&id], item_from)?
                    .collect::<rusqlite::Result<_>>()?
            };
            for item in &waiting {
                finish(&transaction, item, 0, "failed", now)?;
            }
            transaction.commit()?;
            Ok(!waiting.is_empty())
        })
        .await?;
    if dropped {
        app.publish(ServerEvent::RequestsChanged);
    }
    Ok(())
}

/// On start: instant playback paid for before the server stopped is refunded, because it was
/// meant to play right then, not at the next broadcast.
///
/// # Errors
/// Fails on database errors.
pub async fn resume(app: &App) -> Result<(), AppError> {
    drop_waiting_instant(app, None).await
}

fn item_from(row: &Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: row.get(0)?,
        video_id: row.get(1)?,
        title: row.get(2)?,
        author: row.get(3)?,
        start_s: row.get(4)?,
        end_s: row.get(5)?,
        person_name: row.get(6)?,
        state: row.get(7)?,
        started_at: row.get(8)?,
        instant: row.get(9)?,
    })
}

const ITEM_COLUMNS: &str =
    "id, video_id, title, author, start_s, end_s, person_name, state, started_at, instant";

/// What is playing and what waits, in order.
///
/// # Errors
/// Fails when the database fails.
pub async fn queue(app: &App) -> Result<Vec<Item>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(&format!(
                "SELECT {ITEM_COLUMNS} FROM media_requests WHERE state IN ('queued', 'playing')
                 ORDER BY state = 'playing' DESC, instant DESC, created_at"
            ))?;
            statement
                .query_map([], item_from)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?)
}

/// What the player should play now: the request already playing, or the next one, which starts
/// now. A request the player stopped reporting about ends on its own.
///
/// # Errors
/// Fails when the database fails.
pub async fn next_for_player(app: &App) -> Result<Option<Item>, AppError> {
    let now = now_ms();
    let (item, changed, resumed) = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let playing: Option<Item> = transaction
                .query_row(
                    &format!(
                        "SELECT {ITEM_COLUMNS} FROM media_requests WHERE state = 'playing'"
                    ),
                    [],
                    item_from,
                )
                .optional()?;
            let mut changed = false;
            if let Some(item) = &playing {
                let length_ms = (item.end_s - item.start_s) * 1_000;
                if now - item.started_at >= length_ms + GRACE_MS {
                    // The player went quiet: count it as played through.
                    finish(&transaction, item, item.end_s - item.start_s, "done", now)?;
                    changed = true;
                } else if !item.instant && instant_waiting(&transaction)? {
                    // Instant playback goes first; this request goes on from here afterwards.
                    pause(&transaction, item, now)?;
                    changed = true;
                } else {
                    return Ok((Some(item.clone()), false, false));
                }
            }
            let next = transaction
                .query_row(
                    &format!(
                        "SELECT {ITEM_COLUMNS}, resumed_s FROM media_requests WHERE state = 'queued' \
                         ORDER BY instant DESC, created_at LIMIT 1"
                    ),
                    [],
                    |row| Ok((item_from(row)?, row.get::<_, i64>(10)?)),
                )
                .optional()?;
            let (next, resumed) = if let Some((mut item, resumed_s)) = next {
                transaction.execute(
                    "UPDATE media_requests SET state = 'playing', started_at = ?2 WHERE id = ?1",
                    params![item.id, now],
                )?;
                item.state = "playing".into();
                item.started_at = now;
                changed = true;
                (Some(item), resumed_s > 0)
            } else {
                (None, false)
            };
            transaction.commit()?;
            Ok((next, changed, resumed))
        })
        .await?;
    if changed {
        app.publish(ServerEvent::RequestsChanged);
    }
    // A request going on after instant playback was announced when it first started.
    if let Some(item) = item
        .as_ref()
        .filter(|item| item.started_at == now && !resumed)
        && settings(app).await?.announce
    {
        let text = format!(
            "{}: {} ({}) — замовлення {}",
            if item.instant {
                "Миттєве відтворення"
            } else {
                "Зараз грає"
            },
            item.title,
            format_time(item.end_s - item.start_s),
            item.person_name
        );
        crate::chat::publish_site_notice(app, &app.site().bot_name, &text, NoticeKind::Other)
            .await?;
    }
    Ok(item)
}

/// Whether instant playback waits for the player.
fn instant_waiting(db: &rusqlite::Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM media_requests WHERE instant = 1 AND state = 'queued')",
        [],
        |row| row.get(0),
    )
}

/// Puts a playing request back at the head of the queue so instant playback can go first. What
/// already played is cut off the fragment and remembered, so it goes on from there and the minutes
/// are counted for the whole request when it ends.
fn pause(db: &rusqlite::Connection, item: &Item, now: i64) -> rusqlite::Result<()> {
    let length = item.end_s - item.start_s;
    let played = ((now - item.started_at) / 1_000).clamp(0, length);
    if played >= length {
        return finish(db, item, length, "done", now);
    }
    db.execute(
        "UPDATE media_requests SET state = 'queued', started_at = 0, start_s = start_s + ?2, \
         resumed_s = resumed_s + ?2 WHERE id = ?1",
        params![item.id, played],
    )?;
    Ok(())
}

/// Ends a request and gives back what was not played: minutes for a request from the queue,
/// points for instant playback. `played_s` counts from the request's current start; a request
/// paused for instant playback already played `resumed_s` before it.
///
/// A request that belongs to nobody on the site keeps no name afterwards: the donor could neither see
/// it nor have it deleted. The row stays, so the same donation orders nothing again.
fn finish(
    db: &rusqlite::Connection,
    item: &Item,
    played_s: i64,
    state: &str,
    now: i64,
) -> rusqlite::Result<()> {
    let (person_id, charged, points_paid, resumed_s): (Option<String>, Charge, i64, i64) = db
        .query_row(
            "SELECT person_id, charged_subscription, charged_bought, points_paid, resumed_s \
         FROM media_requests WHERE id = ?1",
            [&item.id],
            |row| {
                Ok((
                    row.get(0)?,
                    Charge {
                        subscription: row.get(1)?,
                        bought: row.get(2)?,
                    },
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )?;
    let played = if item.instant {
        // Instant playback never pauses, so its fragment is the one paid for.
        let length = item.end_s - item.start_s;
        let back = instant_refund(points_paid, length, played_s);
        if back > 0 {
            db.execute(
                "UPDATE people SET points = points + ?2 WHERE id = ?1",
                params![person_id, back],
            )?;
        }
        played_s.clamp(0, length)
    } else {
        let played = resumed_s.saturating_add(played_s.max(0));
        let back = rules::refund(charged, played);
        if let Some(person_id) = &person_id {
            spend(
                db,
                person_id,
                Charge {
                    subscription: -back.subscription,
                    bought: -back.bought,
                },
                now,
            )?;
        }
        // Nothing was charged for the video of a donation; it is measured by its own length.
        let paid = charged.total();
        let whole = resumed_s.saturating_add(item.end_s - item.start_s);
        played.clamp(0, if paid > 0 { paid } else { whole })
    };
    db.execute(
        "UPDATE media_requests SET state = ?2, played_s = ?3, finished_at = ?4, \
         person_name = CASE WHEN person_id IS NULL THEN '' ELSE person_name END WHERE id = ?1",
        params![item.id, state, played, now],
    )?;
    Ok(())
}

/// How a request ended, as the player or the staff say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Played to the end of the fragment or the video.
    Ended,
    /// YouTube refused to play it: everything comes back.
    Failed,
    /// Staff skipped it while it played: what was not played comes back.
    Skipped,
    /// Staff removed it before it played: everything comes back.
    Removed,
}

/// Ends a request: the player reports `Ended` or `Failed` for the one playing, staff skip or remove.
/// Returns whether such a request was waiting or playing.
///
/// # Errors
/// Fails when the database fails.
pub async fn end(app: &App, id: String, ending: Ending, played_s: i64) -> Result<bool, AppError> {
    let now = now_ms();
    let found = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let item = transaction
                .query_row(
                    &format!(
                        "SELECT {ITEM_COLUMNS} FROM media_requests WHERE id = ?1 AND state IN ('queued', 'playing')"
                    ),
                    [&id],
                    item_from,
                )
                .optional()?;
            let Some(item) = item else {
                return Ok(false);
            };
            // The player speaks only of what it plays; a request paused for instant playback a
            // moment ago is not over.
            if matches!(ending, Ending::Ended | Ending::Failed) && item.state != "playing" {
                return Ok(false);
            }
            let length = item.end_s - item.start_s;
            let (state, played) = match ending {
                Ending::Ended => ("done", played_s.clamp(0, length)),
                Ending::Failed => ("failed", 0),
                Ending::Removed => ("removed", 0),
                Ending::Skipped if item.state == "playing" => {
                    let elapsed = (now - item.started_at) / 1_000;
                    ("skipped", played_s.max(elapsed).clamp(0, length))
                }
                Ending::Skipped => ("removed", 0),
            };
            finish(&transaction, &item, played, state, now)?;
            transaction.commit()?;
            Ok(true)
        })
        .await?;
    if found {
        app.publish(ServerEvent::RequestsChanged);
    }
    Ok(found)
}
