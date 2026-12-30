//! Accounts linked for the bot, and starting the platform bridge from them.

use crate::app::{App, AppError};
use crate::oauth::{ProviderKeys, provider_keys};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;
use std::sync::PoisonError;
use std::time::Duration;
use syrnyk_bridge::engine::{Bridge, Connectors};
use syrnyk_bridge::tokens::{OAuthApp, TokenCell};
use syrnyk_bridge::twitch::{TwitchClient, TwitchConfig};
use syrnyk_bridge::youtube::{YouTubeClient, YouTubeConfig};
use syrnyk_bridge::{AccountKind, BridgeEvent, OAuthTokens};
use syrnyk_core::chat::Platform;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// Bridge events waiting to be processed.
const EVENT_BUFFER: usize = 1_024;

/// A linked platform account.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkedAccount {
    /// Platform account id.
    pub user_id: String,
    /// Name shown on the settings page.
    pub login: String,
    /// Stored tokens.
    pub tokens: OAuthTokens,
    /// Client id of the public application that issued the tokens, when it is not the site's own
    /// (the shared SyrnykCast application on Twitch, linked with a code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issued_to: Option<String>,
}

impl fmt::Debug for LinkedAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LinkedAccount")
            .field("user_id", &self.user_id)
            .field("login", &self.login)
            .finish()
    }
}

/// Storage key of an account.
#[must_use]
pub fn account_key(kind: AccountKind) -> String {
    let name = match kind {
        AccountKind::TwitchBot => "twitch_bot",
        AccountKind::TwitchBroadcaster => "twitch_broadcaster",
        AccountKind::YouTubeBot => "youtube_bot",
    };
    format!("account:{name}")
}

/// Parses the purpose stored with a linking flow.
#[must_use]
pub fn account_for_purpose(purpose: &str) -> Option<AccountKind> {
    match purpose {
        "bot:twitch_bot" => Some(AccountKind::TwitchBot),
        "bot:twitch_broadcaster" => Some(AccountKind::TwitchBroadcaster),
        "bot:youtube_bot" => Some(AccountKind::YouTubeBot),
        _ => None,
    }
}

/// Loads a linked account.
pub async fn load_account(app: &App, kind: AccountKind) -> Result<Option<LinkedAccount>, AppError> {
    app.load_secret(account_key(kind)).await
}

/// Saves renewed tokens right away; Twitch refresh tokens cannot be used twice. The last renewal of a
/// bridge that is being replaced may come after another account was linked: that one is left alone.
pub async fn save_tokens(
    app: &App,
    kind: AccountKind,
    replaced: &OAuthTokens,
    tokens: OAuthTokens,
) -> Result<(), AppError> {
    if let Some(mut account) = load_account(app, kind).await?
        && account.tokens.refresh_token == replaced.refresh_token
    {
        account.tokens = tokens;
        app.save_secret(account_key(kind), &account).await?;
    }
    Ok(())
}

fn cell(
    kind: AccountKind,
    keys: &ProviderKeys,
    token_url: String,
    http: &reqwest::Client,
    tokens: OAuthTokens,
    events: &mpsc::Sender<BridgeEvent>,
) -> TokenCell {
    let oauth = OAuthApp {
        client_id: keys.client_id.clone(),
        client_secret: keys.client_secret.clone(),
        token_url,
    };
    TokenCell::new(kind, oauth, http.clone(), tokens, events.clone())
}

/// Shown when the bot and the channel came through different Twitch applications: every Twitch
/// request carries one application's id, and a token of another application is refused.
const MIXED_TWITCH_APPS: &str = "Бот і канал підключено різними способами (кодом і через власний застосунок сайту). Відключіть одного й підключіть так само, як іншого.";

