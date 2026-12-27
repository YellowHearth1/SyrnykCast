//! Limits that keep the bot from being treated as a spammer.

use std::collections::{HashMap, VecDeque};

/// Allows at most `limit` events inside any window of `window_ms`.
#[derive(Debug, Clone)]
pub struct SlidingWindow {
    limit: usize,
    window_ms: u64,
    min_gap_ms: u64,
    events: VecDeque<u64>,
}

impl SlidingWindow {
    /// Creates a limiter that also keeps `min_gap_ms` between two events.
    #[must_use]
    pub fn new(limit: usize, window_ms: u64, min_gap_ms: u64) -> Self {
        Self {
            limit,
            window_ms,
            min_gap_ms,
            events: VecDeque::with_capacity(limit),
        }
    }

    /// Takes over the limits of `other` and keeps the events counted so far: a limit the streamer
    /// changed counts at once, and nobody gets a fresh start by it.
    pub fn follow(&mut self, other: &Self) {
        self.limit = other.limit;
        self.window_ms = other.window_ms;
        self.min_gap_ms = other.min_gap_ms;
    }

    fn prune(&mut self, now_ms: u64) {
        while self
            .events
            .front()
            .is_some_and(|&at| now_ms.saturating_sub(at) >= self.window_ms)
        {
            self.events.pop_front();
        }
    }

    /// True when no event is left inside the window, so forgetting this limiter changes nothing.
    #[must_use]
    pub fn is_idle(&self, now_ms: u64) -> bool {
        self.events
            .back()
            .is_none_or(|&last| now_ms.saturating_sub(last) >= self.window_ms.max(self.min_gap_ms))
    }

    /// Milliseconds until the next event is allowed; zero means now.
    pub fn wait_ms(&mut self, now_ms: u64) -> u64 {
        self.prune(now_ms);
        let gap_wait = self
            .events
            .back()
            .map_or(0, |&last| (last + self.min_gap_ms).saturating_sub(now_ms));
        let window_wait = if self.events.len() < self.limit {
            0
        } else {
            // With a limit made smaller, more events than it may still be in the window.
            let over = self.events.len() - self.limit;
            self.events
                .get(over)
                .map_or(0, |&at| (at + self.window_ms).saturating_sub(now_ms))
        };
        gap_wait.max(window_wait)
    }

    /// Records an event if one is allowed now.
    pub fn try_acquire(&mut self, now_ms: u64) -> bool {
        if self.wait_ms(now_ms) > 0 {
            return false;
        }
        self.events.push_back(now_ms);
        true
    }
}

/// Twitch rejects or hides a repeated message from a non-moderator within this time.
pub const DUPLICATE_WINDOW_MS: u64 = 30_000;

/// Remembers recently sent texts so the bot never repeats itself.
#[derive(Debug, Default, Clone)]
pub struct DuplicateGuard {
    seen: HashMap<String, u64>,
}

impl DuplicateGuard {
    /// True when the text was not sent recently. Records it when it returns true.
    pub fn admit(&mut self, text: &str, now_ms: u64) -> bool {
        self.seen
            .retain(|_, &mut at| now_ms.saturating_sub(at) < DUPLICATE_WINDOW_MS);
        let key = text.to_lowercase();
        if self.seen.contains_key(&key) {
            return false;
        }
        self.seen.insert(key, now_ms);
        true
    }
}

/// Default daily YouTube Data API quota for a new project.
pub const YOUTUBE_DAILY_QUOTA: u32 = 10_000;
/// Quota cost of `liveChatMessages.insert`.
pub const YOUTUBE_INSERT_COST: u32 = 20;
/// Quota cost of `liveChatBans.insert` and `delete`.
pub const YOUTUBE_BAN_COST: u32 = 200;
/// Quota cost of opening the chat stream.
pub const YOUTUBE_STREAM_COST: u32 = 5;
/// Quota cost of finding the current broadcast.
pub const YOUTUBE_BROADCAST_COST: u32 = 1;
const DAY_MS: u64 = 86_400_000;

/// What a quota is being spent on. Moderation may use the reserve, relaying may not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaUse {
    /// Bans and reconnects.
    Essential,
    /// Relayed chat messages.
    Relay,
}

/// Rolling 24-hour YouTube quota account.
///
/// A rolling window is stricter than Google's calendar day, so it can never overspend it.
#[derive(Debug, Clone)]
pub struct QuotaBudget {
    daily_limit: u32,
    moderation_reserve: u32,
    spent: VecDeque<(u64, u32)>,
}

