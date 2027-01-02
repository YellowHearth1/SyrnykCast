//! How the server's computer feels: its processor, memory and network over the last hour, whether
//! the server itself keeps up, and the latest troubles from its log. The owner sees it in the panel
//! («Стан сервера») without a terminal. Everything lives in memory and goes with a restart; nothing
//! is sent anywhere.

use crate::app::App;
use crate::clock::{Clock, Reading};
use crate::system_files::{SystemFile, read};
use serde::Serialize;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_core::ai_report::{Labels, redact};
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};

/// How often the computer is looked at.
const EVERY: Duration = Duration::from_secs(10);
/// Looks kept: an hour.
const KEPT: usize = 360;
/// Looks that decide whether the computer is overloaded: two minutes, so that opening a program
/// raises no alarm.
const JUDGED: usize = 12;
/// The processor is overloaded above this share of all its cores.
const BUSY_PERCENT: f32 = 90.0;
/// Memory is short below this share of all of it.
const SHORT_MEMORY_PERCENT: u64 = 8;
/// The server's own work came this late: chat and video waited too.
const LATE_MS: u32 = 1_000;
/// Troubles kept from the log.
const JOURNAL: usize = 50;
/// Longest text of one of them.
const JOURNAL_CHARS: usize = 400;

/// One look at the computer. What the system does not say is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Look {
    /// Unix milliseconds.
    pub at: i64,
    /// The whole processor, all cores together, in percent.
    pub cpu: Option<f32>,
    /// Memory in use by everything on the computer, in bytes.
    pub memory: Option<u64>,
    /// Bytes a second received from the network.
    pub received: Option<u64>,
    /// Bytes a second sent into the network.
    pub sent: Option<u64>,
    /// How late the server's own work came, in milliseconds.
    pub late_ms: u32,
}

/// Counters the system only adds to; a share or a speed is the difference of two looks.
#[derive(Debug, Clone, Copy, Default)]
struct Counters {
    /// Processor time spent working, and all of it.
    cpu: Option<(u64, u64)>,
    /// Bytes received and sent.
    traffic: Option<(u64, u64)>,
}

/// What is wrong right now, so the panel says it in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    /// The processor has had no room left for two minutes.
    Processor,
    /// Almost no memory is free.
    Memory,
    /// The server's own work comes late.
    Late,
    /// The computer's clock shows the wrong time.
    Clock,
}

/// The looks of the last hour.
#[derive(Default)]
pub struct Health {
    looks: Mutex<VecDeque<Look>>,
    pub(crate) clock: Clock,
}

/// What the owner sees.
#[derive(Debug, Serialize)]
pub struct State {
    /// The looks of the last hour, oldest first.
    looks: Vec<Look>,
    /// Seconds between two looks.
    every_s: u64,
    /// Processor cores the server may use.
    cores: usize,
    /// All memory of the computer, in bytes.
    memory_total: Option<u64>,
    /// Memory of the server alone, without the programs it starts for video.
    own_memory: Option<u64>,
    /// When the server started, Unix milliseconds.
    started_at: i64,
    /// What the computer's clock shows now, Unix milliseconds, so a browser can compare its own.
    now: i64,
    /// How far that clock is off, once another server's answer has told the right time.
    clock: Option<Reading>,
    /// Viewers watching now.
    viewers: usize,
    /// Open chat connections.
    chats: usize,
    /// What is wrong.
    troubles: Vec<Trouble>,
    /// Latest warnings and errors from the log, newest first.
    journal: Vec<Entry>,
}

/// Working and whole processor time from `/proc/stat`.
fn processor(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|line| line.starts_with("cpu "))?;
    // user nice system idle iowait irq softirq steal; the guests after them are counted in user.
    let times: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .map_while(|number| number.parse().ok())
        .collect();
    let idle = times.get(3)? + times.get(4).unwrap_or(&0);
    let all: u64 = times.iter().sum();
    Some((all - idle, all))
}

/// Whole and free memory in bytes from `/proc/meminfo`.
fn memory(text: &str) -> Option<(u64, u64)> {
    let value = |name: &str| -> Option<u64> {
        let line = text.lines().find_map(|line| line.strip_prefix(name))?;
        let kib: u64 = line.split_whitespace().next()?.parse().ok()?;
        kib.checked_mul(1024)
    };
    Some((value("MemTotal:")?, value("MemAvailable:")?))
}

/// Networks inside the computer: what goes through them is counted again on the real one.
const INNER_NETWORKS: &[&str] = &[
    "lo", "docker", "podman", "veth", "br-", "virbr", "cni", "wg", "tun", "tap", "dummy",
];

