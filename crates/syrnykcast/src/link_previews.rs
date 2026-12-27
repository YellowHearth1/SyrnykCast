//! Link previews in the site's chat and the «Медіа» list (В-459…В-461).
//!
//! Only the server reads a linked page, through the guarded client, so no viewer's address
//! reaches the linked site and the page's pictures never load from outside (the site's CSP stays
//! as strict as it is). The picture becomes a small copy in the site's own store, after the nudity
//! filter: a doubtful picture is dropped and the preview shows text only. Fetching runs in the
//! background, so a message never waits for a slow site; the preview arrives a moment later.
//! Links are free: nothing a person saves is uploaded, the site keeps only the link and its small
//! preview (people pay only for what they upload).

use crate::app::{App, AppError, ServerEvent};
use crate::images::ImageKind;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use syrnyk_bridge::now_ms;
use syrnyk_core::links::{first_link, page_info};
use tokio::sync::mpsc;
use url::Url;

/// Links waiting for a preview; more are dropped rather than slowing the chat.
pub const QUEUE_SIZE: usize = 64;
/// Most of a page read for its preview tags.
const PAGE_LIMIT: usize = 1024 * 1024;
/// Most of a picture downloaded for a preview.
const IMAGE_LIMIT: usize = 8 * 1024 * 1024;
/// A preview is fetched again after a week.
const FRESH_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// A link that gave nothing is tried again after a day.
const EMPTY_RETRY_MS: i64 = 24 * 60 * 60 * 1000;
/// Links one person may keep in «Медіа».
pub const MAX_MEDIA: i64 = 500;

/// What a link shows under a message.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Preview {
    /// The link.
    pub url: String,
    /// `page` or `image`.
    pub kind: String,
    /// Title.
    pub title: String,
    /// Short description.
    pub description: String,
    /// Site name or host.
    pub site: String,
    /// Small picture in the site's store.
    pub image: Option<String>,
    /// The picture moves.
    pub animated: bool,
}

impl Preview {
    /// Anything worth showing.
    fn is_empty(&self) -> bool {
        self.title.is_empty() && self.image.is_none()
    }
}

/// Asks the worker for the preview of the message's first link, unless it is known already.
pub fn want(app: &App, text: &str) {
    if let Some(url) = first_link(text) {
        // A full queue means the server is busy; such a link simply gets no preview.
        let _ = app.link_queue.try_send(url);
    }
}

fn row_to_preview(row: &rusqlite::Row<'_>) -> rusqlite::Result<(Preview, i64)> {
    Ok((
        Preview {
            url: row.get(0)?,
            kind: row.get(1)?,
            title: row.get(2)?,
            description: row.get(3)?,
            site: row.get(4)?,
            image: row.get(5)?,
            animated: row.get(6)?,
        },
        row.get(7)?,
    ))
}

/// Known previews of these links, empty ones left out.
///
/// # Errors
/// Fails when the database fails.
pub async fn cached(app: &App, urls: Vec<String>) -> Result<HashMap<String, Preview>, AppError> {
    if urls.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT url, kind, title, description, site, image_hash, animated, fetched_at FROM link_previews WHERE url = ?1",
            )?;
            let mut found = HashMap::new();
            for url in urls {
                if let Some((preview, _)) = statement.query_row([&url], row_to_preview).optional()?
                    && !preview.is_empty()
                {
                    found.insert(url, preview);
                }
            }
            Ok(found)
        })
        .await?)
}

/// Fetches previews one by one as links arrive and tells the pages.
pub async fn run_worker(app: Arc<App>, mut jobs: mpsc::Receiver<String>) {
    while let Some(url) = jobs.recv().await {
        match preview_for(&app, &url).await {
            Ok(Some(preview)) => app.publish(ServerEvent::LinkPreview { url, preview }),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "a link preview could not be stored"),
        }
    }
}

/// The preview of a link: from the store while fresh, otherwise read anew.
///
/// # Errors
/// Fails when the database fails.
pub async fn preview_for(app: &App, url: &str) -> Result<Option<Preview>, AppError> {
    let key = url.to_owned();
    let stored = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT url, kind, title, description, site, image_hash, animated, fetched_at FROM link_previews WHERE url = ?1",
                [&key],
                row_to_preview,
            )
            .optional()
        })
        .await?;
    let now = now_ms();
    if let Some((preview, fetched_at)) = stored {
        let fresh = if preview.is_empty() {
            EMPTY_RETRY_MS
        } else {
            FRESH_MS
        };
        if now - fetched_at < fresh {
            return Ok((!preview.is_empty()).then_some(preview));
        }
    }
    let preview = fetch(app, url).await;
    let stored = preview.clone();
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO link_previews (url, kind, title, description, site, image_hash, animated, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    stored.url,
                    stored.kind,
                    stored.title,
                    stored.description,
                    stored.site,
                    stored.image,
                    stored.animated,
                    now
                ],
            )
        })
        .await?;
    Ok((!preview.is_empty()).then_some(preview))
}

