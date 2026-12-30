//! Exercises the Twitch connector against a local imitation of Helix and EventSub.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, post};
use axum::{Form, Json, Router};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use syrnyk_bridge::engine::{Bridge, Connectors};
use syrnyk_bridge::tokens::{OAuthApp, TokenCell};
use syrnyk_bridge::twitch::{TwitchClient, TwitchConfig};
use syrnyk_bridge::{AccountKind, BridgeEvent, ModerationCommand, OAuthTokens, now_ms};
use tokio::sync::mpsc;
use tokio::time::timeout;

#[derive(Default)]
struct Recorded {
    sent: Vec<Value>,
    bans: Vec<Value>,
    clips: Vec<HashMap<String, String>>,
    subscriptions: Vec<String>,
    refresh_calls: usize,
    /// The secret each refresh carried; a public application sends none.
    refresh_secrets: Vec<Option<String>>,
    unauthorized_once: bool,
}

type Shared = Arc<Mutex<Recorded>>;

async fn send_message(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let auth = headers["authorization"].to_str().unwrap().to_owned();
    let mut state = state.lock().unwrap();
    if !state.unauthorized_once && auth == "Bearer old" {
        state.unauthorized_once = true;
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "expired"})),
        );
    }
    assert_eq!(auth, "Bearer fresh");
    assert_eq!(headers["client-id"], "app");
    state.sent.push(body);
    (
        StatusCode::OK,
        Json(json!({"data": [{"message_id": "sent-1", "is_sent": true, "drop_reason": null}]})),
    )
}

