//! Subscribers' own packs of stickers and emoji (В-450…В-452, В-457,
//! В-458): made by people whose subscription tier includes stickers, shared with other
//! subscribers, added from others to one's own menu. A picture the nudity filter doubts always
//! waits for the owner; everything else appears at once unless the owner asked to see each first.
//! Limits live in `syrnyk-core/src/packs.rs`; the plan is `docs/PACKS.md`.

use crate::app::{App, AppError};
use crate::crypto::random_id;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Sticker;
use syrnyk_core::packs::{
    self as rules, LimitError, LimitsError, PackKind, PackLimits, Usage, check_limits,
    check_new_item, check_new_pack,
};
use syrnyk_core::sticker_access::{Marks, SetKind};

const SETTINGS_KEY: &str = "packs";
/// A picture shown to everybody.
const READY: &str = "ready";
/// A picture waiting for the owner.
const REVIEW: &str = "review";
/// Shared packs listed at once.
const SHARED_LIST: i64 = 100;
/// Pictures of a shared pack shown in its preview.
const PREVIEW: usize = 4;

/// The streamer's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackSettings {
    /// Subscribers may make their own packs: on by default (В-747).
    pub enabled: bool,
    /// Every new picture waits for the owner. Off: pictures appear at once;
    /// a picture the nudity filter doubts waits anyway.
    pub review: bool,
    /// How much one subscriber may hold (В-466).
    pub limits: PackLimits,
}

impl Default for PackSettings {
    /// A subscriber whose tier includes stickers makes their own packs from the start (В-747);
    /// the limits keep one person from filling the disk.
    fn default() -> Self {
        Self {
            enabled: true,
            review: false,
            limits: PackLimits::default(),
        }
    }
}

/// One picture of a pack.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Item {
    /// Name, 2–32 letters, digits or `_`.
    pub name: String,
    /// Picture in the site's store.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
    /// Size, bytes.
    pub bytes: i64,
    /// `ready` or `review`.
    pub state: String,
    /// Why it waits, for the owner.
    pub note: String,
    /// The author's own marks for this picture (В-768, В-769); the pack's marks add to them.
    pub marks: Marks,
}

/// One pack with its pictures.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Pack {
    /// Random id.
    pub id: String,
    /// Name.
    pub name: String,
    /// `stickers` or `emoji`.
    pub kind: String,
    /// Other subscribers see it.
    pub shared: bool,
    /// The author's name on the site.
    pub author: String,
    /// People who added it to their menu.
    pub adds: i64,
    /// Pictures; others see only the ready ones.
    pub items: Vec<Item>,
    /// The author's marks for the whole pack (В-768, В-769).
    pub marks: Marks,
}

/// Why a pack action was refused; the text is for the subscriber.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// Packs are switched off.
    #[error("Власні пакунки на цьому каналі вимкнені.")]
    Off,
    /// The person's tier does not include stickers.
    #[error(
        "Власні пакунки — для передплатників рівня з наліпками. Оформіть підписку у вікні «Підписатися»."
    )]
    NotSubscriber,
    /// A limit.
    #[error(transparent)]
    Limit(#[from] LimitError),
    /// No such pack of theirs, or not shared.
    #[error("Такого пакунка немає.")]
    Unknown,
    /// A wrong name.
    #[error("Назва картинки: 2–32 літери, цифри або _. Назва пакунка не може бути порожньою.")]
    Name,
    /// Adding one's own pack.
    #[error("Це ваш власний пакунок, він і так у вашому меню.")]
    Own,
    /// The name has words the site's word filter stops (В-771).
    #[error("Назва містить слова, які фільтр слів цього сайту не пропускає.")]
    Words,
    /// Moderators banned this picture or pack (В-771).
    #[error("Модератори заборонили цю картинку чи пакунок на цьому сайті.")]
    Banned,
    /// Uploaded and replaced more in a day than the packs may hold twice over.
    #[error("Сьогодні ви вже завантажили забагато картинок. Спробуйте завтра.")]
    Today,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for PackError {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

impl From<crate::crypto::CryptoError> for PackError {
    fn from(error: crate::crypto::CryptoError) -> Self {
        Self::App(error.into())
    }
}

/// The streamer's choices.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<PackSettings, AppError> {
    Ok(app.load_setting(SETTINGS_KEY).await?.unwrap_or_default())
}

/// Turns subscribers' own packs on or off and keeps the other choices: a ready rule set fills
/// this switch (В-774).
///
/// # Errors
/// Fails when the database fails.
pub async fn set_enabled(app: &App, actor: &str, enabled: bool) -> Result<(), AppError> {
    let value = PackSettings {
        enabled,
        ..settings(app).await?
    };
    app.save_setting(SETTINGS_KEY, &value).await?;
    app.audit(
        actor,
        "packs.enabled",
        "",
        if enabled { "on" } else { "off" },
    )
    .await
}

/// Checks and stores the streamer's choices.
///
/// # Errors
/// Returns the streamer's mistake in the limits, or fails when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    value: PackSettings,
) -> Result<Result<PackSettings, LimitsError>, AppError> {
    let limits = match check_limits(value.limits) {
        Ok(limits) => limits,
        Err(error) => return Ok(Err(error)),
    };
    let value = PackSettings { limits, ..value };
    app.save_setting(SETTINGS_KEY, &value).await?;
    app.audit(
        actor,
        "packs.saved",
        "",
        &format!(
            "{}:{}:{}/{}/{}",
            value.enabled, value.review, limits.stickers, limits.emoji, limits.megabytes
        ),
    )
    .await?;
    Ok(Ok(value))
}