impl QuotaBudget {
    /// Creates a budget keeping `moderation_reserve` units out of reach of relaying.
    #[must_use]
    pub fn new(daily_limit: u32, moderation_reserve: u32) -> Self {
        Self {
            daily_limit,
            moderation_reserve: moderation_reserve.min(daily_limit),
            spent: VecDeque::new(),
        }
    }

    /// Units spent during the last 24 hours.
    pub fn used(&mut self, now_ms: u64) -> u32 {
        while self
            .spent
            .front()
            .is_some_and(|&(at, _)| now_ms.saturating_sub(at) >= DAY_MS)
        {
            self.spent.pop_front();
        }
        self.spent.iter().map(|&(_, cost)| cost).sum()
    }

    /// Spends `cost` units when the budget allows it.
    pub fn try_spend(&mut self, cost: u32, purpose: QuotaUse, now_ms: u64) -> bool {
        let ceiling = match purpose {
            QuotaUse::Essential => self.daily_limit,
            QuotaUse::Relay => self.daily_limit - self.moderation_reserve,
        };
        if self.used(now_ms).saturating_add(cost) > ceiling {
            return false;
        }
        self.spent.push_back((now_ms, cost));
        true
    }

    /// Delay between relay messages so the quota lasts for `stream_hours` of air time.
    #[must_use]
    pub fn relay_interval_ms(&self, stream_hours: u32) -> u64 {
        let spendable = self.daily_limit - self.moderation_reserve;
        let messages = u64::from(spendable / YOUTUBE_INSERT_COST).max(1);
        u64::from(stream_hours.max(1)) * 3_600_000 / messages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_limit_counts_at_once() {
        let mut slow = SlidingWindow::new(1, 60_000, 60_000);
        assert!(slow.try_acquire(0));
        assert!(!slow.try_acquire(6_000));
        slow.follow(&SlidingWindow::new(1, 5_000, 5_000));
        assert!(slow.try_acquire(6_000));
        let mut day = SlidingWindow::new(3, 1_000, 0);
        assert!(day.try_acquire(0) && day.try_acquire(100) && day.try_acquire(200));
        day.follow(&SlidingWindow::new(1, 1_000, 0));
        assert_eq!(day.wait_ms(300), 900, "until the last of the three is out");
    }

    #[test]
    fn window_never_exceeds_its_limit() {
        let mut window = SlidingWindow::new(3, 1_000, 0);
        assert!(window.try_acquire(0));
        assert!(window.try_acquire(1));
        assert!(window.try_acquire(2));
        assert!(!window.try_acquire(999));
        assert_eq!(window.wait_ms(999), 1);
        assert!(window.try_acquire(1_000));
    }

    #[test]
    fn minimum_gap_is_enforced() {
        let mut window = SlidingWindow::new(100, 30_000, 1_000);
        assert!(window.try_acquire(0));
        assert!(!window.try_acquire(500));
        assert!(window.try_acquire(1_000));
    }

    #[test]
    fn duplicates_are_refused_until_the_window_passes() {
        let mut guard = DuplicateGuard::default();
        assert!(guard.admit("Привіт", 0));
        assert!(!guard.admit("привіт", 29_999));
        assert!(guard.admit("привіт", 30_000));
    }

    #[test]
    fn relaying_cannot_touch_the_moderation_reserve() {
        let mut quota = QuotaBudget::new(1_000, 400);
        for _ in 0..30 {
            assert!(quota.try_spend(YOUTUBE_INSERT_COST, QuotaUse::Relay, 0));
        }
        assert!(!quota.try_spend(YOUTUBE_INSERT_COST, QuotaUse::Relay, 0));
        assert!(quota.try_spend(YOUTUBE_BAN_COST, QuotaUse::Essential, 0));
        assert!(quota.try_spend(YOUTUBE_BAN_COST, QuotaUse::Essential, 0));
        assert!(!quota.try_spend(YOUTUBE_BAN_COST, QuotaUse::Essential, 0));
        assert_eq!(quota.used(DAY_MS), 0);
    }

    #[test]
    fn relay_interval_spreads_quota_over_the_stream() {
        // 8 000 spendable units are 400 messages; 4 hours / 400 = 36 seconds.
        assert_eq!(QuotaBudget::new(10_000, 2_000).relay_interval_ms(4), 36_000);
    }
}
