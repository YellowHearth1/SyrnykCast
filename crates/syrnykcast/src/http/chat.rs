//! Chat WebSocket, history and moderation endpoints.

use super::{
    ApiError, ApiResult, Peer, client_ip, current_viewer, limit, require_permission, require_viewer,
};
use crate::action_log::{self, Group};
use crate::app::{App, ServerEvent};
use crate::chat::{self, ChatRefusal, ChatView};
use crate::filter_queue::{self, CatchReason, Decision};
use crate::moderation::{self, SanctionKind, SanctionRequest, Target};
use crate::obs_pages::{Page, Screen};
use crate::people::{self, Viewer};
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use futures_util::stream::{SplitSink, SplitStream};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_core::chat::Platform;
use syrnyk_core::pacing::SlidingWindow;
use syrnyk_core::roles::Permission;
use tokio::sync::broadcast::error::RecvError;

/// How often an open connection of a signed-in person looks at its session by itself: for a session
/// that ran out or was ended from the command line, which nothing here announces.
const SESSION_CHECK: Duration = Duration::from_secs(45);
/// The closing code for a page whose session has ended.
const SIGNED_OUT: u16 = 4001;

/// Largest chat frame from a browser: the longest message the site allows (2000 characters,
/// at most `chat_guard::MAX_BYTES`) with room for the JSON around it.
const MAX_FRAME_BYTES: usize = 24 * 1024;

/// Room each chat socket keeps for reading. The library's 128 KiB is filled with zeros on the
/// first read, so a thousand viewers held over 100 MiB for messages of a few hundred bytes; a
/// larger frame still gets the room it needs.
pub(crate) const READ_BUFFER_BYTES: usize = 4 * 1024;
/// Open chat connections from one address: a family or a dormitory behind one router with many
/// tabs stays well below this, and one stranger cannot hold thousands.
const SOCKETS_PER_ADDRESS: u32 = 40;
/// Open chat connections in all; a small server would run out of memory long before this.
const SOCKETS_IN_ALL: usize = 50_000;
/// Keeps connections alive through proxies and mobile networks.
const PING_INTERVAL: Duration = Duration::from_secs(25);
/// Frames one connection may send in [`FRAME_WINDOW_MS`]. A person writes far fewer: the chat
/// takes five messages in five seconds (В-710).
const FRAME_BUDGET: usize = 20;
const FRAME_WINDOW_MS: u64 = 10_000;
/// Frames past the budget before the connection is closed; the page reconnects by itself.
const MAX_FRAMES_OVER: usize = 50;

/// What to do with a frame from the browser (В-710): a flood is answered once and then dropped
/// without touching the database, and a connection that keeps flooding is closed.
#[derive(Debug, PartialEq, Eq)]
enum Admission {
    Handle,
    Warn,
    Drop,
    Close,
}

struct FrameGate {
    window: SlidingWindow,
    over: usize,
}

impl FrameGate {
    fn new() -> Self {
        Self {
            window: SlidingWindow::new(FRAME_BUDGET, FRAME_WINDOW_MS, 0),
            over: 0,
        }
    }

    fn admit(&mut self, now_ms: u64) -> Admission {
        if self.window.try_acquire(now_ms) {
            self.over = 0;
            return Admission::Handle;
        }
        self.over += 1;
        match self.over {
            1 => Admission::Warn,
            over if over > MAX_FRAMES_OVER => Admission::Close,
            _ => Admission::Drop,
        }
    }
}

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/ws", get(websocket))
        .route("/api/v1/chat/history", get(history))
        .route("/api/v1/chat/limits", get(limits))
        .route(
            "/api/v1/mod/sanctions",
            get(list_sanctions).post(create_sanction),
        )
        .route("/api/v1/mod/sanctions/{id}/lift", post(lift_sanction))
        .route("/api/v1/mod/messages/{id}", delete(delete_message))
        .route("/api/v1/chat/messages/{id}/complaint", post(complain))
        .route(
            "/api/v1/mod/sticker-bans",
            get(sticker_bans).post(ban_sticker),
        )
        .route("/api/v1/mod/sticker-bans/{id}", delete(lift_sticker_ban))
        .route("/api/v1/mod/audit", get(audit_log))
        .route("/api/v1/mod/filter-queue", get(filter_queue_list))
        .route("/api/v1/mod/hidden-follow-names", get(hidden_follow_names))
        .route("/api/v1/mod/filter-queue/{id}", post(filter_queue_decide))
        .route(
            "/api/v1/mod/filter-immunity",
            get(immunity_list).delete(immunity_revoke),
        )
        .route(
            "/api/v1/mod/language-allowlist",
            get(allowlist).post(allow_person).delete(disallow_person),
        )
}

