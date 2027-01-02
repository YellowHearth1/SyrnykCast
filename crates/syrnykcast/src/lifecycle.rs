//! Follows the media relay and turns state changes into stream records and notifications.
//!
//! A home connection breaks now and then, and OBS reconnects by itself. So when the connection
//! breaks, the broadcast waits for the minutes the streamer chose: if OBS returns, it is the same
//! broadcast, with one record, one «live» notice and the same limits «per stream». When the
//! streamer presses «Stop» in OBS, the broadcast ends at once.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::webhooks::{Job, enqueue};
use serde::Serialize;
use serde_json::json;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_media::{RelayStatus, relay::LayerStatus};
use tokio::time::Instant;

/// How often the record notes that the broadcast is still on.
const SEEN_EVERY: Duration = Duration::from_secs(60);
/// The relay notices within this time that the streamer stopped.
const STOP_REACHES: Duration = Duration::from_secs(10);

/// What the rest of the server knows about the broadcast beyond the relay's own state.
#[derive(Debug, Default)]
pub struct BroadcastState {
    /// When the streamer last ended a broadcast from OBS.
    stopped: Mutex<Option<Instant>>,
    /// Start of the broadcast on now, and whether it waits for OBS.
    now: Mutex<Option<(i64, bool)>>,
    /// Wakes [`run`]: the relay may notice the closed connection first.
    wake: tokio::sync::Notify,
}

impl BroadcastState {
    /// OBS said that the broadcast is over, so nothing waits for it to come back.
    pub fn stopped_by_streamer(&self) {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        self.wake.notify_one();
    }

    /// Something beyond the relay changed what everyone sees of the broadcast (`rehearsal`).
    pub fn look_again(&self) {
        self.wake.notify_one();
    }

    fn take_stopped(&self) -> bool {
        self.stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .is_some_and(|at| at.elapsed() < STOP_REACHES)
    }

    /// The same without taking the note away: for readers, not for [`follow`].
    fn stopped_lately(&self) -> bool {
        self.stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|at| at.elapsed() < STOP_REACHES)
    }

    pub(crate) fn now(&self) -> Option<(i64, bool)> {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, current: Option<&Broadcast>) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) =
            current.map(|broadcast| (broadcast.started_ms, broadcast.lost.is_some()));
    }
}

/// What every visitor may know about the stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicStatus {
    /// Broadcasting now.
    pub live: bool,
    /// The connection with OBS broke and the broadcast waits for it to come back. Together with `live`,
    /// OBS still counts as connected, but nothing comes from it and the picture stands still.
    pub returning: bool,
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
    /// Which start of the server this is ([`RUN`]).
    pub run: &'static str,
}

/// Another at each start of the server. The video of a viewer ends with the server that sent it, but the
/// browser waits six seconds before it believes that. The page hears of the new server sooner, and by this
/// knows that its video came from the old one. It says nothing else, not even when the server started.
pub static RUN: LazyLock<String> = LazyLock::new(|| {
    let mut run = random_id().unwrap_or_default();
    run.truncate(8);
    run
});

/// The bitrate, the frame rate and the number of viewers change by themselves every second, and each
/// change went to everybody on the site: five hundred viewers cost the streamer's connection a
/// megabit or two. Now such numbers alone are told this often at most.
const NUMBERS_EVERY: Duration = Duration::from_secs(5);
/// Fewer frames a second than this bring the streamer advice (`studio-health.js`), which comes and goes
/// at once.
const FEW_FRAMES: u32 = 20;

impl PublicStatus {
    /// The state without the numbers that change by themselves.
    fn steady(&self) -> Self {
        let mut state = self.clone();
        state.viewers = 0;
        // Sound or a picture that came or went is news.
        state.audio_kbps = state.audio_kbps.min(1);
        for layer in &mut state.layers {
            layer.kbps = layer.kbps.min(1);
            layer.fps = layer.fps.div_ceil(FEW_FRAMES).min(2);
            layer.keyframe_s = layer.keyframe_s.min(1);
        }
        state
    }

