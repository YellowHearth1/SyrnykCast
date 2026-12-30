//! Sends relayed lines at a pace each platform tolerates and routes moderation orders.

use crate::tokens::TokenCell;
use crate::twitch::TwitchClient;
use crate::youtube::YouTubeClient;
use crate::{BadgeImage, BridgeError, BridgeEvent, IngestKey, ModerationCommand};
use std::time::Duration;
use syrnyk_core::Platform;
use syrnyk_core::pacing::{QuotaBudget, SlidingWindow, YOUTUBE_DAILY_QUOTA};
use syrnyk_core::relay::{Outbound, RelayQueue, twitch_window};
use tokio::sync::{mpsc, oneshot};
use tokio::time::interval;

/// How often the queues are checked.
const SEND_TICK: Duration = Duration::from_millis(100);
/// Commands waiting for the bridge task.
const COMMAND_BUFFER: usize = 256;
/// Air time the YouTube quota is spread over each day.
const YOUTUBE_STREAM_HOURS: u32 = 6;
/// Quota kept away from relaying.
const YOUTUBE_RESERVE: u32 = 2_000;

/// Connected platform clients.
#[derive(Default, Clone)]
pub struct Connectors {
    /// Twitch, when linked.
    pub twitch: Option<TwitchClient>,
    /// YouTube, when linked.
    pub youtube: Option<YouTubeClient>,
    /// The Twitch bot has moderator rights in the channel.
    pub twitch_bot_is_moderator: bool,
    /// How long chat from other platforms waits before it goes into Twitch, so it does not run
    /// ahead of the picture there (requirement В-134).
    pub twitch_delay_ms: u64,
    /// The same for YouTube.
    pub youtube_delay_ms: u64,
}

enum Command {
    Relay {
        author_key: String,
        line: Outbound,
    },
    Moderate {
        platform: Platform,
        command: ModerationCommand,
        reply: oneshot::Sender<Result<Option<String>, BridgeError>>,
    },
    StreamKey {
        platform: Platform,
        reply: oneshot::Sender<Result<IngestKey, BridgeError>>,
    },
    BadgePictures {
        reply: oneshot::Sender<Result<Vec<BadgeImage>, BridgeError>>,
    },
}

/// Handle used by the server.
#[derive(Clone)]
pub struct Bridge {
    commands: mpsc::Sender<Command>,
    tokens: Vec<TokenCell>,
}

/// Runs a connector until nobody takes its events any more. A quiet chat would otherwise keep an old
/// connection open for hours after a restart of the bridge, and Twitch allows an account only three.
async fn until_closed(connector: impl Future<Output = ()>, events: mpsc::Sender<BridgeEvent>) {
    tokio::select! {
        () = connector => {}
        () = events.closed() => {}
    }
}

impl Bridge {
    /// Starts connectors and the sending loop.
    #[must_use]
    pub fn start(connectors: Connectors, events: mpsc::Sender<BridgeEvent>) -> Self {
        let mut tokens = Vec::new();
        if let Some(twitch) = connectors.twitch.clone() {
            tokens.extend(twitch.tokens());
            tokio::spawn(until_closed(twitch.run(events.clone()), events.clone()));
        }
        if let Some(youtube) = connectors.youtube.clone() {
            tokens.push(youtube.tokens());
            tokio::spawn(until_closed(youtube.run(events.clone()), events.clone()));
        }
        let (commands, inbox) = mpsc::channel(COMMAND_BUFFER);
        tokio::spawn(run_loop(connectors, inbox, events));
        Self { commands, tokens }
    }

    /// Prepares the bridge to stop: no token is renewed any more, and the ones being renewed are
    /// among the events when this returns.
    pub async fn retire(&self) {
        for account in &self.tokens {
            account.retire().await;
        }
    }

    /// Queues a prepared line. A full queue drops it: chat must never stall the server.
    pub fn relay(&self, author_key: String, line: Outbound) {
        // Losing a relayed copy is acceptable; flooding or blocking is not.
        let _ = self.commands.try_send(Command::Relay { author_key, line });
    }

    /// Carries out a moderation order on a platform.
    ///
    /// # Errors
    /// Fails when the platform is not linked or refuses the order.
    pub async fn moderate(
        &self,
        platform: Platform,
        command: ModerationCommand,
    ) -> Result<Option<String>, BridgeError> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::Moderate {
                platform,
                command,
                reply,
            })
            .await
            .map_err(|_| BridgeError::Unavailable("міст зупинено"))?;
        answer
            .await
            .map_err(|_| BridgeError::Unavailable("міст зупинено"))?
    }

    /// The pictures of the Twitch channel's subscriber badge and of Twitch's role badges.
    ///
    /// # Errors
    /// Fails when Twitch is not linked or refuses.
    pub async fn badge_pictures(&self) -> Result<Vec<BadgeImage>, BridgeError> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::BadgePictures { reply })
            .await
            .map_err(|_| BridgeError::Unavailable("міст зупинено"))?;
        answer
            .await
            .map_err(|_| BridgeError::Unavailable("міст зупинено"))?
    }

    /// Reads the stream key of the streamer's channel, for forwarding the broadcast there.
    ///
    /// # Errors
    /// Fails when the platform is not linked, the account lacks the permission or refuses.
    pub async fn stream_key(&self, platform: Platform) -> Result<IngestKey, BridgeError> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::StreamKey { platform, reply })
            .await
            .map_err(|_| BridgeError::Unavailable("міст зупинено"))?;
        answer
            .await
            .map_err(|_| BridgeError::Unavailable("міст зупинено"))?
    }
}