/// How long a preview nothing shows is kept.
const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// How often the unused ones are looked for.
const SWEEP: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// Messages looked through in one go.
const SWEEP_BATCH: u32 = 5_000;

/// Removes previews read more than [`KEEP_MS`] ago whose link stands in no message and in nobody's
/// «Медіа». Their pictures go with the store's own clean-up. Returns how many were removed.
///
/// # Errors
/// Fails when the database fails.
pub async fn forget_unused(app: &App, now: i64) -> Result<usize, AppError> {
    let cutoff = now - KEEP_MS;
    let mut unused: HashSet<String> = app
        .db
        .read(move |db| {
            db.prepare(
                "SELECT url FROM link_previews WHERE fetched_at < ?1
                   AND NOT EXISTS (SELECT 1 FROM saved_media s WHERE s.url = link_previews.url)",
            )?
            .query_map([cutoff], |row| row.get(0))?
            .collect()
        })
        .await?;
    let mut after = 0_i64;
    while !unused.is_empty() {
        let rows: Vec<(i64, String)> = app
            .db
            .read(move |db| {
                db.prepare(
                    "SELECT rowid, CASE WHEN instr(text, '://') THEN text ELSE '' END FROM messages
                     WHERE rowid > ?1 ORDER BY rowid LIMIT ?2",
                )?
                .query_map(params![after, SWEEP_BATCH], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?
                .collect()
            })
            .await?;
        for (_, text) in rows.iter().filter(|(_, text)| !text.is_empty()) {
            if let Some(url) = first_link(text) {
                unused.remove(&url);
            }
        }
        match rows.last() {
            Some((last, _)) if rows.len() == SWEEP_BATCH as usize => after = *last,
            _ => break,
        }
    }
    let gone = unused.len();
    let unused: Vec<String> = unused.into_iter().collect();
    for part in unused.chunks(500) {
        let part = part.to_vec();
        app.db
            .run(move |db| {
                let transaction = db.transaction()?;
                for url in &part {
                    // Read again since, it is wanted after all.
                    transaction.execute(
                        "DELETE FROM link_previews WHERE url = ?1 AND fetched_at < ?2",
                        params![url, cutoff],
                    )?;
                }
                transaction.commit()
            })
            .await?;
    }
    Ok(gone)
}

/// Runs [`forget_unused`] once a day.
pub fn spawn_cleanup(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let start = tokio::time::Instant::now() + std::time::Duration::from_secs(20 * 60);
        let mut tick = tokio::time::interval_at(start, SWEEP);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            match forget_unused(&app, now_ms()).await {
                Ok(0) => {}
                Ok(gone) => tracing::info!(gone, "unused link previews were removed"),
                Err(error) => {
                    tracing::warn!(%error, "unused link previews could not be removed");
                }
            }
        }
    })
}

/// Downloads through the guarded client; tests that imitate sites locally skip the guard.
async fn download(app: &App, url: &Url, accept: &str, limit: usize) -> Option<Vec<u8>> {
    if app.endpoints.allow_local_instances {
        let response = app
            .http
            .get(url.clone())
            .header(reqwest::header::ACCEPT, accept)
            .send()
            .await
            .ok()?;
        return crate::netguard::read_limited(response, limit).await.ok();
    }
    app.guarded.fetch(url, accept, limit).await.ok()
}

/// A small picture for the preview, or `None` when it cannot be read or the nudity filter doubts
/// it.
async fn thumbnail(app: &App, bytes: Vec<u8>) -> Option<(String, bool)> {
    match crate::http::nudity_doubt(app, &bytes).await {
        Ok(None) => {}
        _ => return None,
    }
    let (hash, info, _) = crate::http::store_unchecked(app, ImageKind::Preview, "auto", bytes)
        .await
        .ok()?;
    Some((hash, info.animated))
}

/// Whether links from this host may get a preview, and pictures for it may come from `picture`
/// (only the registry of safe sites, so that nothing explicit reaches a live
/// broadcast through chat).
fn safe(app: &App, host: &str, picture: Option<&str>) -> bool {
    if app
        .endpoints
        .extra_safe_hosts
        .iter()
        .any(|known| known == host)
    {
        return picture.is_none_or(|picture| {
            app.endpoints
                .extra_safe_hosts
                .iter()
                .any(|known| known == picture)
        });
    }
    match syrnyk_core::links::safe_site(host) {
        Some(site) => picture.is_none_or(|picture| syrnyk_core::links::safe_picture(site, picture)),
        None => false,
    }
}