    /// When to tell this state to everybody who heard `told` at the moment beside it; `None` when there is
    /// nothing new in it.
    fn tell_at(&self, told: Option<&(Self, Instant)>, now: Instant) -> Option<Instant> {
        let Some((last, at)) = told else {
            return Some(now);
        };
        if self == last {
            None
        } else if self.steady() == last.steady() {
            Some(*at + NUMBERS_EVERY)
        } else {
            Some(now)
        }
    }
}

/// Whether a broadcast the relay no longer carries waits for OBS. The relay notices a broken
/// connection a moment before [`run`] notes it, longer on a busy computer: until then the broadcast
/// still counts as waiting if it is going to wait, so nobody hears in between that it is over.
const fn waits_for_obs(now: Option<(i64, bool)>, stopped: bool, wait: Duration) -> bool {
    match now {
        Some((_, true)) => true,
        Some((_, false)) => !stopped && !wait.is_zero(),
        None => false,
    }
}

/// Builds the public status from settings and the relay.
#[must_use]
pub fn public_status(app: &App) -> PublicStatus {
    let site = app.site();
    let relay = app
        .rehearsal
        .for_everyone(app.media.status().borrow().clone());
    let now = app.broadcast.now();
    // After OBS came back the broadcast is as old as it was before the break.
    let started = now.and_then(|(started, _)| u64::try_from(started).ok());
    PublicStatus {
        live: relay.live,
        returning: if relay.live {
            relay.silent
        } else {
            waits_for_obs(now, app.broadcast.stopped_lately(), reconnect_wait(app))
        },
        title: site.stream_title.clone(),
        game: site.game_title.clone(),
        game_url: site.game_url.clone(),
        game_card: app.games.current().map(|game| game.card.badge()),
        viewers: relay.viewers,
        live_since_ms: relay
            .live_since_ms
            .map(|since| started.map_or(since, |started| started.min(since))),
        layers: relay.layers,
        audio_kbps: relay.audio_kbps,
        proxy: app.config.tunnel.provider.public_name(),
        run: RUN.as_str(),
    }
}

/// A broadcast with an open record.
struct Broadcast {
    id: String,
    started_ms: i64,
    peak: usize,
    /// When the record last noted that the broadcast is on.
    seen: Instant,
    /// The connection broke: when, and until when the broadcast waits for OBS.
    lost: Option<(i64, Instant)>,
}

async fn start_record(app: &App, viewers: usize) -> Result<Broadcast, AppError> {
    let id = random_id()?;
    let site = app.site();
    let started_ms = now_ms();
    let row = (
        id.clone(),
        site.stream_title.clone(),
        site.game_title.clone(),
        started_ms,
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO streams (id, title, game, started_at, last_seen_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                row,
            )
            .map(|_| ())
        })
        .await?;
    crate::chapters::note_game(app, true).await;
    crate::recent_streams::remember(app).await;
    Ok(Broadcast {
        id,
        started_ms,
        peak: viewers,
        seen: Instant::now(),
        lost: None,
    })
}