async fn ban(
    State(state): State<Shared>,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> Json<Value> {
    assert_eq!(query["broadcaster_id"], "100");
    assert_eq!(query["moderator_id"], "200");
    state.lock().unwrap().bans.push(body);
    Json(json!({"data": []}))
}

async fn clip(
    State(state): State<Shared>,
    Query(query): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    state.lock().unwrap().clips.push(query);
    (
        StatusCode::ACCEPTED,
        Json(
            json!({"data": [{"id": "SillyClip-1", "edit_url": "https://clips.twitch.tv/SillyClip-1/edit"}]}),
        ),
    )
}

async fn token(
    State(state): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> Json<Value> {
    assert_eq!(form["grant_type"], "refresh_token");
    assert_eq!(form["refresh_token"], "refresh-1");
    let mut state = state.lock().unwrap();
    state.refresh_calls += 1;
    state
        .refresh_secrets
        .push(form.get("client_secret").cloned());
    Json(json!({"access_token": "fresh", "refresh_token": "refresh-2", "expires_in": 14_000}))
}

async fn subscribe(State(state): State<Shared>, Json(body): Json<Value>) -> impl IntoResponse {
    assert_eq!(body["transport"]["session_id"], "session-1");
    state
        .lock()
        .unwrap()
        .subscriptions
        .push(body["type"].as_str().unwrap().to_owned());
    (StatusCode::ACCEPTED, Json(json!({"data": []})))
}

fn envelope(id: &str, kind: &str, subscription: Option<&str>, payload: Value) -> Message {
    let mut metadata = json!({"message_id": id, "message_type": kind, "message_timestamp": "2026-11-18T10:00:00Z"});
    if let Some(subscription) = subscription {
        metadata["subscription_type"] = json!(subscription);
    }
    Message::Text(
        json!({"metadata": metadata, "payload": payload})
            .to_string()
            .into(),
    )
}

async fn eventsub(socket: WebSocketUpgrade) -> impl IntoResponse {
    socket.on_upgrade(|mut socket| async move {
        let welcome = json!({"session": {"id": "session-1", "keepalive_timeout_seconds": 10}});
        socket.send(envelope("w", "session_welcome", None, welcome)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let chat = json!({"event": {
            "chatter_user_id": "7", "chatter_user_name": "Олена", "message_id": "m-1",
            "message": {"text": "привіт"}, "badges": [],
        }});
        // The same notification twice: it must be delivered once.
        for _ in 0..2 {
            socket.send(envelope("n-1", "notification", Some("channel.chat.message"), chat.clone())).await.unwrap();
        }
        let ban = json!({"event": {"user_id": "7", "user_name": "Олена", "reason": "спам", "ends_at": null}});
        socket.send(envelope("n-2", "notification", Some("channel.ban"), ban)).await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
    })
}

async fn start_mock() -> (String, Shared) {
    let state = Shared::default();
    let app = Router::new()
        .route("/helix/chat/messages", post(send_message))
        .route("/helix/moderation/bans", post(ban))
        .route("/helix/clips", post(clip))
        .route("/helix/eventsub/subscriptions", post(subscribe))
        .route("/token", post(token))
        .route("/ws", any(eventsub))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    (address.to_string(), state)
}

fn client(address: &str, events: mpsc::Sender<BridgeEvent>) -> TwitchClient {
    client_with_secret(address, events, "secret")
}

fn client_with_secret(
    address: &str,
    events: mpsc::Sender<BridgeEvent>,
    secret: &str,
) -> TwitchClient {
    let http = reqwest::Client::new();
    let app = OAuthApp {
        client_id: "app".into(),
        client_secret: secret.into(),
        token_url: format!("http://{address}/token"),
    };
    let tokens = OAuthTokens {
        access_token: "old".into(),
        refresh_token: Some("refresh-1".into()),
        expires_at_ms: now_ms() + 3_600_000,
        scopes: Vec::new(),
    };
    let bot = TokenCell::new(AccountKind::TwitchBot, app, http.clone(), tokens, events);
    let config = TwitchConfig {
        client_id: "app".into(),
        broadcaster_id: "100".into(),
        bot_user_id: "200".into(),
        helix_url: format!("http://{address}/helix"),
        eventsub_url: format!("ws://{address}/ws"),
    };
    TwitchClient::new(config, http, bot, None)
}

#[tokio::test]
async fn sending_refreshes_an_expired_token_and_reports_the_new_one() {
    let (address, state) = start_mock().await;
    let (events, mut received) = mpsc::channel(16);
    let twitch = client(&address, events);
    let sent = twitch
        .send_message("[YT] Тарас: привіт", Some("parent"))
        .await
        .unwrap();
    assert_eq!(sent.platform_message_id, "sent-1");
    {
        let state = state.lock().unwrap();
        assert_eq!(state.refresh_calls, 1);
        assert_eq!(state.refresh_secrets, [Some("secret".to_owned())]);
        assert_eq!(state.sent[0]["reply_parent_message_id"], "parent");
        assert_eq!(state.sent[0]["broadcaster_id"], "100");
    }
    let Some(BridgeEvent::TokensRefreshed { tokens, .. }) = received.recv().await else {
        panic!("no token event")
    };
    assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-2"));
    // Debug output must never reveal secrets.
    let shown = format!("{tokens:?}");
    assert!(!shown.contains("refresh-2") && !shown.contains("\"fresh\""));
}

#[tokio::test]
async fn a_public_application_renews_tokens_without_a_secret() {
    let (address, state) = start_mock().await;
    let (events, _received) = mpsc::channel(16);
    // The shared SyrnykCast application on Twitch is public: it has no secret to send.
    let twitch = client_with_secret(&address, events, "");
    twitch.send_message("привіт", None).await.unwrap();
    assert_eq!(state.lock().unwrap().refresh_secrets, [None]);
}

#[tokio::test]
async fn timeouts_are_clamped_to_the_twitch_maximum() {
    let (address, state) = start_mock().await;
    let (events, _received) = mpsc::channel(16);
    let twitch = client(&address, events);
    let command = ModerationCommand::Ban {
        platform_user_id: "7".into(),
        seconds: Some(9_999_999),
        reason: "флуд".into(),
    };
    twitch
        .moderate(&command)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(state.lock().unwrap().bans[0]["data"]["duration"], 1_209_600);
}

#[tokio::test]
async fn a_clip_is_asked_of_twitch_with_its_length_and_answers_its_id() {
    let (address, state) = start_mock().await;
    let (events, _received) = mpsc::channel(16);
    let twitch = client(&address, events);
    let made = twitch
        .moderate(&ModerationCommand::CreateClip { seconds: 45 })
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(made.as_deref(), Some("SillyClip-1"));
    let clips = state.lock().unwrap().clips.clone();
    assert_eq!(clips[0]["broadcaster_id"], "100");
    assert_eq!(clips[0]["duration"], "45");
}

#[tokio::test]
async fn eventsub_subscribes_and_delivers_each_message_once() {
    let (address, state) = start_mock().await;
    let (events, mut received) = mpsc::channel(16);
    let reader = events.clone();
    tokio::spawn(client(&address, events).run(reader));
    let mut chat = 0;
    let mut bans = 0;
    while bans == 0 {
        let event = timeout(Duration::from_secs(5), received.recv())
            .await
            .unwrap()
            .unwrap();
        match event {
            BridgeEvent::Chat { message, .. } => {
                assert_eq!(message.text, "привіт");
                chat += 1;
            }
            BridgeEvent::UserBanned {
                platform_user_id, ..
            } => {
                assert_eq!(platform_user_id, "7");
                bans += 1;
            }
            _ => {}
        }
    }
    assert_eq!(chat, 1);
    let subscriptions = state.lock().unwrap().subscriptions.clone();
    assert_eq!(
        subscriptions,
        [
            "channel.chat.message",
            "channel.chat.message_delete",
            "channel.chat.notification",
            "channel.chat.clear",
            "channel.chat.clear_user_messages"
        ]
    );
}

/// Twitch as it is while nobody writes: it only keeps the connections alive. Counts the open ones.
async fn start_quiet_twitch() -> (String, Arc<AtomicUsize>) {
    let open = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&open);
    let eventsub = move |socket: WebSocketUpgrade| {
        let open = Arc::clone(&counted);
        async move {
            socket.on_upgrade(move |mut socket| async move {
                open.fetch_add(1, Ordering::SeqCst);
                let welcome = json!({"session": {"id": "quiet", "keepalive_timeout_seconds": 10}});
                socket
                    .send(envelope("w", "session_welcome", None, welcome))
                    .await
                    .unwrap();
                while let Some(Ok(_)) = socket.recv().await {}
                open.fetch_sub(1, Ordering::SeqCst);
            })
        }
    };
    let slow_token = || async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        Json(json!({"access_token": "fresh", "refresh_token": "refresh-2", "expires_in": 14_000}))
    };
    let app = Router::new()
        .route(
            "/helix/eventsub/subscriptions",
            post(|| async { StatusCode::ACCEPTED }),
        )
        .route("/token", post(slow_token))
        .route("/ws", any(eventsub));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, open)
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..100 {
        if ready() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("{what}");
}

/// Twitch gives an account three connections. Each saved setting restarts the bridge, so the old
/// connections must not wait for somebody to write in a quiet chat before they close.
#[tokio::test]
async fn a_stopped_bridge_closes_its_connections_though_the_chat_is_quiet() {
    let (address, open) = start_quiet_twitch().await;
    let (events, mut received) = mpsc::channel(16);
    let connectors = Connectors {
        twitch: Some(client(&address, events.clone())),
        ..Connectors::default()
    };
    let bridge = Bridge::start(connectors, events);
    while !matches!(
        timeout(Duration::from_secs(5), received.recv())
            .await
            .unwrap()
            .unwrap(),
        BridgeEvent::Connection {
            connected: true,
            ..
        }
    ) {}
    until("no connection", || open.load(Ordering::SeqCst) == 1).await;
    drop(bridge);
    drop(received);
    until("the connection stayed", || open.load(Ordering::SeqCst) == 0).await;
}

/// The shared application's refresh token works once: a restart in the middle of a renewal must
/// neither lose the new one nor renew again with the old one.
#[tokio::test]
async fn a_renewal_under_way_is_saved_before_the_bridge_stops() {
    let (address, _open) = start_quiet_twitch().await;
    let (events, mut received) = mpsc::channel(16);
    let app = OAuthApp {
        client_id: "app".into(),
        client_secret: String::new(),
        token_url: format!("http://{address}/token"),
    };
    let expired = OAuthTokens {
        access_token: "old".into(),
        refresh_token: Some("refresh-1".into()),
        expires_at_ms: 0,
        scopes: Vec::new(),
    };
    let cell = TokenCell::new(
        AccountKind::TwitchBot,
        app,
        reqwest::Client::new(),
        expired,
        events,
    );
    let renewing = tokio::spawn({
        let cell = cell.clone();
        async move { cell.access_token().await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    cell.retire().await;
    let BridgeEvent::TokensRefreshed { tokens, .. } = received.try_recv().unwrap() else {
        panic!("the new tokens were not announced");
    };
    assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-2"));
    assert_eq!(renewing.await.unwrap().unwrap(), "fresh");
    assert_eq!(cell.access_token().await.unwrap(), "fresh");
    assert!(cell.renew_after_rejection("fresh").await.is_err());
}
