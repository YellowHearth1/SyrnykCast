//! The bot thanks new followers on Twitch and YouTube (requirements В-692, В-698).
//!
//! The rules live in [`syrnyk_core::follow_thanks`]: which names may be written, the streamer's
//! templates, how follows gather into a wave and how a long list is split. This module gathers
//! the follows, thanks each wave through the bridge once the chat has been quiet for a few
//! seconds, and keeps the last follows whose name the bot left out, so the staff see in the
//! studio why a name was missing. The name itself is never kept or logged: the site does not
//! write such names anywhere.

use crate::app::{App, ServerEvent};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::{ChatMessage, Platform};
use syrnyk_core::filter::names::HiddenName;
use syrnyk_core::follow_thanks::{Gathering, NewFollower, thank_wave};

/// Follows with a hidden name the studio lists; older ones fall off.
const KEPT_HIDDEN: usize = 20;

/// Platforms where the bot thanks followers. The site's own chat already shows every follow.
const DESTINATIONS: [Platform; 2] = [Platform::Twitch, Platform::YouTube];

/// What the server remembers between follows.
#[derive(Debug, Default)]
pub struct FollowThanksState {
    /// Follows waiting to be thanked together.
    gathering: Mutex<Gathering>,
    /// Wakes [`run_waves`] when a wave begins.
    wave_due: tokio::sync::Notify,
    /// The last follows whose name was left out, oldest first.
    hidden: Mutex<VecDeque<HiddenFollow>>,
}

/// A follow the bot thanked without the name, for the staff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HiddenFollow {
    /// Where the person followed.
    pub platform: Platform,
    /// Why the name was left out: a category of the fixed list or a rule of the channel.
    pub reason: HiddenName,
    /// When, Unix milliseconds.
    pub at_ms: i64,
}

/// Adds a follow to the wave that the bot thanks once the chat has been quiet for a few
/// seconds. The streamer's switch is `follow_thanks.enabled`, apart from the switch for other
/// notices: a follow is thanked, not retold. `refused` says why the site already replaced the
/// name on arrival; the thanks then never carries it.
pub fn thank(app: &App, message: &ChatMessage, refused: Option<HiddenName>) {
    let site = app.site();
    let anywhere = DESTINATIONS
        .into_iter()
        .any(|destination| site.relay.enabled_for(destination));
    if !site.follow_thanks.enabled || !anywhere {
        return;
    }
    let follower = NewFollower {
        id: message.id.clone(),
        platform: message.platform,
        name: message.author.display_name.clone(),
        refused,
        at_ms: message.sent_at_ms,
    };
    let starts = app
        .follow_thanks
        .gathering
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .add(follower, now());
    if starts {
        app.follow_thanks.wave_due.notify_one();
    }
}

fn now() -> u64 {
    u64::try_from(now_ms()).unwrap_or(0)
}

/// Sends the thanks for one wave to each platform. The name check runs per platform because the
/// channel's word rules may differ between them; the staff learn each hidden name's first reason
/// once.
fn send_wave(app: &App, wave: &[NewFollower]) {
    if wave.is_empty() {
        return;
    }
    let Some(bridge) = app.current_bridge() else {
        return;
    };
    let site = app.site();
    if !site.follow_thanks.enabled {
        return;
    }
    let rules = app.word_rules();
    let mut hidden = BTreeMap::new();
    for destination in DESTINATIONS {
        if !site.relay.enabled_for(destination) {
            continue;
        }
        let thanks = thank_wave(wave, destination, &rules, &site.follow_thanks);
        for (index, reason) in thanks.hidden {
            hidden.entry(index).or_insert(reason);
        }
        for line in thanks.lines {
            // The queue limits lines per chatter; the bot's thanks are bounded by the waves
            // instead, so each line is its own author and only the platform's pace applies.
            bridge.relay(format!("follow-thanks:{}", line.source_id), line);
        }
    }
    for (index, reason) in hidden {
        note_hidden(app, &wave[index], reason);
    }
    tracing::info!(followers = wave.len(), "follow wave thanked");
}

/// Keeps a follow with a hidden name for the studio and tells the open studio pages.
fn note_hidden(app: &App, follower: &NewFollower, reason: HiddenName) {
    tracing::info!(
        platform = follower.platform.as_str(),
        rule = rule_of(&reason),
        "follow thanked without the name"
    );
    let entry = HiddenFollow {
        platform: follower.platform,
        reason,
        at_ms: follower.at_ms,
    };
    {
        let mut kept = app
            .follow_thanks
            .hidden
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if kept.len() >= KEPT_HIDDEN {
            kept.pop_front();
        }
        kept.push_back(entry.clone());
    }
    app.publish(ServerEvent::FollowNameHidden { entry });
}

fn rule_of(reason: &HiddenName) -> &str {
    match reason {
        HiddenName::Empty => "empty",
        HiddenName::BuiltIn { rule } | HiddenName::Channel { rule } => rule,
    }
}

/// The follows with a hidden name the server still keeps, newest first.
#[must_use]
pub fn recent_hidden(app: &App) -> Vec<HiddenFollow> {
    app.follow_thanks
        .hidden
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .rev()
        .cloned()
        .collect()
}

/// Thanks each wave once it is complete: quiet for a few seconds, or gathered for the longest
/// wait. Runs as long as the server.
pub async fn run_waves(app: Arc<App>) {
    loop {
        app.follow_thanks.wave_due.notified().await;
        let wave = loop {
            let wait = {
                let mut gathering = app
                    .follow_thanks
                    .gathering
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let now = now();
                if gathering.is_complete(now) {
                    break gathering.take();
                }
                gathering.wait_ms(now)
            };
            tokio::time::sleep(Duration::from_millis(wait.max(1))).await;
        };
        send_wave(&app, &wave);
    }
}