fn is_staff(viewer: Option<&Viewer>) -> bool {
    viewer.is_some_and(|viewer| viewer.can(Permission::DeleteMessages))
}

/// What the message field needs to know before sending (В-700).
async fn limits(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({ "max_message_chars": app.site().max_message_chars }))
}

#[derive(Deserialize)]
struct HistoryQuery {
    limit: Option<u32>,
}

async fn history(
    State(app): State<Arc<App>>,
    Query(query): Query<HistoryQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ChatView>>> {
    let viewer = current_viewer(&app, &headers).await?;
    Ok(Json(
        chat::history(&app, query.limit.unwrap_or(100), is_staff(viewer.as_ref())).await?,
    ))
}

async fn websocket(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    limit(&app, "ws", client_ip(&app, &headers, peer.0), 60, 60_000)?;
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    if origin.is_some_and(|origin| origin != super::local::request_origin(&app)) {
        return Err(ApiError::Forbidden);
    }
    let signed = current_viewer(&app, &headers).await?.map(|viewer| Signed {
        viewer,
        session: super::session_hash(&app, &headers),
    });
    let slot =
        SocketSlot::take(&app, client_ip(&app, &headers, peer.0)).ok_or(ApiError::TooMany)?;
    // Both limits: one frame is read whole before the message limit is looked at, and the
    // library lets a frame be 16 MiB.
    Ok(upgrade
        .max_message_size(MAX_FRAME_BYTES)
        .max_frame_size(MAX_FRAME_BYTES)
        .read_buffer_size(READ_BUFFER_BYTES)
        .on_upgrade(move |socket| async move {
            crate::one_request::alone(run_socket(Arc::clone(&app), socket, signed, slot.address))
                .await;
            drop(slot);
        })
        .into_response())
}

/// Open chat connections: all of them together, and from each address.
pub type OpenSockets = (usize, HashMap<IpAddr, u32>);

/// Counts one more connection from `address`, unless that address or the server has as many as
/// it may.
fn take_place(open: &mut OpenSockets, address: IpAddr) -> bool {
    let address = syrnyk_media::address_group(address);
    let (total, each) = open;
    let count = each.entry(address).or_default();
    // Behind a local reverse proxy that the configuration does not name, every viewer comes from
    // one home-network address.
    let crowded = *count >= SOCKETS_PER_ADDRESS && !syrnyk_media::home_network(address);
    if crowded || *total >= SOCKETS_IN_ALL {
        if *count == 0 {
            each.remove(&address);
        }
        return false;
    }
    *count += 1;
    *total += 1;
    true
}

/// Forgets one connection from `address`.
fn free_place(open: &mut OpenSockets, address: IpAddr) {
    let address = syrnyk_media::address_group(address);
    let (total, each) = open;
    if let Some(count) = each.get_mut(&address) {
        *count -= 1;
        *total -= 1;
        if *count == 0 {
            each.remove(&address);
        }
    }
}

/// One open chat connection counted against its address until it closes.
struct SocketSlot {
    app: Arc<App>,
    address: IpAddr,
}

impl SocketSlot {
    fn take(app: &Arc<App>, address: IpAddr) -> Option<Self> {
        let mut open = app
            .chat_sockets
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        take_place(&mut open, address).then(|| Self {
            app: Arc::clone(app),
            address,
        })
    }
}

impl Drop for SocketSlot {
    fn drop(&mut self) {
        let mut open = self
            .app
            .chat_sockets
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        free_place(&mut open, self.address);
    }
}

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum ClientFrame {
    Send {
        text: String,
        reply_to: Option<String>,
    },
    /// The page doubts that its connection is alive and asks for an answer.
    Beat,
    /// A page for OBS says which it is, for the panel.
    Here { pages: Vec<Page>, obs: bool },
}

fn event_visible(event: &ServerEvent, staff: bool, viewer_id: Option<&str>) -> bool {
    match event {
        // A streak is the viewer's own business, like Twitch, where sharing it is their choice.
        ServerEvent::WatchStreak { notice } => viewer_id == Some(notice.person_id.as_str()),
        ServerEvent::AdmissionDecided { person_id } => viewer_id == Some(person_id.as_str()),
        ServerEvent::Message { message } => staff || !message.hidden,
        ServerEvent::Connection { .. }
        | ServerEvent::RedemptionStatus { .. }
        | ServerEvent::FilterQueue { .. }
        | ServerEvent::AdmissionQueue { .. }
        | ServerEvent::BanEvasion { .. }
        | ServerEvent::AppPairs { .. }
        | ServerEvent::ObsDoor { .. }
        | ServerEvent::FollowNameHidden { .. } => staff,
        ServerEvent::Deleted { .. }
        | ServerEvent::StickersBanned { .. }
        | ServerEvent::UserCleared { .. }
        | ServerEvent::PlatformCleared { .. }
        | ServerEvent::Status { .. }
        | ServerEvent::Redemption { .. }
        | ServerEvent::RewardsChanged
        | ServerEvent::Tomato { .. }
        | ServerEvent::TomatoesChanged
        | ServerEvent::Speak { .. }
        | ServerEvent::SpeakSkip
        | ServerEvent::ChannelGoalsChanged
        | ServerEvent::FundGoalChanged
        | ServerEvent::AchievementEarned { .. }
        | ServerEvent::AchievementsChanged
        // The alert overlay in OBS listens without signing in; a test alert holds no names.
        | ServerEvent::AlertsChanged
        | ServerEvent::AlertTest { .. }
        // The chat overlay listens the same way; samples hold no real names either.
        | ServerEvent::ChatOverlayChanged
        | ServerEvent::ChatOverlayTest
        // So does the scene for OBS: only places of its elements changed.
        | ServerEvent::SceneChanged
        // The request queue is public: the player in OBS and every viewer show it.
        | ServerEvent::RequestsChanged
        | ServerEvent::CinemaChanged
        | ServerEvent::VotesChanged
        // Whether the site is free is public: every page shows it.
        | ServerEvent::FreeSiteChanged { .. }
        | ServerEvent::LinkPreview { .. }
        | ServerEvent::FriendCard { .. } => true,
    }
}

/// Counts a signed-in page as watching while its socket is open, for points.
struct Watching<'a> {
    app: &'a App,
    person_id: Option<String>,
}

