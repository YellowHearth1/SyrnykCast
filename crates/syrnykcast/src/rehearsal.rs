//! «Пробний етер»: a broadcast only the streamer and the editors see.
//!
//! Before going live the streamer wants to see what the site gets from OBS: the qualities, the
//! frames, the sound. Until now the only way was to go live, with notices to every follower. While
//! a rehearsal is on, everyone else sees a site without a broadcast: no picture, no notices, no
//! record of a stream, no recording, no clips and nothing sent on to other platforms. Then one
//! press opens the same broadcast to everyone, and all of that begins at that moment.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_media::RelayStatus;

const KEY: &str = "rehearsal";
/// A rehearsal nobody ended would hide the next real broadcast, so without OBS for this long it
/// ends by itself.
pub const FORGOTTEN_MS: i64 = 12 * 60 * 60 * 1000;
const TICK: Duration = Duration::from_secs(60);

/// Whether a rehearsal is on, and what is known of it.
#[derive(Debug, Default)]
pub struct Rehearsal {
    on: AtomicBool,
    /// When it was switched on, or OBS was last on in it, Unix milliseconds.
    seen_ms: AtomicI64,
    /// OBS came to a rehearsal at least once on this site.
    saw_obs: AtomicBool,
    /// When the last rehearsal ended, Unix milliseconds.
    ended_ms: AtomicI64,
    /// One change at a time.
    turn: tokio::sync::Mutex<()>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    on: bool,
    seen_ms: i64,
    #[serde(default)]
    saw_obs: bool,
}

/// Why a rehearsal did not begin.
#[derive(Debug, thiserror::Error)]
pub enum RehearsalError {
    /// Viewers already watch.
    #[error("Етер уже йде. Зупиніть трансляцію в OBS, а тоді вмикайте пробний.")]
    OnAir,
    /// The database or a worker failed.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl Rehearsal {
    /// Only the streamer and the editors see what comes from OBS.
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    /// Whether OBS ever came to a rehearsal here.
    #[must_use]
    pub fn saw_obs(&self) -> bool {
        self.saw_obs.load(Ordering::Relaxed)
    }

    /// When the rehearsal ends by itself if OBS does not come, Unix milliseconds.
    #[must_use]
    pub fn off_at_ms(&self) -> i64 {
        self.seen_ms.load(Ordering::Relaxed) + FORGOTTEN_MS
    }

    /// What everyone may know of the relay: nothing during a rehearsal, and after it the broadcast
    /// counts from the moment it was opened, not from when OBS came.
    #[must_use]
    pub fn for_everyone(&self, mut relay: RelayStatus) -> RelayStatus {
        if self.is_on() {
            return RelayStatus::default();
        }
        let ended = u64::try_from(self.ended_ms.load(Ordering::SeqCst)).unwrap_or(0);
        relay.live_since_ms = relay.live_since_ms.map(|since| since.max(ended));
        relay
    }

    fn stored(&self, on: bool) -> Stored {
        Stored {
            on,
            seen_ms: self.seen_ms.load(Ordering::Relaxed),
            saw_obs: self.saw_obs(),
        }
    }
}

/// Reads what the site was doing when the server stopped; a forgotten rehearsal ends here.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<(), AppError> {
    let stored: Stored = app.load_setting(KEY).await?.unwrap_or_default();
    let state = &app.rehearsal;
    state.seen_ms.store(stored.seen_ms, Ordering::Relaxed);
    state.saw_obs.store(stored.saw_obs, Ordering::Relaxed);
    let on = stored.on && now_ms() < state.off_at_ms();
    state.on.store(on, Ordering::SeqCst);
    if on != stored.on {
        app.save_setting(KEY, &state.stored(on)).await?;
    }
    Ok(())
}

/// Starts or ends a rehearsal. Ended while OBS is on, the broadcast opens to everyone.
///
/// # Errors
/// Fails when viewers already watch, or when the database or a worker fails.
pub async fn switch(app: &Arc<App>, on: bool) -> Result<(), RehearsalError> {
    let _turn = app.rehearsal.turn.lock().await;
    if app.rehearsal.is_on() == on {
        return Ok(());
    }
    if on { begin(app).await } else { end(app).await }
}