/// The Twitch application whose tokens the bot and the channel hold: the shared public one for
/// accounts linked with a code, otherwise the site's own keys.
async fn twitch_keys(
    app: &App,
    bot: &LinkedAccount,
    broadcaster: &LinkedAccount,
) -> Result<Option<ProviderKeys>, AppError> {
    if bot.issued_to != broadcaster.issued_to {
        app.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(Platform::Twitch, (false, MIXED_TWITCH_APPS.to_owned()));
        return Ok(None);
    }
    if let Some(client_id) = &bot.issued_to {
        return Ok(Some(ProviderKeys {
            client_id: client_id.clone(),
            ..ProviderKeys::default()
        }));
    }
    provider_keys(app, "twitch").await
}

async fn twitch_client(
    app: &App,
    events: &mpsc::Sender<BridgeEvent>,
) -> Result<Option<TwitchClient>, AppError> {
    let bot = load_account(app, AccountKind::TwitchBot).await?;
    let broadcaster = load_account(app, AccountKind::TwitchBroadcaster).await?;
    let (Some(bot), Some(broadcaster)) = (bot, broadcaster) else {
        return Ok(None);
    };
    let Some(keys) = twitch_keys(app, &bot, &broadcaster).await? else {
        return Ok(None);
    };
    let token_url = format!("{}/token", app.endpoints.twitch_id);
    let bot_cell = cell(
        AccountKind::TwitchBot,
        &keys,
        token_url.clone(),
        &app.http,
        bot.tokens,
        events,
    );
    let streamer_cell = cell(
        AccountKind::TwitchBroadcaster,
        &keys,
        token_url,
        &app.http,
        broadcaster.tokens,
        events,
    );
    let config = TwitchConfig {
        client_id: keys.client_id,
        broadcaster_id: broadcaster.user_id,
        bot_user_id: bot.user_id,
        helix_url: app.endpoints.twitch_api.clone(),
        eventsub_url: app.endpoints.twitch_eventsub.clone(),
    };
    Ok(Some(TwitchClient::new(
        config,
        app.http.clone(),
        bot_cell,
        Some(streamer_cell),
    )))
}

async fn youtube_client(
    app: &App,
    events: &mpsc::Sender<BridgeEvent>,
) -> Result<Option<YouTubeClient>, AppError> {
    let keys = provider_keys(app, "youtube").await?;
    let account = load_account(app, AccountKind::YouTubeBot).await?;
    let (Some(keys), Some(account)) = (keys, account) else {
        return Ok(None);
    };
    let token = cell(
        AccountKind::YouTubeBot,
        &keys,
        app.endpoints.google_token.clone(),
        &app.http,
        account.tokens,
        events,
    );
    let config = YouTubeConfig {
        data_api_url: app.endpoints.youtube_api.clone(),
        grpc_url: app.endpoints.youtube_grpc.clone(),
        ..YouTubeConfig::default()
    };
    Ok(Some(YouTubeClient::new(config, app.http.clone(), token)))
}

/// Keys of sign-in services the bridge itself uses. Saving the keys of any other service must not
/// restart it: a restart reconnects to Twitch and YouTube, and chat written meanwhile is missed.
const BRIDGE_PROVIDERS: [&str; 2] = ["twitch", "youtube"];

/// Whether the bridge depends on this sign-in service's keys.
#[must_use]
pub fn uses_provider(id: &str) -> bool {
    BRIDGE_PROVIDERS.contains(&id)
}

/// Learns which platform accounts are the channel's own bot, so the chat can show their lines
/// under the bot's name from the settings.
async fn remember_own_bots(app: &App) -> Result<(), AppError> {
    let mut bots = std::collections::HashMap::new();
    for (platform, kind) in [
        (Platform::Twitch, AccountKind::TwitchBot),
        (Platform::YouTube, AccountKind::YouTubeBot),
    ] {
        if let Some(account) = load_account(app, kind).await? {
            bots.insert(platform, account.user_id);
        }
    }
    *app.own_bots.lock().unwrap_or_else(PoisonError::into_inner) = bots;
    Ok(())
}