impl<'a> Watching<'a> {
    fn start(app: &'a App, viewer: Option<&Viewer>) -> Self {
        let person_id = viewer.map(|viewer| viewer.id.clone());
        if let Some(id) = &person_id {
            crate::rewards::watcher_joined(app, id);
        }
        Self { app, person_id }
    }
}

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        if let Some(id) = &self.person_id {
            crate::rewards::watcher_left(self.app, id);
        }
    }
}

/// What the server tells the one person whose frame it handled.
enum Reply {
    /// The message is in the chat. The page learns from this, or from another answer, that what it
    /// sent arrived; without one it gives the text back to its writer (`steady-socket.js`).
    Sent,
    /// The server is there, and the time by its clock.
    Beat,
    /// Something did not work.
    Error(String),
    /// Good news, such as a chat command that worked.
    Notice(String),
    /// «!кліп» started a clip for this person (В-126); the page follows it to the download link.
    Clip {
        /// The clip job.
        id: u64,
        /// Its length.
        seconds: u32,
    },
}

/// A chat command such as `/ban` from a moderator, or `None` when the text is an ordinary message.
async fn chat_command(app: &App, viewer: &Viewer, text: &str) -> Option<Reply> {
    if !text.starts_with('/') {
        return None;
    }
    match crate::slash_commands::run(app, viewer, text).await {
        Ok(Some(crate::slash_commands::Answer::Done(done))) => Some(Reply::Notice(done)),
        Ok(Some(crate::slash_commands::Answer::Refused(why))) => Some(Reply::Error(why)),
        Ok(None) => None,
        Err(error) => {
            tracing::error!(%error, "chat command failed");
            Some(Reply::Error("Не вдалося виконати команду.".into()))
        }
    }
}