async fn begin(app: &Arc<App>) -> Result<(), RehearsalError> {
    let state = &app.rehearsal;
    // First the door closes, then comes the look at who is inside: a broadcast that starts in
    // this very moment is either seen here or already hidden.
    state.on.store(true, Ordering::SeqCst);
    if app.media.status().borrow().live || app.broadcast.now().is_some() {
        state.on.store(false, Ordering::SeqCst);
        return Err(RehearsalError::OnAir);
    }
    state.seen_ms.store(now_ms(), Ordering::Relaxed);
    let begun = async {
        crate::restreaming::apply(app).await?;
        crate::recordings::apply(app).await?;
        app.save_setting(KEY, &state.stored(true)).await
    };
    if let Err(error) = begun.await {
        state.on.store(false, Ordering::SeqCst);
        start_workers(app).await;
        return Err(error.into());
    }
    // A player that waited for the broadcast would get its picture.
    app.media.close_viewers();
    app.broadcast.look_again();
    Ok(())
}

async fn end(app: &Arc<App>) -> Result<(), RehearsalError> {
    let state = &app.rehearsal;
    app.save_setting(KEY, &state.stored(false)).await?;
    state.ended_ms.store(now_ms(), Ordering::SeqCst);
    state.on.store(false, Ordering::SeqCst);
    start_workers(app).await;
    app.broadcast.look_again();
    Ok(())
}

/// The recorder and the forwarders as the settings ask. The broadcast does not depend on them, so
/// a failure is only noted, as at the start of the server.
async fn start_workers(app: &Arc<App>) {
    if let Err(error) = crate::recordings::apply(app).await {
        tracing::warn!(%error, "recording of broadcasts did not start after the rehearsal");
    }
    if let Err(error) = crate::restreaming::apply(app).await {
        tracing::warn!(%error, "forwarding to other platforms did not start after the rehearsal");
    }
}

/// Notes that OBS is on, and ends a rehearsal everybody forgot.
async fn look(app: &Arc<App>) -> Result<(), RehearsalError> {
    let state = &app.rehearsal;
    let turn = state.turn.lock().await;
    if !state.is_on() {
        return Ok(());
    }
    if app.media.status().borrow().live {
        state.seen_ms.store(now_ms(), Ordering::Relaxed);
        state.saw_obs.store(true, Ordering::Relaxed);
        return Ok(app.save_setting(KEY, &state.stored(true)).await?);
    }
    let forgotten = now_ms() >= state.off_at_ms();
    drop(turn);
    if forgotten {
        tracing::info!("the rehearsal ended by itself: OBS has not come for a long time");
        switch(app, false).await?;
    }
    Ok(())
}

/// Watches over a rehearsal for as long as the server lives.
pub async fn run(app: Arc<App>) {
    let mut status = app.media.status();
    let mut tick = tokio::time::interval(TICK);
    let mut was_live = false;
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            changed = status.changed() => {
                if changed.is_err() {
                    return;
                }
                // The bitrate changes every second; only OBS coming or going matters here.
                let live = status.borrow_and_update().live;
                if live == was_live {
                    continue;
                }
                was_live = live;
            }
        }
        if let Err(error) = look(&app).await {
            tracing::warn!(%error, "could not look after the rehearsal");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relay(since: u64) -> RelayStatus {
        RelayStatus {
            live: true,
            live_since_ms: Some(since),
            viewers: 1,
            audio_kbps: 128,
            ..RelayStatus::default()
        }
    }

    #[test]
    fn everyone_sees_nothing_until_the_rehearsal_ends_and_then_a_broadcast_that_begins() {
        let rehearsal = Rehearsal::default();
        assert_eq!(rehearsal.for_everyone(relay(1_000)), relay(1_000));
        rehearsal.on.store(true, Ordering::SeqCst);
        assert_eq!(
            rehearsal.for_everyone(relay(1_000)),
            RelayStatus::default(),
            "not even the sound's bitrate"
        );
        rehearsal.ended_ms.store(5_000, Ordering::SeqCst);
        rehearsal.on.store(false, Ordering::SeqCst);
        // OBS came at the first second, viewers were let in at the fifth.
        assert_eq!(rehearsal.for_everyone(relay(1_000)), relay(5_000));
        // The next broadcast counts from its own start.
        assert_eq!(rehearsal.for_everyone(relay(9_000)), relay(9_000));
    }
}
