//! Outgoing webhooks. Every attempt is logged so a failure can be seen instead of guessed at.

use crate::app::{App, AppError};
use crate::crypto::{hmac_sha256_hex, random_id, random_token};
use crate::netguard::check_public_url;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::ChatMessage;
use tokio::sync::mpsc;
use url::Url;

/// Waiting events; when full, new chat events are dropped rather than slowing the chat.
pub const QUEUE_SIZE: usize = 1_024;
/// Pauses between delivery attempts.
const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
    Duration::from_secs(600),
];
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Delivery log entries kept per webhook.
const LOG_KEPT: i64 = 200;
/// Fluxer and Discord limit a message to about this length.
const MAX_CONTENT_CHARS: usize = 1_900;

/// Events a webhook can subscribe to.
pub const EVENTS: &[&str] = &[
    "stream_started",
    "stream_ended",
    "chat_message",
    "moderation",
    "security_reminder",
    "owner_access",
    "test",
];

/// Body shape expected by the receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebhookFormat {
    /// Signed JSON for your own programs.
    Generic,
    /// Fluxer channel webhook.
    Fluxer,
    /// Discord-compatible channel webhook.
    Discord,
    /// Slack-compatible webhook.
    Slack,
}

impl WebhookFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::Fluxer => "fluxer",
            Self::Discord => "discord",
            Self::Slack => "slack",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "fluxer" => Self::Fluxer,
            "discord" => Self::Discord,
            "slack" => Self::Slack,
            _ => Self::Generic,
        }
    }
}

/// An event waiting for delivery.
#[derive(Debug, Clone)]
pub struct Job {
    /// Event name.
    pub event: &'static str,
    /// Human-readable line.
    pub text: String,
    /// Structured data.
    pub data: Value,
}

/// Secret part of a webhook.
#[derive(Clone, Serialize, Deserialize)]
struct Target {
    url: String,
    allow_private: bool,
}

struct Hook {
    id: String,
    format: WebhookFormat,
    target: Target,
    signing_secret: String,
}

/// A webhook as shown on the settings page.
#[derive(Debug, Clone, Serialize)]
pub struct WebhookView {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Format.
    pub format: WebhookFormat,
    /// Subscribed events.
    pub events: Vec<String>,
    /// Active.
    pub enabled: bool,
    /// Host only: the rest of the address may contain a secret token.
    pub host: String,
    /// Secret for verifying signatures. Shown only to the owner.
    pub signing_secret: String,
}

/// A log entry.
#[derive(Debug, Clone, Serialize)]
pub struct DeliveryView {
    /// Event.
    pub event: String,
    /// Attempt number.
    pub attempt: i64,
    /// Succeeded.
    pub ok: bool,
    /// HTTP status.
    pub status: Option<i64>,
    /// Explanation.
    pub detail: String,
    /// Time.
    pub at: i64,
}

/// Data for creating a webhook.
#[derive(Debug, Deserialize)]
pub struct NewWebhook {
    /// Name.
    pub name: String,
    /// Format.
    pub format: WebhookFormat,
    /// Destination.
    pub url: String,
    /// Events.
    pub events: Vec<String>,
    /// Allow addresses in the local network.
    #[serde(default)]
    pub allow_private: bool,
}

fn seal_label(id: &str, field: &str) -> String {
    format!("webhook:{id}:{field}")
}

/// Validates a destination address.
///
/// # Errors
/// Returns a message for the owner when the address is not acceptable.
pub fn validate_target(url: &str, allow_private: bool) -> Result<Url, &'static str> {
    let parsed = Url::parse(url.trim()).map_err(|_| "Це не схоже на адресу вебхука.")?;
    if allow_private {
        if matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some() {
            return Ok(parsed);
        }
        return Err("Адреса має починатися з http:// або https://.");
    }
    check_public_url(&parsed).map_err(|_| "Потрібна публічна адреса https://. Для локальної служби ввімкніть відповідний прапорець.")?;
    Ok(parsed)
}

