//! Sound for viewers whose network loses packets (requirement В-22).
//!
//! A lost packet of video is asked for again; browsers do not ask for lost sound, they guess it, and
//! the voice crackles. A browser that takes RFC 2198 RED can get every piece of sound twice, the
//! second time inside the next packet, so one lost packet costs nothing. This doubles the traffic of
//! the sound, so it goes only to viewers who lose packets, and only while they do.

use std::time::Duration;

/// How often the server looks at what viewers report. Browsers report on sound about as often.
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(5);

/// From this share of packets lost the guesses can be heard.
const HEARD: f32 = 0.01;
/// So many looks in a row with losses switch the repeats on: a short break needs none.
const LOSSY_LOOKS: u32 = 2;
/// So many looks without losses switch them off (a minute).
const CALM_LOOKS: u32 = 12;
/// More lost than before by this much: the connection is narrow, and the repeats made it worse.
const WORSE: f32 = 0.05;
/// Then it does without them for so many looks (five minutes).
const REST_LOOKS: u32 = 60;

/// Whether one viewer gets every piece of sound twice.
#[derive(Debug, Default)]
pub(crate) struct RepeatedSound {
    on: bool,
    /// Looks in a row that speak for the other state.
    looks: u32,
    /// The share lost when the repeats were switched on.
    before: f32,
    /// Looks in a row with more lost than then.
    worse: u32,
    /// Looks left before the repeats may be tried again.
    rest: u32,
    /// The picture's quality changed since the last look.
    unsettled: bool,
}

impl RepeatedSound {
    /// The picture's quality changed. Losses so far may be those of a quality too heavy for the
    /// connection: they end by themselves, and repeats would only fill it again.
    pub(crate) fn unsettle(&mut self) {
        self.unsettled = true;
    }

    /// Takes the share of the sound lost since the last look, `None` when the browser told nothing,
    /// and tells the new state when it changes.
    pub(crate) fn look(&mut self, lost: Option<f32>) -> Option<bool> {
        self.rest = self.rest.saturating_sub(1);
        let unsettled = std::mem::take(&mut self.unsettled);
        let lost = lost?;
        let lossy = lost >= HEARD;
        if self.on {
            self.worse = if lost > self.before + WORSE {
                self.worse + 1
            } else {
                0
            };
            if self.worse >= LOSSY_LOOKS {
                self.rest = REST_LOOKS;
                return self.switch(false);
            }
        }
        if lossy == self.on || self.rest > 0 || (unsettled && !self.on) {
            self.looks = 0;
            return None;
        }
        self.looks += 1;
        if self.looks < if self.on { CALM_LOOKS } else { LOSSY_LOOKS } {
            return None;
        }
        self.before = lost;
        self.switch(!self.on)
    }

    fn switch(&mut self, on: bool) -> Option<bool> {
        self.on = on;
        self.looks = 0;
        self.worse = 0;
        Some(on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks `count` times and tells the last change with the look it came at.
    fn looks(sound: &mut RepeatedSound, lost: f32, count: u32) -> Option<(u32, bool)> {
        (1..=count)
            .filter_map(|look| sound.look(Some(lost)).map(|on| (look, on)))
            .last()
    }

    #[test]
    fn lasting_losses_switch_the_repeats_on_and_a_calm_minute_off() {
        let mut sound = RepeatedSound::default();
        assert_eq!(looks(&mut sound, 0.0, 50), None);
        // One bad moment is nobody's network.
        assert_eq!(sound.look(Some(0.2)), None);
        assert_eq!(looks(&mut sound, 0.0, 3), None);
        assert_eq!(looks(&mut sound, 0.03, 10), Some((2, true)));
        // A browser that says nothing changes nothing.
        assert_eq!(sound.look(None), None);
        assert_eq!(looks(&mut sound, 0.0, CALM_LOOKS - 1), None);
        assert_eq!(sound.look(Some(0.03)), None);
        assert_eq!(
            looks(&mut sound, 0.0, CALM_LOOKS),
            Some((CALM_LOOKS, false))
        );
    }

    #[test]
    fn losses_of_a_quality_just_left_switch_nothing_on() {
        let mut sound = RepeatedSound::default();
        assert_eq!(sound.look(Some(0.3)), None);
        sound.unsettle();
        assert_eq!(sound.look(Some(0.3)), None);
        assert_eq!(looks(&mut sound, 0.0, 5), None);
        // The lighter quality loses as well: the network does, not the quality.
        sound.unsettle();
        assert_eq!(looks(&mut sound, 0.03, 5), Some((3, true)));
    }

    #[test]
    fn repeats_that_made_it_worse_stop_and_rest() {
        let mut sound = RepeatedSound::default();
        assert_eq!(looks(&mut sound, 0.02, 2), Some((2, true)));
        assert_eq!(sound.look(Some(0.12)), None);
        // It was a moment: what counts is losing more look after look.
        assert_eq!(sound.look(Some(0.02)), None);
        assert_eq!(looks(&mut sound, 0.12, 2), Some((2, false)));
        assert_eq!(looks(&mut sound, 0.12, REST_LOOKS - 1), None);
        assert_eq!(looks(&mut sound, 0.12, LOSSY_LOOKS), Some((2, true)));
    }
}