/// Reads what the link shows. Never fails: a link that gives nothing gets an empty preview, and
/// so does a link to a site outside the registry of safe sites.
async fn fetch(app: &App, link: &str) -> Preview {
    let mut preview = Preview {
        url: link.to_owned(),
        kind: String::new(),
        title: String::new(),
        description: String::new(),
        site: String::new(),
        image: None,
        animated: false,
    };
    let Ok(url) = Url::parse(link) else {
        return preview;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return preview;
    }
    let host = url.host_str().unwrap_or_default().to_owned();
    if !safe(app, &host, None) {
        // Nothing is read from such a site: not even its title reaches the chat.
        return preview;
    }
    preview.site = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.")
        .to_owned();
    let Some(body) = download(
        app,
        &url,
        "text/html,application/xhtml+xml,image/*;q=0.9",
        IMAGE_LIMIT,
    )
    .await
    else {
        return preview;
    };
    // A link straight to a picture or a GIF shows the picture itself.
    if crate::images::inspect(&body).is_some() {
        if let Some((hash, animated)) = thumbnail(app, body).await {
            preview.kind = "image".into();
            preview.title = url
                .path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_owned))
                .unwrap_or_default();
            preview.image = Some(hash);
            preview.animated = animated;
        }
        return preview;
    }
    let page = String::from_utf8_lossy(&body[..body.len().min(PAGE_LIMIT)]).into_owned();
    let info = page_info(&page);
    preview.kind = "page".into();
    preview.title = info.title;
    preview.description = info.description;
    if !info.site.is_empty() {
        preview.site = info.site;
    }
    if let Some(image) = info.image.and_then(|image| url.join(&image).ok())
        && matches!(image.scheme(), "http" | "https")
        && safe(app, &host, image.host_str())
        && let Some(bytes) = download(app, &image, "image/*", IMAGE_LIMIT).await
        && crate::images::inspect(&bytes).is_some()
        && let Some((hash, animated)) = thumbnail(app, bytes).await
    {
        preview.image = Some(hash);
        preview.animated = animated;
    }
    preview
}

// ---- «Медіа»: links a person keeps to send again --------------------------------------------

/// Why a link cannot be kept; the text is for the person.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// Not a full link.
    #[error("Вставте повне посилання, що починається з https://")]
    Link,
    /// The list is full.
    #[error("У «Медіа» вже {MAX_MEDIA} посилань. Приберіть якесь, щоб додати нове.")]
    Full,
    /// The site is not in the registry of safe sites, so the link would never become a picture.
    #[error(
        "Це посилання не стане картинкою чи GIF: показуємо лише посилання з {0}. Інших сайтів чат не показує, щоб в етер не потрапило непристойне."
    )]
    NotSafe(String),
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// One kept link with its preview, when there is one.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Saved {
    /// The link.
    pub url: String,
    /// What it shows.
    pub preview: Option<Preview>,
}

/// Keeps a link for the person and asks for its preview.
///
/// # Errors
/// Refuses something that is not a full link, or past the limit.
pub async fn save(app: &App, person_id: String, link: &str) -> Result<(), MediaError> {
    let link = link.trim();
    let url = first_link(link)
        .filter(|found| found == link)
        .ok_or(MediaError::Link)?;
    let host = Url::parse(&url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .unwrap_or_default();
    if !safe(app, &host, None) {
        return Err(MediaError::NotSafe(safe_site_names()));
    }
    let now = now_ms();
    let stored = url.clone();
    let full = app
        .db
        .run(move |db| {
            let count: i64 = db.query_row(
                "SELECT COUNT(*) FROM saved_media WHERE person_id = ?1 AND url <> ?2",
                [&person_id, &stored],
                |row| row.get(0),
            )?;
            if count >= MAX_MEDIA {
                return Ok(true);
            }
            db.execute(
                "INSERT OR REPLACE INTO saved_media (person_id, url, saved_at) VALUES (?1, ?2, ?3)",
                params![person_id, stored, now],
            )?;
            Ok(false)
        })
        .await
        .map_err(AppError::from)?;
    if full {
        return Err(MediaError::Full);
    }
    want(app, &url);
    Ok(())
}

/// The registry's site names for people: «GIPHY, Tenor, YouTube, Twitch і GitHub».
#[must_use]
pub fn safe_site_names() -> String {
    let names: Vec<&str> = syrnyk_core::links::SAFE_SITES
        .iter()
        .map(|site| site.name)
        .collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} і {last}", rest.join(", ")),
        Some((last, _)) => (*last).to_owned(),
        None => String::new(),
    }
}

/// The person's kept links, newest first, with the previews known so far.
///
/// # Errors
/// Fails when the database fails.
pub async fn saved(app: &App, person_id: String) -> Result<Vec<Saved>, AppError> {
    let urls: Vec<String> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT url FROM saved_media WHERE person_id = ?1 ORDER BY saved_at DESC",
            )?;
            let rows = statement.query_map([&person_id], |row| row.get(0))?;
            rows.collect()
        })
        .await?;
    let mut previews = cached(app, urls.clone()).await?;
    Ok(urls
        .into_iter()
        .map(|url| Saved {
            preview: previews.remove(&url),
            url,
        })
        .collect())
}

/// Forgets a kept link.
///
/// # Errors
/// Fails when the database fails.
pub async fn forget(app: &App, person_id: String, url: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM saved_media WHERE person_id = ?1 AND url = ?2",
                [person_id, url],
            )
        })
        .await?
        > 0)
}