/// The person behind a chat connection and the session their page came with.
struct Signed {
    viewer: Viewer,
    session: String,
}

impl Signed {
    /// Reads the person again through their session: roles may change during a long connection, and
    /// the session may have ended, then it is `false`. A busy database changes nothing.
    async fn refresh(&mut self, app: &App) -> bool {
        match people::viewer_for_hash(app, self.session.clone()).await {
            Ok(Some(viewer)) => {
                self.viewer = viewer;
                true
            }
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(%error, "could not look at a chat connection's session");
                true
            }
        }
    }
}

async fn handle_frame(
    app: &Arc<App>,
    signed: Option<&Signed>,
    screen: &Screen<'_>,
    text: &str,
) -> Reply {
    let refuse = |text: &str| Reply::Error(text.to_owned());
    let (text, reply_to) = match serde_json::from_str(text) {
        Ok(ClientFrame::Send { text, reply_to }) => (text, reply_to),
        Ok(ClientFrame::Beat) => return Reply::Beat,
        Ok(ClientFrame::Here { pages, obs }) => {
            screen.shows(pages, obs);
            return Reply::Beat;
        }
        Err(_) => return refuse("Некоректне повідомлення."),
    };
    let Some(signed) = signed else {
        return refuse("Щоб писати в чат, увійдіть.");
    };
    // Through the session and not by the person's id: a page whose session was ended elsewhere
    // must not go on writing under their name. Roles are read again for each message as well.
    let current = match people::viewer_for_hash(app, signed.session.clone()).await {
        Ok(Some(current)) => current,
        _ => return refuse("Сеанс більше не дійсний."),
    };
    if let Some(reply) = chat_command(app, &current, &text).await {
        return reply;
    }
    if let Some(asked) = crate::chat_clip::parse(&text) {
        return match asked {
            Err(usage) => Reply::Error(usage),
            Ok(seconds) => match crate::chat_clip::run(app, &current.id, seconds).await {
                crate::chat_clip::Answer::Started { id, seconds } => Reply::Clip { id, seconds },
                crate::chat_clip::Answer::Refused(why) => Reply::Error(why),
            },
        };
    }
    match chat::post_local(app, &current, &text, reply_to).await {
        Ok(()) => Reply::Sent,
        Err(ChatRefusal::Internal(error)) => {
            tracing::error!(%error, "chat message failed");
            refuse("Не вдалося надіслати повідомлення.")
        }
        Err(refusal) => Reply::Error(refusal.to_string()),
    }
}

/// The word that the site is there.
fn beat() -> Value {
    json!({ "t": "beat", "at": syrnyk_bridge::now_ms() })
}

/// How long a page has to answer the last frame.
const GOODBYE: Duration = Duration::from_secs(2);

/// Closes the connection so that the page learns why. Dropping it while something the page sent is
/// still unread resets it, and then the reason can be lost on the way.
async fn say_goodbye(
    mut sender: SplitSink<WebSocket, Message>,
    mut receiver: SplitStream<WebSocket>,
    code: u16,
    reason: &'static str,
) {
    let close = CloseFrame {
        code,
        reason: reason.into(),
    };
    if super::deliver(&mut sender, Message::Close(Some(close))).await {
        let answer = async { while let Some(Ok(_)) = receiver.next().await {} };
        let _ = tokio::time::timeout(GOODBYE, answer).await;
    }
}

