//! The common timeline of a broadcast's pictures and sound, shared by everything that writes the
//! broadcast out with its original timing: forwarding to other platforms ([`crate::restream`])
//! and recording ([`crate::record`]).
//!
//! Sound and pictures travel as separate RTP streams with clocks of their own. When OBS sends
//! RTCP sender reports, both are placed on its wall clock; otherwise each stream's clock is tied
//! to the arrival time of its least delayed frames, which differs from the true moment by only
//! the network's smallest delay, the same for both.

use crate::restream::SourceFrame;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use str0m::media::MediaTime;

/// A picture this far behind the previous one, or this far ahead, means the broadcaster's clock
/// jumped (a new session of OBS): forwarding starts anew rather than send a broken stream.
const JUMP_BACK_S: f64 = 1.0;
const JUMP_AHEAD_S: f64 = 5.0;
/// Timestamps start one second above zero, so sound that began a little before the first
/// picture still has a valid time.
pub(crate) const START: u64 = 90_000;

/// A stream's clock tied to a common timeline.
#[derive(Default)]
pub(crate) struct Clock {
    /// Smallest arrival time minus media time seen, in seconds since `epoch`.
    pub(crate) min_offset: Option<f64>,
    pub(crate) sender: Option<(SystemTime, MediaTime)>,
    pub(crate) first_seen: Option<Instant>,
}

/// One shared start for the arrival times of both streams.
pub(crate) fn epoch() -> Instant {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

pub(crate) fn seconds(time: MediaTime) -> f64 {
    time.numer() as f64 / f64::from(time.denom().max(1))
}

impl Clock {
    pub(crate) fn observe(&mut self, frame: &SourceFrame) {
        let arrival = frame
            .network_time
            .saturating_duration_since(epoch())
            .as_secs_f64();
        let offset = arrival - seconds(frame.time);
        self.min_offset = Some(self.min_offset.map_or(offset, |known| known.min(offset)));
        if frame.sender.is_some() {
            self.sender = frame.sender;
        }
        self.first_seen.get_or_insert(frame.network_time);
    }

    /// The moment the frame was made, in seconds: on the sender's wall clock with `reports`,
    /// otherwise on the arrival timeline.
    pub(crate) fn capture(&self, time: MediaTime, reports: bool) -> Option<f64> {
        if reports {
            let (wall, at) = self.sender?;
            let wall = wall.duration_since(UNIX_EPOCH).ok()?.as_secs_f64();
            // RTP times are 32 bits on the wire; the report is recent, so the difference is small.
            let delta = (time.numer() as u32).wrapping_sub(at.numer() as u32) as i32;
            Some(wall + f64::from(delta) / f64::from(time.denom().max(1)))
        } else {
            Some(seconds(time) + self.min_offset?)
        }
    }
}

/// The timing of one forwarding: the first picture's moment and media time, and the sound's
/// once its first packet came.
pub(crate) struct Timing {
    pub(crate) reports: bool,
    pub(crate) start_capture: f64,
    pub(crate) start_media: f64,
    pub(crate) audio: Option<(u64, f64)>,
}

/// Whether a picture's time is too far from the previous picture's to be the same clock.
pub(crate) fn clock_jumped(last_elapsed: f64, elapsed: f64) -> bool {
    elapsed < last_elapsed - JUMP_BACK_S || elapsed > last_elapsed + JUMP_AHEAD_S
}

impl Timing {
    /// Seconds of a picture since the first forwarded one, by the broadcaster's clock.
    pub(crate) fn elapsed(&self, time: MediaTime) -> f64 {
        seconds(time) - self.start_media
    }

    pub(crate) fn video_pts(&self, time: MediaTime) -> u64 {
        let elapsed = self.elapsed(time).max(0.0);
        START + (elapsed * 90_000.0).round() as u64
    }

    /// The sound's timestamp, fixed to its first packet so it never jumps; `None` for sound from
    /// before the first picture.
    pub(crate) fn audio_pts(&mut self, time: MediaTime, clock: &Clock) -> Option<u64> {
        let (anchor_pts, anchor_media) = match self.audio {
            Some(anchor) => anchor,
            None => {
                let capture = clock.capture(time, self.reports)?;
                let offset = (capture - self.start_capture) * 90_000.0;
                if offset < -(START as f64) / 2.0 {
                    return None;
                }
                let anchor = ((START as f64 + offset).round() as u64, seconds(time));
                self.audio = Some(anchor);
                anchor
            }
        };
        let elapsed = seconds(time) - anchor_media;
        let pts = anchor_pts as f64 + elapsed * 90_000.0;
        (pts >= 0.0).then(|| pts.round() as u64)
    }
}