/// Whether the person may make and use their own packs now: packs are on and their running tier
/// includes stickers.
///
/// # Errors
/// Fails when the database fails.
pub async fn allowed(app: &App, person_id: &str) -> Result<Result<(), PackError>, AppError> {
    if !settings(app).await?.enabled {
        return Ok(Err(PackError::Off));
    }
    // On a free site whatever a subscription gave is everybody's (requirement В-588).
    if app.site().free_site {
        return Ok(Ok(()));
    }
    let Some(status) = crate::subscriptions::status(app, person_id.to_owned()).await? else {
        return Ok(Err(PackError::NotSubscriber));
    };
    let tiers = crate::subscriptions::settings(app).await?.tiers;
    let includes = tiers
        .get(status.tier.saturating_sub(1))
        .is_some_and(|tier| tier.stickers);
    Ok(if includes {
        Ok(())
    } else {
        Err(PackError::NotSubscriber)
    })
}

fn usage(db: &Connection, person_id: &str) -> rusqlite::Result<Usage> {
    let packs: i64 = db.query_row(
        "SELECT COUNT(*) FROM packs WHERE person_id = ?1",
        [person_id],
        |row| row.get(0),
    )?;
    let (stickers, emoji, bytes): (i64, i64, i64) = db.query_row(
        "SELECT COALESCE(SUM(p.kind = 'stickers'), 0), COALESCE(SUM(p.kind = 'emoji'), 0), COALESCE(SUM(i.bytes), 0)
         FROM pack_items i JOIN packs p ON p.id = i.pack_id WHERE p.person_id = ?1",
        [person_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let count = |value: i64| usize::try_from(value).unwrap_or(usize::MAX);
    Ok(Usage {
        packs: count(packs),
        stickers: count(stickers),
        emoji: count(emoji),
        bytes: u64::try_from(bytes).unwrap_or(0),
    })
}

/// What one person holds, for the window.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct UsageView {
    /// Their packs.
    pub packs: usize,
    /// Stickers in all their packs.
    pub stickers: usize,
    /// Emoji in all their packs.
    pub emoji: usize,
    /// Space their pictures take, bytes.
    pub bytes: u64,
}

impl From<Usage> for UsageView {
    fn from(usage: Usage) -> Self {
        Self {
            packs: usage.packs,
            stickers: usage.stickers,
            emoji: usage.emoji,
            bytes: usage.bytes,
        }
    }
}

fn items(db: &Connection, pack_id: &str, ready_only: bool) -> rusqlite::Result<Vec<Item>> {
    let mut statement = db.prepare(
        "SELECT name, hash, animated, bytes, state, note, free_download, ai_made FROM pack_items
         WHERE pack_id = ?1 AND (?2 = 0 OR state = 'ready') ORDER BY created_at, name",
    )?;
    let rows = statement.query_map(params![pack_id, ready_only], |row| {
        Ok(Item {
            name: row.get(0)?,
            hash: row.get(1)?,
            animated: row.get(2)?,
            bytes: row.get(3)?,
            state: row.get(4)?,
            note: row.get(5)?,
            marks: Marks {
                free_download: row.get(6)?,
                ai_made: row.get(7)?,
            },
        })
    })?;
    rows.collect()
}

/// Packs chosen by a query whose columns are `id, name, kind, shared, author, adds,
/// free_download, ai_made`.
fn packs_from(
    db: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    ready_only: bool,
) -> rusqlite::Result<Vec<Pack>> {
    let mut statement = db.prepare(sql)?;
    let heads: Vec<(String, String, String, bool, String, i64, Marks)> = statement
        .query_map(params, |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                Marks {
                    free_download: row.get(6)?,
                    ai_made: row.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    heads
        .into_iter()
        .map(|(id, name, kind, shared, author, adds, marks)| {
            Ok(Pack {
                items: items(db, &id, ready_only)?,
                id,
                name,
                kind,
                shared,
                author,
                adds,
                marks,
            })
        })
        .collect()
}

const PACK_COLUMNS: &str = "p.id, p.name, p.kind, p.shared, people.display_name,
    (SELECT COUNT(*) FROM pack_library l WHERE l.pack_id = p.id), p.free_download, p.ai_made";

/// The person's own packs (every picture, with its state), the packs they added, and their usage.
///
/// # Errors
/// Fails when the database fails.
pub async fn mine(
    app: &App,
    person_id: String,
) -> Result<(Vec<Pack>, Vec<Pack>, UsageView), AppError> {
    Ok(app
        .db
        .run(move |db| {
            let own = packs_from(
                db,
                &format!("SELECT {PACK_COLUMNS} FROM packs p JOIN people ON people.id = p.person_id WHERE p.person_id = ?1 ORDER BY p.created_at"),
                [&person_id],
                false,
            )?;
            let added = packs_from(
                db,
                &format!("SELECT {PACK_COLUMNS} FROM pack_library l JOIN packs p ON p.id = l.pack_id JOIN people ON people.id = p.person_id
                          WHERE l.person_id = ?1 AND p.shared = 1 ORDER BY l.added_at"),
                [&person_id],
                true,
            )?;
            Ok((own, added, usage(db, &person_id)?.into()))
        })
        .await?)
}

/// Shared packs that have pictures, most added first, each with a short preview.
///
/// # Errors
/// Fails when the database fails.
pub async fn shared(app: &App) -> Result<Vec<Pack>, AppError> {
    let mut packs = app
        .db
        .run(|db| {
            packs_from(
                db,
                &format!("SELECT {PACK_COLUMNS} FROM packs p JOIN people ON people.id = p.person_id WHERE p.shared = 1 AND {}
                          AND EXISTS (SELECT 1 FROM pack_items i WHERE i.pack_id = p.id AND i.state = 'ready')
                          ORDER BY 6 DESC, p.updated_at DESC LIMIT ?1", crate::sticker_bans::PACK_NOT_BANNED),
                [SHARED_LIST],
                true,
            )
        })
        .await?;
    for pack in &mut packs {
        pack.items.truncate(PREVIEW);
    }
    Ok(packs)
}

/// One shared pack with all its shown pictures.
///
/// # Errors
/// Fails when the database fails.
pub async fn shared_pack(app: &App, id: String) -> Result<Option<Pack>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            Ok(packs_from(
                db,
                &format!("SELECT {PACK_COLUMNS} FROM packs p JOIN people ON people.id = p.person_id WHERE p.id = ?1 AND p.shared = 1 AND {}", crate::sticker_bans::PACK_NOT_BANNED),
                [&id],
                true,
            )?
            .pop())
        })
        .await?)
}

/// Refuses a pack or picture name with words the site's filter stops anywhere (В-771): a name is
/// shown to everyone who opens the menu, so even a masked word is not let through.
fn check_words(app: &App, name: &str) -> Result<(), PackError> {
    let verdict = app
        .word_rules()
        .check(name, syrnyk_core::chat::Platform::SyrnykCast);
    if verdict.action == syrnyk_core::filter::WordAction::Allow {
        Ok(())
    } else {
        Err(PackError::Words)
    }
}

/// Makes a pack for the person.
///
/// # Errors
/// Refuses past the limits or with an empty name; fails when the database fails.
pub async fn create(
    app: &App,
    person_id: String,
    name: &str,
    kind: PackKind,
) -> Result<String, PackError> {
    allowed(app, &person_id).await??;
    let name = rules::tidy_pack_name(name).ok_or(PackError::Name)?;
    check_words(app, &name)?;
    let limits = settings(app).await?.limits;
    let id = random_id()?;
    let now = now_ms();
    let made = id.clone();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            if let Err(limit) = check_new_pack(usage(&transaction, &person_id)?, limits) {
                return Ok(Err(limit));
            }
            transaction.execute(
                "INSERT INTO packs (id, person_id, name, kind, shared, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
                params![made, person_id, name, kind.as_str(), now],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await??;
    Ok(id)
}

/// The kind of the person's own pack, or `None` when it is not theirs.
fn own_kind(db: &Connection, person_id: &str, pack_id: &str) -> rusqlite::Result<Option<PackKind>> {
    Ok(db
        .query_row(
            "SELECT kind FROM packs WHERE id = ?1 AND person_id = ?2",
            [pack_id, person_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|kind| PackKind::parse(&kind)))
}

/// The kind of the person's own pack, or `None` when it is not theirs.
///
/// # Errors
/// Fails when the database fails.
pub async fn kind_of_own(
    app: &App,
    person_id: String,
    pack_id: String,
) -> Result<Option<PackKind>, AppError> {
    Ok(app
        .db
        .run(move |db| own_kind(db, &person_id, &pack_id))
        .await?)
}

/// How many packs subscribers made and how much space their pictures take, for the owner.
///
/// # Errors
/// Fails when the database fails.
pub async fn totals(app: &App) -> Result<(i64, i64), AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT (SELECT COUNT(*) FROM packs), (SELECT COALESCE(SUM(bytes), 0) FROM pack_items)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
        })
        .await?)
}