async fn run_socket(app: Arc<App>, socket: WebSocket, mut signed: Option<Signed>, address: IpAddr) {
    let mut staff = is_staff(signed.as_ref().map(|signed| &signed.viewer));
    let _watching = Watching::start(&app, signed.as_ref().map(|signed| &signed.viewer));
    let screen = Screen::new(&app.obs_pages, address);
    let mut changes = app.rights_changed.subscribe();
    let mut looked = tokio::time::Instant::now();
    let mut events = app.events.subscribe();
    let (mut sender, mut receiver) = socket.split();
    let status = ServerEvent::Status {
        status: crate::lifecycle::public_status(&app),
    };
    if let Ok(text) = serde_json::to_string(&status)
        && !super::deliver(&mut sender, Message::Text(text.into())).await
    {
        return;
    }
    if let Some(trouble) = app.obs_door.now().filter(|_| staff) {
        let told = ServerEvent::ObsDoor {
            trouble: Some(trouble),
        };
        if let Ok(text) = serde_json::to_string(&told)
            && !super::deliver(&mut sender, Message::Text(text.into())).await
        {
            return;
        }
    }
    let mut ping = tokio::time::interval(PING_INTERVAL);
    let mut gate = FrameGate::new();
    let mut heard = tokio::time::Instant::now();
    loop {
        let mut look = false;
        tokio::select! {
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    heard = tokio::time::Instant::now();
                    let now = u64::try_from(syrnyk_bridge::now_ms()).unwrap_or(0);
                    let reply = match gate.admit(now) {
                        Admission::Handle => {
                            Some(handle_frame(&app, signed.as_ref(), &screen, text.as_str()).await)
                        }
                        Admission::Warn => Some(Reply::Error(ChatRefusal::TooFast.to_string())),
                        Admission::Drop => None,
                        Admission::Close => {
                            tracing::info!("chat connection closed for flooding");
                            return say_goodbye(sender, receiver, 1008, "flood").await;
                        }
                    };
                    if let Some(reply) = reply {
                        let frame = match reply {
                            Reply::Sent => json!({ "t": "sent" }),
                            Reply::Beat => beat(),
                            Reply::Error(message) => json!({ "t": "error", "message": message }),
                            Reply::Notice(message) => json!({ "t": "notice", "message": message }),
                            Reply::Clip { id, seconds } => json!({ "t": "clip_started", "id": id, "seconds": seconds }),
                        }
                        .to_string();
                        if !super::deliver(&mut sender, Message::Text(frame.into())).await {
                            return;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                // Pongs to the pings below, among others: the page is still there.
                Some(Ok(_)) => heard = tokio::time::Instant::now(),
            },
            event = events.recv() => match event {
                Ok(published) => {
                    if !event_visible(published.event(), staff, signed.as_ref().map(|signed| signed.viewer.id.as_str())) {
                        continue;
                    }
                    let Some(frame) = published.frame() else { continue };
                    if !super::deliver(&mut sender, Message::Text(frame)).await {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    // The browser reloads history after reconnecting.
                    return say_goodbye(sender, receiver, 4000, "lagged").await;
                }
                Err(RecvError::Closed) => return,
            },
            _ = ping.tick() => {
                // A browser answers every ping, even in a background tab; three unanswered ones
                // mean the connection is gone, though no one closed it.
                // Its own scripts never see a ping, so the page is told as well that the site is there:
                // a connection that died without a word looks open to it (`steady-socket.js`). The
                // time tells it from when on it missed messages.
                let beat = beat().to_string();
                if heard.elapsed() > PING_INTERVAL * 3
                    || !super::deliver(&mut sender, Message::Ping(Vec::new().into())).await
                    || !super::deliver(&mut sender, Message::Text(beat.into())).await
                {
                    return;
                }
                look = looked.elapsed() >= SESSION_CHECK;
            }
            change = changes.recv(), if signed.is_some() => match change {
                Ok(person) => look = signed.as_ref().is_some_and(|signed| signed.viewer.id == person),
                // Which people the missed ones were is not known.
                Err(RecvError::Lagged(_)) => look = true,
                Err(RecvError::Closed) => return,
            },
        }
        if look && let Some(signed) = &mut signed {
            looked = tokio::time::Instant::now();
            if !signed.refresh(&app).await {
                return say_goodbye(sender, receiver, SIGNED_OUT, "signed out").await;
            }
            staff = is_staff(Some(&signed.viewer));
        }
    }
}

#[derive(Deserialize)]
struct SanctionBody {
    target: Target,
    #[serde(flatten)]
    kind: SanctionKind,
    #[serde(default)]
    reason: String,
    platforms: Option<Vec<Platform>>,
    /// With a ban: hide all of the person's messages, not only the last hour (В-772).
    #[serde(default)]
    delete_all: bool,
}

async fn create_sanction(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<SanctionBody>,
) -> ApiResult<Json<Value>> {
    let needed = match body.kind {
        SanctionKind::Ban => Permission::Ban,
        SanctionKind::Timeout { .. } => Permission::Timeout,
    };
    let actor = require_permission(&app, &headers, needed).await?;
    if !moderation::may_target(&app, &actor, &body.target).await? {
        return Err(ApiError::BadRequest("Цю особу не можна покарати.".into()));
    }
    let delete_all = body.delete_all && matches!(body.kind, SanctionKind::Ban);
    let target = body.target.clone();
    let request = SanctionRequest {
        target: body.target,
        kind: body.kind,
        reason: body.reason,
        platforms: body.platforms.unwrap_or_else(|| Platform::ALL.to_vec()),
    };
    let outcome = moderation::apply(&app, &actor.display_name, request, "manual").await?;
    if delete_all {
        let hidden = moderation::clear_history(&app, &target).await?;
        app.audit(
            &actor.display_name,
            "delete_all_messages",
            &outcome.id,
            &hidden.to_string(),
        )
        .await?;
    }
    Ok(Json(serde_json::to_value(outcome)?))
}

async fn list_sanctions(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::LiftSanctions).await?;
    Ok(Json(serde_json::to_value(moderation::active(&app).await?)?))
}

async fn lift_sanction(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::LiftSanctions).await?;
    let results = moderation::lift(&app, &actor.display_name, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(json!({ "results": results })))
}