fn youtube_window() -> SlidingWindow {
    let gap = QuotaBudget::new(YOUTUBE_DAILY_QUOTA, YOUTUBE_RESERVE)
        .relay_interval_ms(YOUTUBE_STREAM_HOURS);
    SlidingWindow::new(1, gap, gap)
}

async fn moderate(
    connectors: &Connectors,
    platform: Platform,
    command: &ModerationCommand,
) -> Result<Option<String>, BridgeError> {
    match platform {
        Platform::Twitch => match &connectors.twitch {
            Some(client) => client.moderate(command).await,
            None => Err(BridgeError::Unavailable("Twitch не підключено")),
        },
        Platform::YouTube => match &connectors.youtube {
            Some(client) => client.moderate(command).await,
            None => Err(BridgeError::Unavailable("YouTube не підключено")),
        },
        Platform::SyrnykCast => Err(BridgeError::Unavailable("сайт модерується напряму")),
    }
}

async fn publish(connectors: &Connectors, line: &Outbound) -> Result<String, BridgeError> {
    let sent = match line.destination {
        Platform::Twitch => {
            let client = connectors
                .twitch
                .as_ref()
                .ok_or(BridgeError::Unavailable("Twitch не підключено"))?;
            client
                .send_message(&line.text, line.reply_to_platform_id.as_deref())
                .await?
        }
        Platform::YouTube => {
            let client = connectors
                .youtube
                .as_ref()
                .ok_or(BridgeError::Unavailable("YouTube не підключено"))?;
            client.send_message(&line.text).await?
        }
        Platform::SyrnykCast => {
            return Err(BridgeError::Unavailable(
                "сайт отримує повідомлення напряму",
            ));
        }
    };
    Ok(sent.platform_message_id)
}

async fn run_loop(
    connectors: Connectors,
    mut inbox: mpsc::Receiver<Command>,
    events: mpsc::Sender<BridgeEvent>,
) {
    let mut twitch = RelayQueue::new(twitch_window(connectors.twitch_bot_is_moderator))
        .with_delay(connectors.twitch_delay_ms);
    let mut youtube = RelayQueue::new(youtube_window()).with_delay(connectors.youtube_delay_ms);
    let mut tick = interval(SEND_TICK);
    loop {
        tokio::select! {
            command = inbox.recv() => match command {
                None => return,
                Some(Command::Relay { author_key, line }) => {
                    let now = u64::try_from(crate::now_ms()).unwrap_or(0);
                    match line.destination {
                        Platform::Twitch if connectors.twitch.is_some() => { twitch.push(&author_key, line, now); }
                        Platform::YouTube if connectors.youtube.is_some() => { youtube.push(&author_key, line, now); }
                        _ => {}
                    }
                }
                Some(Command::Moderate { platform, command, reply }) => {
                    // A slow platform must not hold up relaying to the others.
                    let connectors = connectors.clone();
                    tokio::spawn(async move {
                        // The requester may have left; the action still happened.
                        let _ = reply.send(moderate(&connectors, platform, &command).await);
                    });
                }
                Some(Command::BadgePictures { reply }) => {
                    let connectors = connectors.clone();
                    tokio::spawn(async move {
                        let badges = match &connectors.twitch {
                            Some(client) => client.badge_pictures().await,
                            None => Err(BridgeError::Unavailable("Twitch не підключено")),
                        };
                        // The requester may have left; nothing was changed.
                        let _ = reply.send(badges);
                    });
                }
                Some(Command::StreamKey { platform, reply }) => {
                    let connectors = connectors.clone();
                    tokio::spawn(async move {
                        let key = match platform {
                            Platform::Twitch => match &connectors.twitch {
                                Some(client) => client.stream_key().await,
                                None => Err(BridgeError::Unavailable("Twitch не підключено")),
                            },
                            Platform::YouTube => match &connectors.youtube {
                                Some(client) => client.stream_key().await,
                                None => Err(BridgeError::Unavailable("YouTube не підключено")),
                            },
                            Platform::SyrnykCast => Err(BridgeError::Unavailable("це сам сайт")),
                        };
                        // The requester may have left; nothing was changed.
                        let _ = reply.send(key);
                    });
                }
            },
            _ = tick.tick() => {
                let now = u64::try_from(crate::now_ms()).unwrap_or(0);
                for queue in [&mut twitch, &mut youtube] {
                    if let Some(line) = queue.next_ready(now) {
                        let connectors = connectors.clone();
                        let events = events.clone();
                        tokio::spawn(async move { deliver(connectors, line, events).await });
                    }
                }
            }
        }
    }
}

async fn deliver(connectors: Connectors, line: Outbound, events: mpsc::Sender<BridgeEvent>) {
    match publish(&connectors, &line).await {
        Ok(platform_message_id) => {
            let sent = BridgeEvent::RelaySent {
                source_id: line.source_id,
                platform: line.destination,
                platform_message_id,
            };
            // Only the reply mapping is lost if the server is shutting down.
            let _ = events.send(sent).await;
        }
        Err(error) => tracing::warn!(platform = line.destination.as_str(), %error, "relay failed"),
    }
}
