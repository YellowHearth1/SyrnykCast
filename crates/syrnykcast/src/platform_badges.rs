//! Pictures of the Twitch channel's subscriber badge and of Twitch's role badges (streamer,
//! moderator, VIP; В-693), kept by the server so that viewers' browsers load nothing from Twitch
//! (project rule: no CDN, no trackers). They are read through the bridge after it starts, at most
//! once in [`REFRESH_AFTER_MS`], and served from `/api/v1/badges/twitch/{set}/{version}`.

use crate::app::{App, AppError};
use syrnyk_bridge::now_ms;

/// Pictures older than this are read again; channels rarely change their badges.
const REFRESH_AFTER_MS: i64 = 12 * 60 * 60 * 1000;
/// A badge picture is 36×36 pixels; anything much larger is not one.
const MAX_IMAGE_BYTES: usize = 256 * 1024;
/// Versions kept: Twitch has one per month step and tier, far fewer than this.
const MAX_VERSIONS: usize = 100;
const PLATFORM: &str = "twitch";
const SUBSCRIBER: &str = "subscriber";

/// The badge set by name when the server keeps and serves its pictures.
pub fn kept_set(set: &str) -> Option<&'static str> {
    [SUBSCRIBER]
        .into_iter()
        .chain(syrnyk_bridge::twitch::ROLE_BADGE_SETS)
        .find(|kept| *kept == set)
}

/// A kept picture.
pub struct BadgePicture {
    /// `image/png` and the like.
    pub content_type: String,
    /// The picture.
    pub image: Vec<u8>,
}

/// Reads the pictures again when the kept ones are old or missing. Failures only leave the
/// drawn badges in chat, so they are logged and not passed on.
pub async fn refresh(app: &App) {
    if let Err(error) = try_refresh(app).await {
        tracing::warn!(%error, "Twitch badge pictures were not updated");
    }
}

async fn try_refresh(app: &App) -> Result<(), String> {
    let newest: Option<i64> = app
        .db
        .run(|db| {
            // The moderator badge is always in Twitch's list, so a site that kept only subscriber
            // pictures before В-693 reads them all again.
            db.query_row(
                "SELECT MAX(fetched_at) FROM platform_badges WHERE platform = ?1 AND set_id = 'moderator'",
                [PLATFORM],
                |row| row.get(0),
            )
        })
        .await
        .map_err(|error| error.to_string())?;
    if newest.is_some_and(|at| now_ms() - at < REFRESH_AFTER_MS) {
        return Ok(());
    }
    let Some(bridge) = app.current_bridge() else {
        return Ok(());
    };
    let badges = bridge
        .badge_pictures()
        .await
        .map_err(|error| error.to_string())?;
    for badge in badges.into_iter().take(MAX_VERSIONS) {
        if kept_set(&badge.set_id).is_none() {
            continue;
        }
        let Some((content_type, image)) = download(app, &badge.url).await else {
            continue;
        };
        let row = (
            badge.set_id,
            badge.version,
            badge.title,
            content_type,
            image,
            now_ms(),
        );
        app.db
            .run(move |db| {
                db.execute(
                    "INSERT INTO platform_badges (platform, set_id, version, title, content_type, image, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(platform, set_id, version) DO UPDATE SET title = excluded.title,
                     content_type = excluded.content_type, image = excluded.image, fetched_at = excluded.fetched_at",
                    rusqlite::params![PLATFORM, row.0, row.1, row.2, row.3, row.4, row.5],
                )
                .map(|_| ())
            })
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Downloads a picture from Twitch's badge address only, and only a small PNG, GIF or WebP.
async fn download(app: &App, url: &str) -> Option<(String, Vec<u8>)> {
    if !url.starts_with(&app.endpoints.twitch_badges) {
        return None;
    }
    let response = app.http.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .split(';')
        .next()?
        .trim()
        .to_owned();
    if !["image/png", "image/gif", "image/webp"].contains(&content_type.as_str()) {
        return None;
    }
    let image = crate::netguard::read_capped(response, MAX_IMAGE_BYTES)
        .await
        .ok()?;
    Some((content_type, image))
}

/// The kept picture of one version of a badge set.
///
/// # Errors
/// Fails when the database fails.
pub async fn picture(
    app: &App,
    set: &'static str,
    version: String,
) -> Result<Option<BadgePicture>, AppError> {
    let found = app
        .db
        .run(move |db| {
            match db.query_row(
                "SELECT content_type, image FROM platform_badges WHERE platform = ?1 AND set_id = ?2 AND version = ?3",
                [PLATFORM, set, version.as_str()],
                |row| {
                    Ok(BadgePicture {
                        content_type: row.get(0)?,
                        image: row.get(1)?,
                    })
                },
            ) {
                Ok(picture) => Ok(Some(picture)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(error) => Err(error),
            }
        })
        .await?;
    Ok(found)
}