async fn delete_message(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let note = moderation::delete_message(&app, &actor.display_name, id.clone())
        .await?
        .ok_or(ApiError::NotFound)?;
    crate::complaints::settled_by_deletion(&app, &actor.display_name, id).await?;
    Ok(Json(json!({ "note": note })))
}

#[derive(Deserialize)]
struct StickerBanRequest {
    message_id: String,
    #[serde(default)]
    whole_pack: bool,
    #[serde(default)]
    reason: String,
}

/// «Заборонити наліпку» or «Заборонити набір» from a message in the chat (В-771).
async fn ban_sticker(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<StickerBanRequest>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let ban = crate::sticker_bans::ban_from_message(
        &app,
        &actor.display_name,
        body.message_id,
        body.whole_pack,
        &body.reason,
    )
    .await
    .map_err(|error| match error {
        crate::sticker_bans::BanError::App(error) => error.into(),
        other => ApiError::BadRequest(other.to_string()),
    })?;
    Ok(Json(json!({ "ban": ban })))
}

/// The list «Заборонені набори».
async fn sticker_bans(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    Ok(Json(
        json!({ "bans": crate::sticker_bans::list(&app).await? }),
    ))
}

/// «Скасувати» a ban.
async fn lift_sticker_ban(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    if !crate::sticker_bans::lift(&app, &actor.display_name, id).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct QueueQuery {
    #[serde(default)]
    all: bool,
}

async fn filter_queue_list(
    State(app): State<Arc<App>>,
    Query(query): Query<QueueQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let items = filter_queue::list(&app, query.all).await?;
    let open = filter_queue::open_count(&app).await?;
    Ok(Json(json!({ "open": open, "items": items })))
}

/// Follows the bot thanked without the name, newest first (В-692).
async fn hidden_follow_names(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<crate::follow_thanks::HiddenFollow>>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    Ok(Json(crate::follow_thanks::recent_hidden(&app)))
}

async fn filter_queue_decide(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(decision): Json<Decision>,
) -> ApiResult<Json<Value>> {
    let entry = filter_queue::get(&app, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let needed = match decision {
        Decision::Ban => Permission::Ban,
        Decision::Timeout { .. } => Permission::Timeout,
        // Immunity from the word filter lets slurs through, so it belongs to whoever runs the bot.
        // Immunity would let one person post look-alike links unchecked, so links have none.
        Decision::Immunity if entry.reason == CatchReason::Link => {
            return Err(ApiError::BadRequest(
                "Для підозрілих посилань імунітету немає.".into(),
            ));
        }
        // A complaint names no filter to be immune from.
        Decision::Immunity if entry.reason == CatchReason::Complaint => {
            return Err(ApiError::BadRequest(
                "Після скарги імунітету немає: покарайте або закрийте.".into(),
            ));
        }
        Decision::Immunity if entry.reason == CatchReason::Words => Permission::ManageBot,
        Decision::Immunity | Decision::Dismiss => Permission::DeleteMessages,
    };
    let actor = require_permission(&app, &headers, needed).await?;
    if matches!(decision, Decision::Ban | Decision::Timeout { .. }) {
        let (_, target) = filter_queue::target_of(&entry).ok_or(ApiError::NotFound)?;
        if !moderation::may_target(&app, &actor, &target).await? {
            return Err(ApiError::BadRequest("Цю особу не можна покарати.".into()));
        }
    }
    let outcome = filter_queue::decide(&app, &actor.display_name, &entry, decision).await?;
    Ok(Json(serde_json::to_value(outcome)?))
}

/// «Поскаржитися» (В-772): a signed-in viewer reports a message or a sticker to the moderators.
async fn complain(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let filed = crate::complaints::file(&app, &viewer, id)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(
        json!({ "new": filed == crate::complaints::Filed::New }),
    ))
}

async fn immunity_list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageBot).await?;
    Ok(Json(serde_json::to_value(
        filter_queue::immunities(&app).await?,
    )?))
}