/// Renames a pack or shares it with other subscribers.
///
/// # Errors
/// Refuses another person's pack or an empty name.
pub async fn update(
    app: &App,
    person_id: String,
    pack_id: String,
    name: &str,
    shared: bool,
    marks: Marks,
) -> Result<(), PackError> {
    let name = rules::tidy_pack_name(name).ok_or(PackError::Name)?;
    check_words(app, &name)?;
    let now = now_ms();
    let changed = app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE packs SET name = ?3, shared = ?4, updated_at = ?5, free_download = ?6, ai_made = ?7
                 WHERE id = ?1 AND person_id = ?2",
                params![pack_id, person_id, name, shared, now, marks.free_download, marks.ai_made],
            )
        })
        .await?;
    if changed == 0 {
        return Err(PackError::Unknown);
    }
    Ok(())
}

/// Sets the author's marks on one picture of their own pack (В-768, В-769). Returns `false` when
/// the person has no such picture.
///
/// # Errors
/// Fails when the database fails.
pub async fn mark_item(
    app: &App,
    person_id: String,
    pack_id: String,
    name: String,
    marks: Marks,
) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE pack_items SET free_download = ?4, ai_made = ?5
                 WHERE pack_id = ?1 AND name = ?2 AND pack_id IN (SELECT id FROM packs WHERE person_id = ?3)",
                params![pack_id, name, person_id, marks.free_download, marks.ai_made],
            )
        })
        .await?
        > 0)
}