/// Creates a webhook.
pub async fn create(app: &App, new: NewWebhook) -> Result<Result<String, &'static str>, AppError> {
    let parsed = match validate_target(&new.url, new.allow_private) {
        Ok(parsed) => parsed,
        Err(message) => return Ok(Err(message)),
    };
    let name: String = new.name.trim().chars().take(80).collect();
    if name.is_empty() {
        return Ok(Err("Вкажіть назву вебхука."));
    }
    let events: Vec<String> = new
        .events
        .into_iter()
        .filter(|event| EVENTS.contains(&event.as_str()))
        .collect();
    if events.is_empty() {
        return Ok(Err("Виберіть хоча б одну подію."));
    }
    let id = random_id()?;
    let target = Target {
        url: parsed.into(),
        allow_private: new.allow_private,
    };
    let sealed_target = app
        .secrets
        .seal(&seal_label(&id, "target"), &serde_json::to_vec(&target)?)?;
    let secret = random_token()?;
    let sealed_secret = app
        .secrets
        .seal(&seal_label(&id, "secret"), secret.as_bytes())?;
    let row = (
        id.clone(),
        name,
        new.format.as_str(),
        sealed_target,
        sealed_secret,
        serde_json::to_string(&events)?,
        now_ms(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO webhooks (id, name, format, target, signing_secret, events, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                row,
            )
            .map(|_| ())
        })
        .await?;
    Ok(Ok(id))
}

type HookRow = (String, String, String, Vec<u8>, Vec<u8>, String, bool);

async fn rows(app: &App) -> Result<Vec<HookRow>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, name, format, target, signing_secret, events, enabled FROM webhooks ORDER BY created_at",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?))
            })?;
            rows.collect()
        })
        .await?)
}

fn open_hook(app: &App, row: &HookRow) -> Result<Hook, AppError> {
    let (id, _, format, target, secret, _, _) = row;
    let target: Target =
        serde_json::from_slice(&app.secrets.open(&seal_label(id, "target"), target)?)?;
    let signing_secret =
        String::from_utf8_lossy(&app.secrets.open(&seal_label(id, "secret"), secret)?).into_owned();
    Ok(Hook {
        id: id.clone(),
        format: WebhookFormat::parse(format),
        target,
        signing_secret,
    })
}

/// All webhooks for the settings page.
pub async fn list(app: &App) -> Result<Vec<WebhookView>, AppError> {
    let mut out = Vec::new();
    for row in rows(app).await? {
        let hook = open_hook(app, &row)?;
        let host = Url::parse(&hook.target.url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_default();
        out.push(WebhookView {
            id: row.0,
            name: row.1,
            format: hook.format,
            events: serde_json::from_str(&row.5)?,
            enabled: row.6,
            host,
            signing_secret: hook.signing_secret,
        });
    }
    Ok(out)
}

/// Removes a webhook.
pub async fn delete(app: &App, id: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| db.execute("DELETE FROM webhooks WHERE id = ?1", [id]))
        .await?
        > 0)
}