#[derive(Deserialize)]
struct ImmunityEntry {
    platform: Platform,
    account_id: String,
}

async fn immunity_revoke(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<ImmunityEntry>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageBot).await?;
    if !filter_queue::revoke_immunity(&app, &actor.display_name, body.platform, body.account_id)
        .await?
    {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct AllowEntry {
    platform: Platform,
    platform_user_id: String,
    #[serde(default)]
    display_name: String,
}

async fn allowlist(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let rows: Vec<Value> = app
        .db
        .run(|db| {
            let mut statement = db.prepare("SELECT platform, platform_user_id, display_name, added_by FROM language_allowlist ORDER BY added_at DESC")?;
            let rows = statement.query_map([], |row| {
                Ok(json!({
                    "platform": row.get::<_, String>(0)?,
                    "platform_user_id": row.get::<_, String>(1)?,
                    "display_name": row.get::<_, String>(2)?,
                    "added_by": row.get::<_, String>(3)?,
                }))
            })?;
            rows.collect()
        })
        .await?;
    Ok(Json(Value::Array(rows)))
}

async fn allow_person(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AllowEntry>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let name: String = body.display_name.chars().take(64).collect();
    let target = format!("{}:{}", body.platform.as_str(), body.platform_user_id);
    let row = (
        body.platform.as_str(),
        body.platform_user_id,
        name,
        actor.display_name.clone(),
        syrnyk_bridge::now_ms(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO language_allowlist (platform, platform_user_id, display_name, added_by, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                row,
            )
            .map(|_| ())
        })
        .await?;
    app.audit(&actor.display_name, "language_allow", &target, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn disallow_person(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AllowEntry>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let target = format!("{}:{}", body.platform.as_str(), body.platform_user_id);
    let row = (body.platform.as_str(), body.platform_user_id);
    app.db
        .run(move |db| {
            db.execute(
                "DELETE FROM language_allowlist WHERE platform = ?1 AND platform_user_id = ?2",
                row,
            )
            .map(|_| ())
        })
        .await?;
    app.audit(&actor.display_name, "language_disallow", &target, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct LogQuery {
    group: Option<Group>,
    /// Number of the oldest line the page has.
    before: Option<i64>,
    limit: Option<usize>,
}

/// «Журнал дій». Someone who may ban, but is not the owner, sees the group «moderation» alone.
async fn audit_log(
    State(app): State<Arc<App>>,
    Query(query): Query<LogQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<action_log::Entry>>> {
    let viewer = require_viewer(&app, &headers).await?;
    if !viewer.can(Permission::Ban) && !viewer.is_owner() {
        return Err(ApiError::Forbidden);
    }
    let group = if viewer.is_owner() {
        query.group
    } else {
        Some(Group::Moderation)
    };
    let asked = action_log::Asked {
        group,
        before: query.before,
        limit: query.limit.unwrap_or(action_log::MAX_ROWS),
    };
    Ok(Json(action_log::list(&app, asked).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_is_warned_once_dropped_then_closed() {
        let mut gate = FrameGate::new();
        for _ in 0..FRAME_BUDGET {
            assert_eq!(gate.admit(1_000), Admission::Handle);
        }
        assert_eq!(gate.admit(1_000), Admission::Warn);
        for _ in 1..MAX_FRAMES_OVER {
            assert_eq!(gate.admit(1_000), Admission::Drop);
        }
        assert_eq!(gate.admit(1_000), Admission::Close);
    }

    #[test]
    fn a_pause_restores_the_budget() {
        let mut gate = FrameGate::new();
        for _ in 0..=FRAME_BUDGET {
            gate.admit(1_000);
        }
        assert_eq!(gate.admit(1_000 + FRAME_WINDOW_MS), Admission::Handle);
        assert_eq!(gate.over, 0);
    }

    #[test]
    fn one_address_outside_home_networks_keeps_a_limited_number_of_connections() {
        let mut open = super::OpenSockets::default();
        let stranger: std::net::IpAddr = "203.0.113.7".parse().unwrap();
        for _ in 0..super::SOCKETS_PER_ADDRESS {
            assert!(super::take_place(&mut open, stranger));
        }
        assert!(!super::take_place(&mut open, stranger));
        assert!(super::take_place(&mut open, "203.0.113.8".parse().unwrap()));
        for _ in 0..super::SOCKETS_PER_ADDRESS + 5 {
            assert!(super::take_place(&mut open, "127.0.0.1".parse().unwrap()));
        }
        super::free_place(&mut open, stranger);
        assert!(super::take_place(&mut open, stranger));
        // One IPv6 /64 is one address.
        for last in 0..super::SOCKETS_PER_ADDRESS {
            assert!(super::take_place(
                &mut open,
                format!("2001:db8:1:2::{last:x}").parse().unwrap()
            ));
        }
        assert!(!super::take_place(
            &mut open,
            "2001:db8:1:2:ffff::1".parse().unwrap()
        ));
        for last in 0..super::SOCKETS_PER_ADDRESS {
            super::free_place(
                &mut open,
                format!("2001:db8:1:2::{last:x}").parse().unwrap(),
            );
        }
        let total = 2 * super::SOCKETS_PER_ADDRESS as usize + 6;
        assert_eq!(open.0, total);
        // Everything closed leaves nothing behind.
        for address in ["203.0.113.7", "203.0.113.8", "127.0.0.1"] {
            let address = address.parse().unwrap();
            while open.1.contains_key(&address) {
                super::free_place(&mut open, address);
            }
        }
        assert_eq!(open, (0, std::collections::HashMap::new()));
    }
}