/// Removes the person's pack. Messages that showed its stickers keep showing them.
///
/// # Errors
/// Fails when the database fails.
pub async fn delete(app: &App, person_id: String, pack_id: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM packs WHERE id = ?1 AND person_id = ?2",
                [pack_id, person_id],
            )
        })
        .await?
        > 0)
}

/// A stored picture to put into a pack.
pub struct NewItem {
    /// Name inside the pack.
    pub name: String,
    /// Picture in the site's store.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
    /// Size, bytes.
    pub bytes: u64,
    /// What the nudity filter doubts, if anything.
    pub doubt: Option<String>,
}

/// Bytes of the picture that a new one under this name would replace.
fn item_bytes(db: &Connection, pack_id: &str, name: &str) -> rusqlite::Result<Option<u64>> {
    let bytes: Option<i64> = db
        .query_row(
            "SELECT bytes FROM pack_items WHERE pack_id = ?1 AND name = ?2",
            [pack_id, name],
            |row| row.get(0),
        )
        .optional()?;
    Ok(bytes.map(|bytes| u64::try_from(bytes).unwrap_or(0)))
}

/// Refuses an upload for which there is no room before the picture is compressed and stored;
/// its size is not known yet, so [`add_item`] checks again.
///
/// # Errors
/// Refuses past the limits.
pub async fn check_room(
    app: &App,
    person_id: String,
    pack_id: String,
    name: String,
    kind: PackKind,
) -> Result<(), PackError> {
    let limits = settings(app).await?.limits;
    let (usage, replacing) = app
        .db
        .run(move |db| Ok((usage(db, &person_id)?, item_bytes(db, &pack_id, &name)?)))
        .await?;
    Ok(check_new_item(usage, limits, kind, 1, replacing)?)
}

/// A day, the time one person's uploads are counted for.
const DAY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// How many times over a person may upload in a day what their packs may hold: enough to change
/// every picture, too little to fill the disk by uploading and deleting.
const DAILY_TIMES: u64 = 2;

/// Bytes each person uploaded into packs since their day began.
pub type UploadedToday = std::sync::Mutex<HashMap<String, (std::time::Instant, u64)>>;

/// Refuses a person who already uploaded their daily amount.
///
/// # Errors
/// Fails when the database fails.
pub async fn check_today(app: &App, person_id: &str) -> Result<(), PackError> {
    let most = settings(app).await?.limits.bytes() * DAILY_TIMES;
    let uploaded = app
        .uploaded_today
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match uploaded.get(person_id) {
        Some((since, bytes)) if since.elapsed() < DAY && *bytes >= most => Err(PackError::Today),
        _ => Ok(()),
    }
}

/// Counts an upload that reached the picture store, also one refused or deleted afterwards.
pub fn count_today(app: &App, person_id: &str, bytes: usize) {
    let mut uploaded = app
        .uploaded_today
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    uploaded.retain(|_, (since, _)| since.elapsed() < DAY);
    let (_, total) = uploaded
        .entry(person_id.to_owned())
        .or_insert_with(|| (std::time::Instant::now(), 0));
    *total = total.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
}

/// Puts a picture into the person's pack, replacing one with the same name. Returns whether it is
/// shown at once (`true`) or waits for the owner.
///
/// # Errors
/// Refuses another person's pack, a wrong name or a broken limit.
pub async fn add_item(
    app: &App,
    person_id: String,
    pack_id: String,
    item: NewItem,
) -> Result<bool, PackError> {
    if !rules::valid_item_name(&item.name) {
        return Err(PackError::Name);
    }
    check_words(app, &item.name)?;
    let PackSettings { review, limits, .. } = settings(app).await?;
    let waits = review || item.doubt.is_some();
    let state = if waits { REVIEW } else { READY };
    let now = now_ms();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            let Some(kind) = own_kind(&transaction, &person_id, &pack_id)? else {
                return Ok(Err(PackError::Unknown));
            };
            // The same file under another name, or a new picture in a banned pack, stays banned.
            if crate::sticker_bans::banned(&transaction, &item.hash, Some(&pack_id))? {
                return Ok(Err(PackError::Banned));
            }
            let replacing = item_bytes(&transaction, &pack_id, &item.name)?;
            if let Err(limit) =
                check_new_item(
                usage(&transaction, &person_id)?,
                limits,
                kind,
                item.bytes,
                replacing,
            )
            {
                return Ok(Err(limit.into()));
            }
            // Deleting the replaced picture lets the clean-up of the picture store know about it.
            transaction.execute(
                "DELETE FROM pack_items WHERE pack_id = ?1 AND name = ?2",
                [&pack_id, &item.name],
            )?;
            transaction.execute(
                "INSERT INTO pack_items (pack_id, name, hash, animated, bytes, state, note, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    pack_id,
                    item.name,
                    item.hash,
                    item.animated,
                    i64::try_from(item.bytes).unwrap_or(i64::MAX),
                    state,
                    item.doubt.unwrap_or_default(),
                    now
                ],
            )?;
            transaction.execute(
                "UPDATE packs SET updated_at = ?2 WHERE id = ?1",
                params![pack_id, now],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await??;
    Ok(!waits)
}