/// Bytes received and sent through the computer's own network cards from `/proc/net/dev`.
fn traffic(text: &str) -> Option<(u64, u64)> {
    let mut seen = None;
    for line in text.lines() {
        let Some((name, numbers)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if INNER_NETWORKS.iter().any(|inner| name.starts_with(inner)) {
            continue;
        }
        let number =
            |index: usize| -> Option<u64> { numbers.split_whitespace().nth(index)?.parse().ok() };
        if let (Some(received), Some(sent)) = (number(0), number(8)) {
            let (all_received, all_sent) = seen.unwrap_or((0u64, 0u64));
            seen = Some((
                all_received.saturating_add(received),
                all_sent.saturating_add(sent),
            ));
        }
    }
    seen
}

/// Memory of this process in bytes from `/proc/self/statm`, whose numbers are pages.
fn own_memory(text: &str) -> Option<u64> {
    let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
    pages.checked_mul(rustix::param::page_size() as u64)
}

fn counters() -> Counters {
    Counters {
        cpu: read(SystemFile::Processor).as_deref().and_then(processor),
        traffic: read(SystemFile::Traffic).as_deref().and_then(traffic),
    }
}

/// The look between two readings `elapsed` apart.
fn look(
    before: Counters,
    now: Counters,
    memory: Option<(u64, u64)>,
    elapsed: Duration,
    at: i64,
) -> Look {
    let cpu = before.cpu.zip(now.cpu).and_then(|(before, now)| {
        let all = now.1.checked_sub(before.1).filter(|all| *all > 0)?;
        let busy = now.0.saturating_sub(before.0);
        Some((busy as f32 / all as f32 * 100.0).clamp(0.0, 100.0))
    });
    let speed = |before: u64, now: u64| -> Option<u64> {
        // A card that was unplugged takes its count away: that is no speed.
        let bytes = now.checked_sub(before)?;
        Some((bytes as f64 / elapsed.as_secs_f64().max(0.001)) as u64)
    };
    let network = before.traffic.zip(now.traffic);
    Look {
        at,
        cpu,
        memory: memory.map(|(all, free)| all.saturating_sub(free)),
        received: network.and_then(|(before, now)| speed(before.0, now.0)),
        sent: network.and_then(|(before, now)| speed(before.1, now.1)),
        late_ms: u32::try_from(elapsed.saturating_sub(EVERY).as_millis()).unwrap_or(u32::MAX),
    }
}

/// What the latest looks say is wrong.
fn troubles(looks: &[Look], memory_total: Option<u64>) -> Vec<Trouble> {
    let latest = &looks[looks.len().saturating_sub(JUDGED)..];
    let mut found = Vec::new();
    if latest.len() == JUDGED {
        let busy: Vec<f32> = latest.iter().filter_map(|look| look.cpu).collect();
        if busy.len() == JUDGED && busy.iter().sum::<f32>() / JUDGED as f32 >= BUSY_PERCENT {
            found.push(Trouble::Processor);
        }
    }
    let used = latest.last().and_then(|look| look.memory);
    if let Some((used, all)) = used.zip(memory_total)
        && all.saturating_sub(used) < all / 100 * SHORT_MEMORY_PERCENT
    {
        found.push(Trouble::Memory);
    }
    // One late look is a laptop that woke up or a backup; several are a computer that does not keep up.
    if latest.iter().filter(|look| look.late_ms >= LATE_MS).count() >= 3 {
        found.push(Trouble::Late);
    }
    found
}

/// Looks at the computer every [`EVERY`] for as long as the server runs.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut before = counters();
        let mut last = Instant::now();
        loop {
            tokio::time::sleep(EVERY).await;
            let now = counters();
            let seen = look(
                before,
                now,
                read(SystemFile::Memory).as_deref().and_then(memory),
                last.elapsed(),
                syrnyk_bridge::now_ms(),
            );
            before = now;
            last = Instant::now();
            let mut looks = app
                .health
                .looks
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if looks.len() == KEPT {
                looks.pop_front();
            }
            looks.push_back(seen);
        }
    })
}

