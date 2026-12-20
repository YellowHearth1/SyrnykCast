//! Follows the media relay and turns state changes into stream records and notifications.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::webhooks::{Job, enqueue};
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;
use syrnyk_bridge::now_ms;
use syrnyk_media::{RelayStatus, relay::LayerStatus};

/// What every visitor may know about the stream.
#[derive(Debug, Clone, Serialize)]
pub struct PublicStatus {
    /// Broadcasting now.
    pub live: bool,
    /// Title.
    pub title: String,
    /// Game or category.
    pub game: String,
    /// Link for the game.
    pub game_url: String,
    /// Summary of the game's card; the card itself is loaded when someone opens it.
    pub game_card: Option<crate::games::card::GameBadge>,
    /// Viewers connected.
    pub viewers: usize,
    /// Start time.
    pub live_since_ms: Option<u64>,
    /// Available qualities.
    pub layers: Vec<LayerStatus>,
    /// Bitrate of the sound, the same for every quality.
    pub audio_kbps: u32,
    /// The intermediary the site runs behind, such as `cloudflare` (В-738, В-739). Viewers see a
    /// note about it, and other sites and apps learn that what they send here passes through it.
    pub proxy: Option<&'static str>,
}

/// Builds the public status from settings and the relay.
#[must_use]
pub fn public_status(app: &App) -> PublicStatus {
    let site = app.site();
    let relay: RelayStatus = app.media.status().borrow().clone();
    PublicStatus {
        live: relay.live,
        title: site.stream_title.clone(),
        game: site.game_title.clone(),
        game_url: site.game_url.clone(),
        game_card: app.games.current().map(|game| game.card.badge()),
        viewers: relay.viewers,
        live_since_ms: relay.live_since_ms,
        layers: relay.layers,
        audio_kbps: relay.audio_kbps,
        proxy: app.config.tunnel.provider.public_name(),
    }
}

async fn start_record(app: &App) -> Result<String, AppError> {
    let id = random_id()?;
    let site = app.site();
    let row = (
        id.clone(),
        site.stream_title.clone(),
        site.game_title.clone(),
        now_ms(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO streams (id, title, game, started_at) VALUES (?1, ?2, ?3, ?4)",
                row,
            )
            .map(|_| ())
        })
        .await?;
    Ok(id)
}

async fn finish_record(app: &App, id: String, peak: usize) -> Result<(), AppError> {
    let peak = i64::try_from(peak).unwrap_or(i64::MAX);
    let ended = now_ms();
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE streams SET ended_at = ?1, peak_viewers = ?2 WHERE id = ?3",
                (ended, peak, id),
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

fn announce_start(app: &App) {
    let site = app.site();
    let link = app.config.absolute("/");
    let game = if site.game_title.is_empty() {
        String::new()
    } else {
        format!(" Гра: {}.", site.game_title)
    };
    enqueue(
        app,
        Job {
            event: "stream_started",
            text: format!(
                "{} в етері: {}.{game} {link}",
                site.site_name, site.stream_title
            ),
            data: json!({ "title": site.stream_title, "game": site.game_title, "url": link }),
        },
    );
}

/// Marks broadcasts left open by a crash as finished.
pub async fn close_stale_records(app: &App) -> Result<(), AppError> {
    let now = now_ms();
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE streams SET ended_at = ?1 WHERE ended_at IS NULL",
                [now],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Runs until the relay stops.
pub async fn run(app: Arc<App>) {
    let mut status = app.media.status();
    let mut current: Option<String> = None;
    let mut peak = 0;
    loop {
        let snapshot = status.borrow_and_update().clone();
        peak = peak.max(snapshot.viewers);
        let result = match (snapshot.live, current.take()) {
            (true, None) => match start_record(&app).await {
                Ok(id) => {
                    current = Some(id);
                    peak = snapshot.viewers;
                    announce_start(&app);
                    crate::push::spawn_announce_live(&app);
                    Ok(())
                }
                Err(error) => Err(error),
            },
            (true, Some(id)) => {
                current = Some(id);
                Ok(())
            }
            (false, Some(id)) => {
                let site = app.site();
                enqueue(
                    &app,
                    Job {
                        event: "stream_ended",
                        text: format!("{}: трансляцію завершено.", site.site_name),
                        data: json!({ "peak_viewers": peak }),
                    },
                );
                finish_record(&app, id, peak).await
            }
            (false, None) => Ok(()),
        };
        if let Err(error) = result {
            tracing::error!(%error, "could not update the stream record");
        }
        app.publish(ServerEvent::Status {
            status: public_status(&app),
        });
        if status.changed().await.is_err() {
            return;
        }
    }
}