/// Removes a picture from the person's pack.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove_item(
    app: &App,
    person_id: String,
    pack_id: String,
    name: String,
) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM pack_items WHERE pack_id = ?1 AND name = ?2
                 AND pack_id IN (SELECT id FROM packs WHERE person_id = ?3)",
                [pack_id, name, person_id],
            )
        })
        .await?
        > 0)
}

/// Adds another subscriber's shared pack to the person's collection. Anybody signed in may collect
/// packs; using their stickers and emoji in chat takes the right subscription.
///
/// # Errors
/// Refuses one's own pack, an unshared one, past the limit, or when packs are off.
pub async fn add_to_library(
    app: &App,
    person_id: String,
    pack_id: String,
) -> Result<(), PackError> {
    if !settings(app).await?.enabled {
        return Err(PackError::Off);
    }
    let most = settings(app).await?.limits.library;
    let now = now_ms();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            let author: Option<String> = transaction
                .query_row(
                    &format!(
                        "SELECT person_id FROM packs p WHERE p.id = ?1 AND p.shared = 1 AND {}",
                        crate::sticker_bans::PACK_NOT_BANNED
                    ),
                    [&pack_id],
                    |row| row.get(0),
                )
                .optional()?;
            match author {
                None => return Ok(Err(PackError::Unknown)),
                Some(author) if author == person_id => return Ok(Err(PackError::Own)),
                Some(_) => {}
            }
            let added: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM pack_library WHERE person_id = ?1 AND pack_id <> ?2",
                [&person_id, &pack_id],
                |row| row.get(0),
            )?;
            if usize::try_from(added).unwrap_or(usize::MAX) >= most {
                return Ok(Err(LimitError::Library(most).into()));
            }
            transaction.execute(
                "INSERT OR IGNORE INTO pack_library (person_id, pack_id, added_at) VALUES (?1, ?2, ?3)",
                params![person_id, pack_id, now],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?
}

/// Takes a pack out of the person's menu.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove_from_library(
    app: &App,
    person_id: String,
    pack_id: String,
) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM pack_library WHERE person_id = ?1 AND pack_id = ?2",
                [person_id, pack_id],
            )
        })
        .await?
        > 0)
}

/// A ready sticker from the person's own pack or from a shared pack they added.
///
/// # Errors
/// Fails when the database fails.
pub async fn find_sticker(
    app: &App,
    person_id: String,
    pack_id: String,
    name: String,
) -> Result<Option<Sticker>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let found = db
                .query_row(
                    "SELECT i.name, i.hash, i.animated FROM pack_items i JOIN packs p ON p.id = i.pack_id
                 WHERE i.pack_id = ?1 AND i.name = ?2 AND i.state = 'ready' AND p.kind = 'stickers'
                   AND (p.person_id = ?3 OR (p.shared = 1 AND EXISTS
                        (SELECT 1 FROM pack_library l WHERE l.person_id = ?3 AND l.pack_id = p.id)))",
                    [&pack_id, &name, &person_id],
                    |row| {
                        Ok(Sticker {
                            name: row.get(0)?,
                            hash: row.get(1)?,
                            animated: row.get(2)?,
                            pack: Some(pack_id.clone()),
                            banned: false,
                        })
                    },
                )
                .optional()?;
            if found.is_some() {
                mark_used(db, &pack_id)?;
            }
            Ok(found)
        })
        .await?)
}

/// A picture waiting for the owner.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Waiting {
    /// Pack id.
    pub pack_id: String,
    /// Pack name.
    pub pack_name: String,
    /// The author's name.
    pub author: String,
    /// The picture.
    #[serde(flatten)]
    pub item: Item,
}

/// Pictures waiting for the owner, oldest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn waiting(app: &App) -> Result<Vec<Waiting>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT p.id, p.name, people.display_name, i.name, i.hash, i.animated, i.bytes, i.state, i.note,
                        i.free_download, i.ai_made
                 FROM pack_items i JOIN packs p ON p.id = i.pack_id JOIN people ON people.id = p.person_id
                 WHERE i.state = 'review' ORDER BY i.created_at LIMIT 200",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Waiting {
                    pack_id: row.get(0)?,
                    pack_name: row.get(1)?,
                    author: row.get(2)?,
                    item: Item {
                        name: row.get(3)?,
                        hash: row.get(4)?,
                        animated: row.get(5)?,
                        bytes: row.get(6)?,
                        state: row.get(7)?,
                        note: row.get(8)?,
                        marks: Marks {
                            free_download: row.get(9)?,
                            ai_made: row.get(10)?,
                        },
                    },
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// The owner shows a waiting picture or removes it.
///
/// # Errors
/// Fails when the database fails.
pub async fn decide(
    app: &App,
    actor: &str,
    pack_id: String,
    name: String,
    show: bool,
) -> Result<bool, AppError> {
    let target = format!("{pack_id}/{name}");
    let changed = app
        .db
        .run(move |db| {
            if show {
                db.execute(
                    "UPDATE pack_items SET state = 'ready', note = '' WHERE pack_id = ?1 AND name = ?2 AND state = 'review'",
                    [pack_id, name],
                )
            } else {
                db.execute(
                    "DELETE FROM pack_items WHERE pack_id = ?1 AND name = ?2 AND state = 'review'",
                    [pack_id, name],
                )
            }
        })
        .await?;
    if changed > 0 {
        let action = if show { "packs.shown" } else { "packs.removed" };
        app.audit(actor, action, &target, "").await?;
    }
    Ok(changed > 0)
}