/// The task that takes the bridge's events, and the way to end it.
pub struct BridgeTask {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

/// How long the old bridge may take to save what it still holds: a token being renewed waits for the
/// platform's answer at most as long as any request of the server.
const STOP_WITHIN: Duration = Duration::from_secs(16);

/// Stops the running bridge. The tokens it is renewing are saved first, since a refresh token may
/// work only once, and its connections to the platforms close at once.
pub async fn stop_bridge(app: &App) {
    let bridge = app
        .bridge
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let task = app
        .bridge_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(bridge) = bridge
        && timeout(STOP_WITHIN, bridge.retire()).await.is_err()
    {
        tracing::warn!("a platform did not answer in time while its account's token was renewed");
    }
    if let Some(BridgeTask { stop, mut task }) = task {
        // The task may have ended already.
        let _ = stop.send(());
        if timeout(STOP_WITHIN, &mut task).await.is_err() {
            task.abort();
        }
    }
}

/// Starts, or restarts, the bridge with the current accounts.
pub async fn restart_bridge(app: &Arc<App>) -> Result<(), AppError> {
    let _turn = app.bridge_turn.lock().await;
    stop_bridge(app).await;
    app.connections
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    remember_own_bots(app).await?;
    let (events, mut inbox) = mpsc::channel(EVENT_BUFFER);
    let twitch = twitch_client(app, &events).await?;
    let youtube = youtube_client(app, &events).await?;
    if twitch.is_none() && youtube.is_none() {
        return Ok(());
    }
    // Follows that came while the site was off arrive as if Twitch had sent them (В-481).
    let catch_up = twitch.clone().map(|client| (client, events.clone()));
    let site = app.site();
    let connectors = Connectors {
        twitch,
        youtube,
        twitch_bot_is_moderator: site.twitch_bot_is_moderator,
        twitch_delay_ms: site.relay.delay_ms(Platform::Twitch),
        youtube_delay_ms: site.relay.delay_ms(Platform::YouTube),
    };
    let bridge = Bridge::start(connectors, events);
    *app.bridge.write().unwrap_or_else(PoisonError::into_inner) = Some(bridge);
    let worker = Arc::clone(app);
    let (stop, mut stopped) = oneshot::channel();
    let task = tokio::spawn(async move {
        loop {
            let event = tokio::select! {
                event = inbox.recv() => event,
                // What has already come is still taken; the connectors stop on the closed door.
                _ = &mut stopped, if !inbox.is_closed() => {
                    inbox.close();
                    continue;
                }
            };
            let Some(event) = event else { return };
            if let Err(error) = crate::chat::handle_bridge_event(&worker, event).await {
                tracing::error!(%error, "bridge event failed");
            }
        }
    });
    *app.bridge_task
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(BridgeTask { stop, task });
    if let Some((client, sender)) = catch_up {
        tokio::spawn(catch_up_follows(Arc::clone(app), client, sender));
    }
    // The channel's subscriber badges, for the site's chat.
    let badges = Arc::clone(app);
    tokio::spawn(async move { crate::platform_badges::refresh(&badges).await });
    Ok(())
}

/// Reads the Twitch follows that came after the newest one the site has stored and hands them on
/// like live ones. A site that never stored a Twitch follow has no point to start from and reads
/// nothing, so linking a channel does not flood the chat with its whole history. A follow already
/// stored is stored once, so a restart of the connectors repeats nothing.
async fn catch_up_follows(app: Arc<App>, client: TwitchClient, events: mpsc::Sender<BridgeEvent>) {
    let newest: Result<Option<i64>, _> = app
        .db
        .run(|db| {
            db.query_row(
                "SELECT MAX(sent_at) FROM messages WHERE platform = 'twitch' AND notice IS NOT NULL
                   AND json_extract(notice, '$.kind') = 'follow'",
                [],
                |row| row.get(0),
            )
        })
        .await;
    let since = match newest {
        Ok(Some(since)) => since,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "the newest Twitch follow could not be read");
            return;
        }
    };
    match client.follows_since(since).await {
        Ok(found) => {
            for event in found {
                if events.send(event).await.is_err() {
                    return;
                }
            }
        }
        Err(error) => tracing::warn!(%error, "missed Twitch follows could not be read"),
    }
}