/// Notes that the broadcast is still on.
async fn note_seen(app: &App, broadcast: &Broadcast) -> Result<(), AppError> {
    let row = (
        now_ms(),
        i64::try_from(broadcast.peak).unwrap_or(i64::MAX),
        broadcast.id.clone(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE streams SET last_seen_at = ?1, peak_viewers = ?2 WHERE id = ?3",
                row,
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

async fn finish_record(app: &App, broadcast: &Broadcast, ended_ms: i64) -> Result<(), AppError> {
    let row = (
        ended_ms,
        i64::try_from(broadcast.peak).unwrap_or(i64::MAX),
        broadcast.id.clone(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE streams SET ended_at = ?1, last_seen_at = ?1, peak_viewers = ?2 WHERE id = ?3",
                row,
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

fn announce_end(app: &App, peak: usize) {
    enqueue(
        app,
        Job {
            event: "stream_ended",
            text: format!("{}: трансляцію завершено.", app.site().site_name),
            data: json!({ "peak_viewers": peak }),
        },
    );
}

fn reconnect_wait(app: &App) -> Duration {
    Duration::from_secs(60 * u64::from(app.site().reconnect_minutes))
}

/// Ends the records of broadcasts that a crash or a power cut left open, at the moment they were
/// last seen on. The latest one stays open while OBS may still return to it ([`run`] takes it).
pub async fn close_stale_records(app: &App) -> Result<(), AppError> {
    let now = now_ms();
    let fresh = now - i64::try_from(reconnect_wait(app).as_millis()).unwrap_or(0);
    app.db
        .run(move |db| {
            // Records from before `last_seen_at`: the last chat line is the best that is known.
            db.execute(
                "UPDATE streams SET last_seen_at = MAX(started_at, COALESCE(
                     (SELECT MAX(sent_at) FROM messages WHERE sent_at BETWEEN streams.started_at AND ?1),
                     started_at))
                 WHERE ended_at IS NULL AND last_seen_at IS NULL",
                [now],
            )?;
            db.execute(
                "UPDATE streams SET ended_at = last_seen_at
                 WHERE ended_at IS NULL AND (last_seen_at <= ?1 OR id <> (
                     SELECT id FROM streams WHERE ended_at IS NULL
                     ORDER BY started_at DESC, id DESC LIMIT 1))",
                [fresh],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// The broadcast that was on when the server stopped, if OBS may still return to it.
async fn unfinished(app: &App) -> Result<Option<Broadcast>, AppError> {
    let found: Option<(String, i64, i64, i64)> = app
        .db
        .run(|db| {
            use rusqlite::OptionalExtension;
            db.query_row(
                "SELECT id, started_at, COALESCE(last_seen_at, started_at), peak_viewers FROM streams
                 WHERE ended_at IS NULL ORDER BY started_at DESC, id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
        })
        .await?;
    Ok(found.map(|(id, started_ms, seen_ms, peak)| {
        let gone = Duration::from_millis(u64::try_from(now_ms() - seen_ms).unwrap_or(0));
        Broadcast {
            id,
            started_ms,
            peak: usize::try_from(peak).unwrap_or(0),
            seen: Instant::now(),
            lost: Some((
                seen_ms,
                Instant::now() + reconnect_wait(app).saturating_sub(gone),
            )),
        }
    }))
}

/// Brings the record up to date with the relay's state.
async fn follow(
    app: &Arc<App>,
    snapshot: &RelayStatus,
    current: &mut Option<Broadcast>,
) -> Result<(), AppError> {
    let Some(broadcast) = current else {
        if snapshot.live {
            *current = Some(start_record(app, snapshot.viewers).await?);
            announce_start(app);
            crate::push::spawn_announce_live(app);
        }
        return Ok(());
    };
    if snapshot.live {
        broadcast.lost = None;
        broadcast.peak = broadcast.peak.max(snapshot.viewers);
        if broadcast.seen.elapsed() >= SEEN_EVERY {
            broadcast.seen = Instant::now();
            note_seen(app, broadcast).await?;
        }
        return Ok(());
    }
    let (lost_ms, until) = broadcast
        .lost
        .get_or_insert_with(|| (now_ms(), Instant::now() + reconnect_wait(app)));
    if app.broadcast.take_stopped() {
        *until = Instant::now();
    }
    let (lost_ms, until) = (*lost_ms, *until);
    if Instant::now() < until {
        return Ok(());
    }
    finish_record(app, broadcast, lost_ms).await?;
    announce_end(app, broadcast.peak);
    *current = None;
    Ok(())
}

/// Runs until the relay stops.
pub async fn run(app: Arc<App>) {
    let mut status = app.media.status();
    let mut current = unfinished(&app).await.unwrap_or_else(|error| {
        tracing::error!(%error, "could not read the unfinished stream record");
        None
    });
    let mut told = None;
    loop {
        let snapshot = app
            .rehearsal
            .for_everyone(status.borrow_and_update().clone());
        if let Err(error) = follow(&app, &snapshot, &mut current).await {
            tracing::error!(%error, "could not update the stream record");
        }
        app.broadcast.set(current.as_ref());
        let (state, now) = (public_status(&app), Instant::now());
        let tell_at = state.tell_at(told.as_ref(), now);
        let tell_at = if tell_at.is_some_and(|at| at <= now) {
            app.publish(ServerEvent::Status {
                status: state.clone(),
            });
            told = Some((state, now));
            None
        } else {
            tell_at
        };
        // The relay is quiet while OBS is away, so the end of the wait comes by the clock.
        let wait = current
            .as_ref()
            .and_then(|broadcast| broadcast.lost)
            .map(|(_, until)| until.max(Instant::now() + Duration::from_secs(1)));
        let relay_stopped = tokio::select! {
            changed = status.changed() => changed.is_err(),
            () = app.broadcast.wake.notified() => false,
            () = tokio::time::sleep_until(wait.unwrap_or_else(Instant::now)), if wait.is_some() => false,
            () = tokio::time::sleep_until(tell_at.unwrap_or_else(Instant::now)), if tell_at.is_some() => false,
        };
        if relay_stopped {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_is_told_at_once_and_mere_numbers_now_and_then() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        let state = PublicStatus {
            live: true,
            returning: false,
            title: "Етер".into(),
            game: String::new(),
            game_url: String::new(),
            game_card: None,
            viewers: 3,
            live_since_ms: Some(1),
            layers: vec![LayerStatus {
                rid: String::new(),
                kbps: 2_500,
                width: 1280,
                height: 720,
                fps: 30,
                codec: "h264".into(),
                profile: "baseline".into(),
                keyframe_s: 0,
                b_frames: false,
            }],
            audio_kbps: 96,
            proxy: None,
            run: "",
        };
        assert_eq!(state.tell_at(None, now), Some(now));
        let told = Some((state.clone(), now));
        let when = |change: &dyn Fn(&mut PublicStatus)| {
            let mut next = state.clone();
            change(&mut next);
            next.tell_at(told.as_ref(), later)
        };
        assert_eq!(when(&|_| ()), None);
        let numbers: [&dyn Fn(&mut PublicStatus); 4] = [
            &|state| state.viewers = 4,
            &|state| state.layers[0].kbps = 2_400,
            &|state| state.layers[0].fps = 29,
            &|state| state.audio_kbps = 97,
        ];
        for change in numbers {
            assert_eq!(when(change), Some(now + NUMBERS_EVERY));
        }
        let news: [&dyn Fn(&mut PublicStatus); 8] = [
            &|state| state.layers[0].fps = 12,
            &|state| state.layers[0].kbps = 0,
            &|state| state.live = false,
            &|state| state.returning = true,
            &|state| state.title = "Інший".into(),
            &|state| state.audio_kbps = 0,
            &|state| state.layers[0].height = 1080,
            &|state| state.layers.clear(),
        ];
        for change in news {
            assert_eq!(when(change), Some(later));
        }
    }

    #[test]
    fn a_broken_connection_is_never_taken_for_the_end() {
        let wait = Duration::from_secs(120);
        // The relay has lost OBS and the record does not know it yet.
        assert!(waits_for_obs(Some((1, false)), false, wait));
        assert!(waits_for_obs(Some((1, true)), false, wait));
        // «Stop» in OBS, no wait chosen, and no broadcast at all: it is over.
        assert!(!waits_for_obs(Some((1, false)), true, wait));
        assert!(!waits_for_obs(Some((1, false)), false, Duration::ZERO));
        assert!(!waits_for_obs(None, false, wait));
    }
}