/// The owner removes a picture from any pack, also one already shown.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove_any(
    app: &App,
    actor: &str,
    pack_id: String,
    name: String,
) -> Result<bool, AppError> {
    let target = format!("{pack_id}/{name}");
    let removed = app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM pack_items WHERE pack_id = ?1 AND name = ?2",
                [pack_id, name],
            )
        })
        .await?;
    if removed > 0 {
        app.audit(actor, "packs.removed", &target, "").await?;
    }
    Ok(removed > 0)
}

/// A sticker saved from the chat.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Saved {
    /// Name it had in the chat.
    pub name: String,
    /// Picture in the site's store.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
}

/// Saves the sticker of a message the chat showed (В-453), so the person can send it again.
/// Only a sticker that reached the chat can be saved: never a picture still waiting for the owner,
/// a hidden or removed message, or an arbitrary picture of the site.
///
/// # Errors
/// Refuses people without the right subscription, a message without a sticker, or past the limit.
pub async fn save_from_message(
    app: &App,
    person_id: String,
    message_id: String,
) -> Result<Saved, PackError> {
    allowed(app, &person_id).await??;
    let most = settings(app).await?.limits.saved;
    let now = now_ms();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            let sticker: Option<String> = transaction
                .query_row(
                    "SELECT sticker FROM messages WHERE id = ?1 AND deleted_at IS NULL AND hidden = 0",
                    [&message_id],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();
            let Some(sticker) = sticker.and_then(|text| serde_json::from_str::<Sticker>(&text).ok())
            else {
                return Ok(Err(PackError::Unknown));
            };
            let count: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM saved_stickers WHERE person_id = ?1 AND hash <> ?2",
                [&person_id, &sticker.hash],
                |row| row.get(0),
            )?;
            if usize::try_from(count).unwrap_or(usize::MAX) >= most {
                return Ok(Err(LimitError::Saved(most).into()));
            }
            transaction.execute(
                "INSERT OR IGNORE INTO saved_stickers (person_id, hash, name, animated, message_id, saved_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![person_id, sticker.hash, sticker.name, sticker.animated, message_id, now],
            )?;
            transaction.commit()?;
            Ok(Ok(Saved {
                name: sticker.name,
                hash: sticker.hash,
                animated: sticker.animated,
            }))
        })
        .await?
}

/// The person's saved stickers, newest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn saved(app: &App, person_id: String) -> Result<Vec<Saved>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT name, hash, animated FROM saved_stickers WHERE person_id = ?1 ORDER BY saved_at DESC",
            )?;
            let rows = statement.query_map([&person_id], |row| {
                Ok(Saved {
                    name: row.get(0)?,
                    hash: row.get(1)?,
                    animated: row.get(2)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// One saved sticker of the person, ready to send.
///
/// # Errors
/// Fails when the database fails.
pub async fn find_saved(
    app: &App,
    person_id: String,
    hash: String,
) -> Result<Option<Sticker>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT name, hash, animated FROM saved_stickers WHERE person_id = ?1 AND hash = ?2",
                [&person_id, &hash],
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

/// Forgets a saved sticker.
///
/// # Errors
/// Fails when the database fails.
pub async fn unsave(app: &App, person_id: String, hash: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM saved_stickers WHERE person_id = ?1 AND hash = ?2",
                [person_id, hash],
            )
        })
        .await?
        > 0)
}

/// Most emoji of one's own packs, and of the channel while they are kept for subscribers, one
/// message carries.
const MAX_OWN_EMOTES: usize = 20;

/// An emoji a message carries: from the author's own packs, or of the channel while the channel's
/// emoji are kept for subscribers (В-745).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OwnEmote {
    /// Name written between colons.
    pub name: String,
    /// Picture in the site's store.
    pub hash: String,
    /// The picture moves.
    #[serde(default)]
    pub animated: bool,
}

/// The `:name:` words of a message, without repeats, in order. A colon that does not close a
/// valid name may open the next one, so «о 10:30 :kotyk:» still finds `kotyk`.
fn emote_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find(':') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(':') else {
            break;
        };
        let candidate = &after[..close];
        if rules::valid_item_name(candidate) {
            if !names.iter().any(|name| name == candidate) {
                names.push(candidate.to_owned());
            }
            rest = &after[close + 1..];
        } else {
            rest = &after[close..];
        }
    }
    names
}