/// Everything the owner sees.
#[must_use]
pub fn state(app: &App) -> State {
    let looks: Vec<Look> = app
        .health
        .looks
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .copied()
        .collect();
    let memory_total = read(SystemFile::Memory)
        .as_deref()
        .and_then(memory)
        .map(|(all, _)| all);
    State {
        every_s: EVERY.as_secs(),
        cores: std::thread::available_parallelism().map_or(1, usize::from),
        memory_total,
        own_memory: read(SystemFile::OwnMemory).as_deref().and_then(own_memory),
        started_at: app.started_at,
        now: syrnyk_bridge::now_ms(),
        clock: crate::clock::last(app),
        viewers: app.media.status().borrow().viewers,
        chats: app
            .chat_sockets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0,
        troubles: troubles(&looks, memory_total)
            .into_iter()
            .chain(crate::clock::is_wrong(app).then_some(Trouble::Clock))
            .collect(),
        journal: journal_entries(&LOG),
        looks,
    }
}

/// One warning or error from the log. The same one again only counts up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// When it came last, Unix milliseconds.
    pub at: i64,
    /// An error; otherwise a warning.
    pub error: bool,
    /// The words of the log.
    pub text: String,
    /// How many times it came.
    pub times: u32,
}

static LOG: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

fn journal_entries(log: &Mutex<VecDeque<Entry>>) -> Vec<Entry> {
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .rev()
        .cloned()
        .collect()
}

fn remember(log: &Mutex<VecDeque<Entry>>, error: bool, text: String, at: i64) {
    let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
    let known = log
        .iter()
        .position(|entry| entry.text == text && entry.error == error)
        .and_then(|place| log.remove(place));
    if known.is_none() && log.len() == JOURNAL {
        log.pop_front();
    }
    log.push_back(Entry {
        at,
        error,
        text,
        times: known.map_or(1, |entry| entry.times.saturating_add(1)),
    });
}

/// Collects one line of the log: its message first, then its values.
#[derive(Default)]
struct Line {
    message: String,
    values: String,
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        // Writing into a String does not fail.
        let _ = if field.name() == "message" {
            write!(self.message, "{value:?}")
        } else {
            write!(self.values, " {}={value:?}", field.name())
        };
    }
}

/// What stands in place of a removed piece.
fn removed_words() -> Labels {
    Labels {
        secret: "[секрет прибрано]".into(),
        address: "[адресу прибрано]".into(),
        email: "[пошту прибрано]".into(),
        domain: "[домен прибрано]".into(),
    }
}

/// The part of the log setup that keeps the latest warnings and errors for the panel. It sees only
/// what the log itself lets through (`privacy::log_filter`), so no visitor's address gets here that
/// would not be in the log.
#[derive(Debug, Clone, Copy, Default)]
pub struct Journal;