/// Recent delivery attempts.
pub async fn deliveries(app: &App, id: String) -> Result<Vec<DeliveryView>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT event, attempt, ok, status, detail, at FROM webhook_deliveries WHERE webhook_id = ?1 ORDER BY id DESC LIMIT 50",
            )?;
            let rows = statement.query_map([id], |row| {
                Ok(DeliveryView {
                    event: row.get(0)?,
                    attempt: row.get(1)?,
                    ok: row.get(2)?,
                    status: row.get(3)?,
                    detail: row.get(4)?,
                    at: row.get(5)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// Builds the request body for a receiver.
#[must_use]
pub fn body_for(format: WebhookFormat, job: &Job, sender: &str) -> Value {
    let text: String = job.text.chars().take(MAX_CONTENT_CHARS).collect();
    match format {
        WebhookFormat::Generic => {
            json!({ "event": job.event, "text": job.text, "data": job.data, "sent_at_ms": now_ms() })
        }
        // An explicit empty list guarantees that viewer text cannot ping anyone.
        WebhookFormat::Fluxer | WebhookFormat::Discord => {
            json!({ "content": text, "username": sender, "allowed_mentions": { "parse": [] } })
        }
        // Slack reads `<!channel>` and `<@…>` as mentions and `<url|words>` as a link that hides
        // its address, unless these three characters are escaped.
        WebhookFormat::Slack => {
            let text = text
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            json!({ "text": text, "username": sender })
        }
    }
}

struct AttemptResult {
    ok: bool,
    status: Option<u16>,
    detail: String,
    retry: bool,
}

async fn attempt(app: &App, hook: &Hook, body: &[u8]) -> AttemptResult {
    let url = match validate_target(&hook.target.url, hook.target.allow_private) {
        Ok(url) => url,
        Err(message) => {
            return AttemptResult {
                ok: false,
                status: None,
                detail: message.to_owned(),
                retry: false,
            };
        }
    };
    let client = if hook.target.allow_private {
        &app.http
    } else {
        app.guarded.inner()
    };
    let mut request = client
        .post(url)
        .timeout(REQUEST_TIMEOUT)
        .header("Content-Type", "application/json")
        .header(
            "User-Agent",
            concat!("SyrnykCast/", env!("CARGO_PKG_VERSION")),
        )
        .body(body.to_vec());
    if hook.format == WebhookFormat::Generic {
        let timestamp = now_ms().to_string();
        let signed = [timestamp.as_bytes(), b".", body].concat();
        match hmac_sha256_hex(hook.signing_secret.as_bytes(), &signed) {
            Ok(signature) => {
                request = request
                    .header("X-Syrnyk-Timestamp", timestamp)
                    .header("X-Syrnyk-Signature", format!("sha256={signature}"));
            }
            Err(_) => {
                return AttemptResult {
                    ok: false,
                    status: None,
                    detail: "не вдалося підписати".into(),
                    retry: false,
                };
            }
        }
    }
    match request.send().await {
        Ok(response) => {
            let code = response.status();
            let retry = code.is_server_error() || code.as_u16() == 429;
            let detail = code
                .canonical_reason()
                .unwrap_or("відповідь отримано")
                .to_owned();
            AttemptResult {
                ok: code.is_success(),
                status: Some(code.as_u16()),
                detail,
                retry,
            }
        }
        Err(error) => {
            let detail = if error.is_timeout() {
                "час очікування вичерпано"
            } else {
                "не вдалося з'єднатися"
            };
            AttemptResult {
                ok: false,
                status: None,
                detail: detail.to_owned(),
                retry: true,
            }
        }
    }
}

async fn log_attempt(
    app: &App,
    hook_id: &str,
    event: &str,
    number: u32,
    result: &AttemptResult,
) -> Result<(), AppError> {
    let row = (
        hook_id.to_owned(),
        event.to_owned(),
        i64::from(number),
        result.ok,
        result.status.map(i64::from),
        result.detail.clone(),
        now_ms(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO webhook_deliveries (webhook_id, event, attempt, ok, status, detail, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![row.0, row.1, row.2, row.3, row.4, row.5, row.6],
            )?;
            db.execute(
                "DELETE FROM webhook_deliveries WHERE webhook_id = ?1 AND id NOT IN
                 (SELECT id FROM webhook_deliveries WHERE webhook_id = ?1 ORDER BY id DESC LIMIT ?2)",
                rusqlite::params![row.0, LOG_KEPT],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

async fn deliver_with_retries(app: Arc<App>, hook: Hook, job: Job) {
    let sender = app.site().bot_name.clone();
    let Ok(body) = serde_json::to_vec(&body_for(hook.format, &job, &sender)) else {
        return;
    };
    for number in 1..=(RETRY_DELAYS.len() as u32 + 1) {
        let result = attempt(&app, &hook, &body).await;
        if let Err(error) = log_attempt(&app, &hook.id, job.event, number, &result).await {
            tracing::warn!(%error, "could not log a webhook delivery");
        }
        if result.ok || !result.retry {
            return;
        }
        match RETRY_DELAYS.get(number as usize - 1) {
            Some(delay) => tokio::time::sleep(*delay).await,
            None => return,
        }
    }
}

/// Sends a test event once and returns what happened.
pub async fn send_test(
    app: &App,
    id: &str,
) -> Result<Option<(bool, Option<u16>, String)>, AppError> {
    for row in rows(app).await? {
        if row.0 == id {
            let hook = open_hook(app, &row)?;
            let site = app.site();
            let job = Job {
                event: "test",
                text: format!("Перевірка вебхука: {} працює.", site.site_name),
                data: json!({ "site": site.site_name }),
            };
            let body = serde_json::to_vec(&body_for(hook.format, &job, &site.bot_name))?;
            let result = attempt(app, &hook, &body).await;
            log_attempt(app, id, "test", 1, &result).await?;
            return Ok(Some((result.ok, result.status, result.detail)));
        }
    }
    Ok(None)
}

/// Delivers queued events until the queue closes.
pub async fn run_worker(app: Arc<App>, mut queue: mpsc::Receiver<Job>) {
    while let Some(job) = queue.recv().await {
        let hooks = match rows(&app).await {
            Ok(hooks) => hooks,
            Err(error) => {
                tracing::error!(%error, "could not load webhooks");
                continue;
            }
        };
        for row in hooks {
            let subscribed = row.6
                && serde_json::from_str::<Vec<String>>(&row.5)
                    .is_ok_and(|events| events.iter().any(|e| e == job.event));
            if !subscribed {
                continue;
            }
            match open_hook(&app, &row) {
                Ok(hook) => {
                    tokio::spawn(deliver_with_retries(Arc::clone(&app), hook, job.clone()));
                }
                Err(error) => tracing::error!(%error, "could not read a webhook"),
            }
        }
    }
}

/// Queues an event without ever blocking the caller.
pub fn enqueue(app: &App, job: Job) {
    if app.webhook_queue.try_send(job).is_err() {
        tracing::warn!("webhook queue is full, dropping an event");
    }
}

/// Queues a chat event.
pub fn notify_chat(app: &App, message: &ChatMessage) {
    enqueue(
        app,
        Job {
            event: "chat_message",
            text: format!(
                "[{}] {}: {}",
                message.platform.tag(),
                message.author.display_name,
                message.text
            ),
            data: json!({
                "id": message.id,
                "platform": message.platform,
                "author": message.author.display_name,
                "text": message.text,
            }),
        },
    );
}

/// Queues a moderation event.
pub fn notify_moderation(app: &App, action: &str, reason: &str) {
    enqueue(
        app,
        Job {
            event: "moderation",
            text: format!("Модерація: {action}. Причина: {reason}"),
            data: json!({ "action": action, "reason": reason }),
        },
    );
}

/// Queues an owner access event (Етап 9б): an owner sign-in over the internet, or a change of
/// whether and from where the owner may sign in over the internet. Carries no address and no secret.
pub fn notify_owner_access(app: &App, action: &str, text: &str) {
    enqueue(
        app,
        Job {
            event: "owner_access",
            text: text.to_owned(),
            data: json!({ "action": action }),
        },
    );
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn job() -> Job {
        Job {
            event: "stream_started",
            text: "@everyone етер".into(),
            data: json!({}),
        }
    }

    #[test]
    fn chat_webhooks_cannot_ping_anyone() {
        let body = body_for(WebhookFormat::Fluxer, &job(), "Syrnyk");
        assert_eq!(body["allowed_mentions"]["parse"], json!([]));
        assert_eq!(body["username"], "Syrnyk");
    }

    #[test]
    fn long_text_is_shortened_for_chat_services() {
        let long = Job {
            event: "test",
            text: "я".repeat(5_000),
            data: json!({}),
        };
        let body = body_for(WebhookFormat::Discord, &long, "b");
        assert_eq!(
            body["content"].as_str().unwrap().chars().count(),
            MAX_CONTENT_CHARS
        );
    }

    #[test]
    fn private_targets_need_explicit_permission() {
        assert!(validate_target("http://127.0.0.1:9000/hook", false).is_err());
        assert!(validate_target("https://10.0.0.5/hook", false).is_err());
        assert!(validate_target("http://127.0.0.1:9000/hook", true).is_ok());
        assert!(validate_target("file:///etc/passwd", true).is_err());
        assert!(validate_target("https://fluxer.com/api/v1/webhooks/1/abc", false).is_ok());
    }
}