/// The emoji a message carries with it. While the channel's emoji are kept for subscribers,
/// those the author may use come first, so the pages draw them for this message alone (В-745).
/// Then the author's own emoji: from their packs first, then from shared packs they added; none
/// for people without the right subscription or when packs are off. The channel's names win, as
/// on the pages.
///
/// # Errors
/// Fails when the database fails.
pub async fn own_emotes(app: &App, person_id: &str, text: &str) -> Result<Vec<OwnEmote>, AppError> {
    let mut names = emote_names(text);
    names.truncate(MAX_OWN_EMOTES);
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let channel_emotes = crate::sticker_access::emoji_kept_for_subscribers(app).await?
        && crate::sticker_access::subscribed(app, person_id, SetKind::Emoji).await?;
    let packs = allowed(app, person_id).await?.is_ok();
    if !channel_emotes && !packs {
        return Ok(Vec::new());
    }
    let person = person_id.to_owned();
    Ok(app
        .db
        .run(move |db| {
            let mut found = Vec::new();
            let mut channel = db.prepare("SELECT hash, animated FROM emotes WHERE name = ?1")?;
            let mut rest = Vec::new();
            for name in names {
                match channel
                    .query_row([&name], |row| Ok((row.get(0)?, row.get(1)?)))
                    .optional()?
                {
                    Some((hash, animated)) if channel_emotes => found.push(OwnEmote {
                        name,
                        hash,
                        animated,
                    }),
                    // A channel name is never drawn with a personal picture.
                    Some(_) => {}
                    None if packs => rest.push(name),
                    None => {}
                }
            }
            let mut statement = db.prepare(
                "SELECT i.hash, i.animated, p.id FROM pack_items i JOIN packs p ON p.id = i.pack_id
                 WHERE i.name = ?1 AND i.state = 'ready' AND p.kind = 'emoji'
                   AND (p.person_id = ?2 OR (p.shared = 1 AND EXISTS
                        (SELECT 1 FROM pack_library l WHERE l.person_id = ?2 AND l.pack_id = p.id)))
                 ORDER BY p.person_id = ?2 DESC, p.created_at LIMIT 1",
            )?;
            let mut used = Vec::new();
            for name in rest {
                if let Some((hash, animated, pack)) = statement
                    .query_row(params![name, person], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?))
                    })
                    .optional()?
                {
                    used.push(pack);
                    found.push(OwnEmote {
                        name,
                        hash,
                        animated,
                    });
                }
            }
            drop(statement);
            used.sort();
            used.dedup();
            for pack in used {
                mark_used(db, &pack)?;
            }
            Ok(found)
        })
        .await?)
}

/// Notes that a picture of `pack` was just sent (В-469).
fn mark_used(db: &rusqlite::Connection, pack: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE packs SET used_at = ?1 WHERE id = ?2",
        params![now_ms(), pack],
    )?;
    Ok(())
}

/// A year, milliseconds: how long a pack waits unused before it goes (В-469).
pub const UNUSED_FOR_MS: i64 = 365 * 24 * 60 * 60 * 1000;
/// How often unused packs are looked for.
const UNUSED_SWEEP: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// Removes the packs that nobody sent a picture from for a year while their author had no
/// subscription for a year either (В-469). Messages that showed their pictures keep showing them,
/// as when the author deletes a pack. Returns how many went.
fn forget_unused(db: &rusqlite::Connection, now: i64) -> rusqlite::Result<usize> {
    let since = now - UNUSED_FOR_MS;
    db.execute(
        "DELETE FROM packs WHERE used_at < ?1 AND updated_at < ?1
           AND NOT EXISTS (SELECT 1 FROM subscriptions s
                           WHERE s.person_id = packs.person_id AND s.expires_at >= ?1)",
        params![since],
    )
}

/// Looks for unused packs every few hours (В-469); whatever runs out while the site is off goes
/// on the next look.
pub fn spawn_cleanup(app: std::sync::Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(UNUSED_SWEEP);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let now = now_ms();
            match app.db.run(move |db| forget_unused(db, now)).await {
                Ok(0) => {}
                Ok(gone) => {
                    if let Err(error) = app
                        .audit("system", "packs_unused_removed", "", &gone.to_string())
                        .await
                    {
                        tracing::warn!(%error, "the removal of unused packs was not logged");
                    }
                }
                Err(error) => tracing::error!(%error, "unused packs could not be removed"),
            }
        }
    })
}