impl<S: tracing::Subscriber> Layer<S> for Journal {
    fn on_event(&self, event: &tracing::Event<'_>, _context: Context<'_, S>) {
        let level = *event.metadata().level();
        if level > tracing::Level::WARN {
            return;
        }
        let mut line = Line::default();
        event.record(&mut line);
        // The owner may pass these lines on to a helper, so a key or an address that came with a
        // failure stays out of them.
        let text: String = redact(&(line.message + &line.values), &[], &removed_words())
            .text
            .chars()
            .take(JOURNAL_CHARS)
            .collect();
        remember(
            &LOG,
            level == tracing::Level::ERROR,
            text,
            syrnyk_bridge::now_ms(),
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const NET: &str = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 9000 10 0 0 0 0 0 0 9000 10 0 0 0 0 0 0
enp3s0: 1000 10 0 0 0 0 0 0 5000 20 0 0 0 0 0 0
 wlan0:  500  5 0 0 0 0 0 0  700  6 0 0 0 0 0 0
docker0: 77 1 0 0 0 0 0 0 88 1 0 0 0 0 0 0
   wg0: 77 1 0 0 0 0 0 0 88 1 0 0 0 0 0 0
";

    fn quiet(cpu: f32, late_ms: u32) -> Look {
        Look {
            at: 0,
            cpu: Some(cpu),
            memory: Some(50),
            received: None,
            sent: None,
            late_ms,
        }
    }

    #[test]
    fn the_systems_numbers_are_read() {
        let stat = "cpu  100 5 45 800 50 0 10 0 40 0\ncpu0 1 2 3 4\n";
        assert_eq!(processor(stat), Some((160, 1010)));
        assert_eq!(processor("intr 1"), None);
        let text = "MemTotal:       16000 kB\nMemFree:         100 kB\nMemAvailable:    4000 kB\n";
        assert_eq!(memory(text), Some((16_384_000, 4_096_000)));
        assert_eq!(memory("MemTotal: 1 kB\n"), None);
        // Only the real cards: a tunnel's bytes go out through one of them too.
        assert_eq!(traffic(NET), Some((1500, 5700)));
        assert_eq!(traffic(""), None);
        assert_eq!(
            own_memory("900 20 5 1 0 30 0\n"),
            Some(20 * rustix::param::page_size() as u64)
        );
    }

    #[test]
    fn a_look_is_the_difference_of_two_readings() {
        let before = Counters {
            cpu: Some((100, 1000)),
            traffic: Some((1000, 5000)),
        };
        let now = Counters {
            cpu: Some((175, 1100)),
            traffic: Some((900, 25_000)),
        };
        let seen = look(before, now, Some((100, 40)), Duration::from_secs(10), 7);
        assert_eq!((seen.at, seen.cpu, seen.memory), (7, Some(75.0), Some(60)));
        // A count that went back is not a speed.
        assert_eq!((seen.received, seen.sent), (None, Some(2000)));
        assert_eq!(seen.late_ms, 0);
        let late = look(before, now, None, Duration::from_millis(12_500), 7);
        assert_eq!((late.late_ms, late.memory), (2500, None));
        // The system says nothing (another system than Linux): nothing is made up.
        let none = look(Counters::default(), now, None, EVERY, 7);
        assert_eq!((none.cpu, none.sent), (None, None));
    }

    #[test]
    fn a_short_effort_is_no_trouble_and_a_long_one_is() {
        let mut looks = vec![quiet(100.0, 0); JUDGED - 1];
        assert_eq!(troubles(&looks, Some(100)), []);
        looks.push(quiet(95.0, 0));
        assert_eq!(troubles(&looks, Some(100)), [Trouble::Processor]);
        looks.push(quiet(5.0, 0));
        looks.push(quiet(5.0, 0));
        assert_eq!(troubles(&looks, Some(100)), []);
        assert_eq!(troubles(&[], Some(100)), []);
        // Six hundred of a thousand free, then sixty.
        let full = |memory| Look {
            memory: Some(memory),
            ..quiet(5.0, 0)
        };
        assert_eq!(troubles(&[full(400)], Some(1000)), []);
        assert_eq!(troubles(&[full(940)], Some(1000)), [Trouble::Memory]);
        // A laptop that woke up is late once.
        assert_eq!(troubles(&[quiet(5.0, 60_000)], None), []);
        assert_eq!(troubles(&[quiet(5.0, 2_000); 3], None), [Trouble::Late]);
    }

    #[test]
    fn the_same_trouble_in_the_log_only_counts_up() {
        let log = Mutex::new(VecDeque::new());
        remember(&log, false, "first".into(), 1);
        remember(&log, true, "second".into(), 2);
        remember(&log, false, "first".into(), 3);
        let kept = journal_entries(&log);
        assert_eq!(kept.len(), 2);
        assert_eq!((kept[0].text.as_str(), kept[0].times), ("first", 2));
        assert_eq!((kept[0].at, kept[1].error), (3, true));
        for number in 0..200 {
            remember(&log, false, number.to_string(), number);
        }
        let kept = journal_entries(&log);
        assert_eq!((kept.len(), kept[0].text.as_str()), (JOURNAL, "199"));
    }

    #[test]
    fn warnings_reach_the_journal_with_their_values_and_the_rest_does_not() {
        use tracing_subscriber::layer::SubscriberExt;
        let subscriber = tracing_subscriber::registry().with(Journal);
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("a test of the journal, calm");
            tracing::warn!(tries = 3, "a test of the journal");
            tracing::error!(text = %"довге ".repeat(500), "a long test of the journal");
            tracing::warn!(
                error = "https://api.example.ua/hook?token=abcdef123456 from 203.0.113.7",
                "a private test of the journal"
            );
        });
        let kept = journal_entries(&LOG);
        let texts: Vec<&str> = kept.iter().map(|entry| entry.text.as_str()).collect();
        assert!(texts.contains(&"a test of the journal tries=3"));
        assert!(!texts.iter().any(|text| text.contains("calm")));
        let long = kept
            .iter()
            .find(|entry| entry.text.starts_with("a long test"));
        assert_eq!(long.unwrap().text.chars().count(), JOURNAL_CHARS);
        // The owner may show the lines to a helper: no key and no address is left in them.
        let private = texts.iter().find(|text| text.starts_with("a private"));
        let private = private.unwrap();
        assert!(private.contains("api.example.ua") && private.contains("[адресу прибрано]"));
        assert!(!private.contains("abcdef123456") && !private.contains("203.0.113.7"));
    }
}