/// The pictures of a pack as a ZIP archive for one's own use elsewhere
/// (В-530): only a shared pack or one's own, only pictures already shown in chat. Pictures are
/// protected from downloading (В-767): the author gets the whole pack, anybody else only the
/// pictures the author marked «Вільне до завантаження» (В-768). Returns the pack's name and the
/// archive, or `None` when the pack is unknown, not shared, or has no picture this person may take.
///
/// # Errors
/// Fails when the database fails.
pub async fn archive(
    app: &App,
    person_id: String,
    pack_id: String,
) -> Result<Option<(String, Vec<u8>)>, AppError> {
    let found = app
        .db
        .run(move |db| {
            let name: Option<String> = db
                .query_row(
                    "SELECT name FROM packs WHERE id = ?1 AND (shared = 1 OR person_id = ?2)",
                    [&pack_id, &person_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(name) = name else {
                return Ok(None);
            };
            let mut statement = db.prepare(
                "SELECT i.name, a.mime, a.data FROM pack_items i JOIN avatars a ON a.hash = i.hash
                 JOIN packs p ON p.id = i.pack_id
                 WHERE i.pack_id = ?1 AND i.state = 'ready'
                   AND (p.person_id = ?2 OR p.free_download = 1 OR i.free_download = 1)
                 ORDER BY lower(i.name)",
            )?;
            let files = statement
                .query_map([&pack_id, &person_id], |row| {
                    let item: String = row.get(0)?;
                    let mime: String = row.get(1)?;
                    let extension = match mime.as_str() {
                        "image/gif" => "gif",
                        "image/png" => "png",
                        "image/jpeg" => "jpg",
                        _ => "webp",
                    };
                    Ok((format!("{item}.{extension}"), row.get::<_, Vec<u8>>(2)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if files.is_empty() {
                return Ok(None);
            }
            Ok(Some((name, files)))
        })
        .await?;
    Ok(found.map(|(name, files)| (name, syrnyk_core::zip::stored(&files))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_goes_only_after_a_year_unused_and_a_year_without_its_authors_subscription() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE packs (id TEXT PRIMARY KEY, person_id TEXT, updated_at INTEGER, used_at INTEGER);
             CREATE TABLE subscriptions (person_id TEXT PRIMARY KEY, expires_at INTEGER);",
        )
        .unwrap();
        let now = 10 * UNUSED_FOR_MS;
        let old = now - UNUSED_FOR_MS - 1;
        let recent = now - UNUSED_FOR_MS / 2;
        for (id, person, updated, used) in [
            ("forgotten", "a", old, old),
            ("sent-lately", "a", old, recent),
            ("changed-lately", "a", recent, old),
            ("author-subscribed", "b", old, old),
            ("author-left-lately", "c", old, old),
        ] {
            db.execute(
                "INSERT INTO packs VALUES (?1, ?2, ?3, ?4)",
                params![id, person, updated, used],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO subscriptions VALUES ('a', ?1), ('b', ?2), ('c', ?3)",
            params![old, now + 1, recent],
        )
        .unwrap();
        assert_eq!(forget_unused(&db, now).unwrap(), 1);
        let left: Vec<String> = db
            .prepare("SELECT id FROM packs ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            left,
            [
                "author-left-lately",
                "author-subscribed",
                "changed-lately",
                "sent-lately"
            ]
        );
    }

    #[test]
    fn emoji_names_are_read_between_colons() {
        assert_eq!(
            emote_names("привіт :kotyk: і :сирник: ще :kotyk: та :x: о 10:30 :kit_2:"),
            vec!["kotyk".to_owned(), "сирник".to_owned(), "kit_2".to_owned()]
        );
        assert!(emote_names("без емоджі").is_empty());
        assert_eq!(emote_names("::kit_2::"), vec!["kit_2".to_owned()]);
    }
}

/// A shared pack under a chat message that links to it, as Signal shows one (В-463): enough to
/// recognise it and add it with one press.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PackCard {
    /// The pack's id, for «Додати».
    pub id: String,
    /// Name.
    pub name: String,
    /// `stickers` or `emoji`.
    pub kind: String,
    /// The author's name on the site.
    pub author: String,
    /// The first few pictures.
    pub items: Vec<CardItem>,
    /// Pictures in all.
    pub count: usize,
}

/// One picture on a pack card.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CardItem {
    /// Name.
    pub name: String,
    /// Picture in the site's store.
    pub hash: String,
}

/// The pack a link points to, when it is this site's own link to a pack: `https://site/?pack=<id>`.
/// Anything else, such as another site or a page with more in its address, is an ordinary link.
#[must_use]
pub fn linked_pack(link: &str, base: &url::Url) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    if url.origin() != base.origin() || !matches!(url.path(), "" | "/") || url.fragment().is_some()
    {
        return None;
    }
    let mut pairs = url.query_pairs();
    let (key, value) = pairs.next()?;
    let id = value.into_owned();
    let usable = key == "pack"
        && pairs.next().is_none()
        && id.len() == 32
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    usable.then_some(id)
}

/// Cards of the shared packs among these ids; none while packs are switched off.
///
/// # Errors
/// Fails when the database fails.
pub async fn cards(
    app: &App,
    ids: Vec<String>,
) -> Result<std::collections::HashMap<String, PackCard>, AppError> {
    let mut found = std::collections::HashMap::new();
    if ids.is_empty() || !settings(app).await?.enabled {
        return Ok(found);
    }
    for id in ids {
        if found.contains_key(&id) {
            continue;
        }
        let Some(pack) = shared_pack(app, id.clone()).await? else {
            continue;
        };
        if pack.items.is_empty() {
            continue;
        }
        let card = PackCard {
            count: pack.items.len(),
            items: pack
                .items
                .into_iter()
                .take(PREVIEW)
                .map(|item| CardItem {
                    name: item.name,
                    hash: item.hash,
                })
                .collect(),
            id: pack.id,
            name: pack.name,
            kind: pack.kind,
            author: pack.author,
        };
        found.insert(id, card);
    }
    Ok(found)
}

#[cfg(test)]
mod link_tests {
    use super::linked_pack;

    #[test]
    fn only_this_sites_own_pack_links_are_cards() {
        let base = url::Url::parse("https://stream.example.ua/").unwrap();
        let id = "0123456789abcdef0123456789abcdef";
        let ok = |link: &str| linked_pack(link, &base);
        assert_eq!(
            ok(&format!("https://stream.example.ua/?pack={id}")).as_deref(),
            Some(id)
        );
        assert_eq!(
            ok(&format!("https://STREAM.example.ua?pack={id}")).as_deref(),
            Some(id)
        );
        for other in [
            format!("https://evil.example/?pack={id}"),
            format!("http://stream.example.ua/?pack={id}"),
            format!("https://stream.example.ua:8443/?pack={id}"),
            format!("https://stream.example.ua/chat?pack={id}"),
            format!("https://stream.example.ua/?pack={id}&x=1"),
            format!("https://stream.example.ua/?pack={id}#top"),
            format!("https://stream.example.ua/?pack={}", id.to_uppercase()),
            "https://stream.example.ua/?pack=../../etc".to_owned(),
            "https://stream.example.ua/".to_owned(),
            "not a link".to_owned(),
        ] {
            assert_eq!(ok(&other), None, "{other}");
        }
    }
}
