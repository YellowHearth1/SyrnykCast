//! Puts this channel into the shared list of SyrnykCast streamers.
//!
//! The site signs one note about itself and sends it to a few public Nostr relays, which other
//! people run. No server of ours has to stay on: apps read the list straight from the relays and
//! confirm each note with the site it names (`GET /api/v1/directory`). The note says only what the
//! channel page shows anyway: name, title, game, picture, whether it is live and how many watch.

use crate::app::{App, AppError};
use crate::crypto::random_bytes;
use crate::netguard::check_public_url;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_client::directory::{Event, Listing, public_key, sign_listing};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

/// How often the server looks whether the note needs renewing.
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// A live note is renewed at least this often, well inside the relays' one-hour staleness rule.
const RENEW_EVERY_MS: i64 = 10 * 60 * 1_000;
/// A note that says «offline» does not go stale, so it is renewed once a day.
const RENEW_OFFLINE_EVERY_MS: i64 = 24 * 60 * 60 * 1_000;

const fn renew_every(live: bool) -> i64 {
    if live {
        RENEW_EVERY_MS
    } else {
        RENEW_OFFLINE_EVERY_MS
    }
}

/// Whether an unchanged note has to be sent again.
fn renewal_due(published_at_ms: Option<i64>, now: i64, live: bool) -> bool {
    published_at_ms.is_none_or(|last| now - last >= renew_every(live))
}

/// A slow relay must not hold the others up.
const RELAY_TIMEOUT: Duration = Duration::from_secs(10);
/// Encrypted with the other secrets; it only proves that notes come from this site.
const KEY_SECRET: &str = "directory_key";

/// The site's key for the list and when it joined.
#[derive(Serialize, Deserialize)]
struct DirectoryKey {
    secret: Vec<u8>,
    joined: i64,
}

/// What the owner sees about the list.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DirectoryStatus {
    /// Public key, once created.
    pub pubkey: Option<String>,
    /// When the last note was sent, Unix milliseconds.
    pub published_at_ms: Option<i64>,
    /// Per relay: address and outcome.
    pub relays: Vec<RelayResult>,
    /// Why nothing was sent, if so.
    pub note: Option<String>,
    #[serde(skip)]
    fingerprint: String,
}

/// One relay's answer.
#[derive(Debug, Clone, Serialize)]
pub struct RelayResult {
    /// Relay address.
    pub relay: String,
    /// The relay stored the note.
    pub ok: bool,
    /// Its explanation.
    pub detail: String,
}

/// Loads the key, creating one on first use.
async fn key(app: &App) -> Result<([u8; 32], i64), AppError> {
    if let Some(stored) = app.load_secret::<DirectoryKey>(KEY_SECRET.into()).await?
        && let Ok(secret) = <[u8; 32]>::try_from(stored.secret.as_slice())
        && public_key(&secret).is_ok()
    {
        return Ok((secret, stored.joined));
    }
    // Almost every random value is a valid key; the loop only guards the rare exception.
    loop {
        let secret = random_bytes::<32>()?;
        if public_key(&secret).is_ok() {
            let joined = now_ms() / 1_000;
            let stored = DirectoryKey {
                secret: secret.to_vec(),
                joined,
            };
            app.save_secret(KEY_SECRET.into(), &stored).await?;
            return Ok((secret, joined));
        }
    }
}

/// The public key, for apps that confirm a note with this site.
///
/// # Errors
/// Fails when the stored secrets cannot be read.
pub async fn site_key(app: &App) -> Result<Option<String>, AppError> {
    if !app.site().directory.enabled {
        return Ok(None);
    }
    let (secret, _) = key(app).await?;
    Ok(public_key(&secret).ok())
}

/// Only sites reachable from the internet over HTTPS belong in the list.
fn public_site(app: &App) -> Option<String> {
    let origin = app.config.origin();
    if app.endpoints.allow_local_instances {
        return Some(origin);
    }
    let url = url::Url::parse(&origin).ok()?;
    (!app.config.is_local_development() && check_public_url(&url).is_ok()).then_some(origin)
}

fn listing(app: &App, site: String, joined: i64) -> Listing {
    let settings = app.site();
    let mut status = crate::lifecycle::public_status(app);
    // A break while OBS reconnects is not the end: the list would say «offline» and «live» again.
    status.live |= status.returning;
    let picture = settings
        .channel_banner
        .as_ref()
        .or(settings.channel_avatar.as_ref());
    Listing {
        // While the broadcast runs the list shows a picture of it.
        image: if crate::live_frame::allowed(app) {
            Some(format!("{site}/frame.jpg"))
        } else {
            picture.map(|hash| format!("{site}/avatars/{hash}"))
        },
        name: settings.site_name.clone(),
        title: if status.live {
            settings.stream_title.clone()
        } else {
            settings.tagline.clone()
        },
        game: if status.live {
            status.game.clone()
        } else {
            String::new()
        },
        live: status.live,
        viewers: u32::try_from(status.viewers).unwrap_or(u32::MAX),
        starts: status
            .live_since_ms
            .and_then(|ms| i64::try_from(ms / 1_000).ok()),
        joined,
        pubkey: String::new(),
        updated: 0,
        language: settings.directory.language.clone(),
        topics: settings.directory.topics.clone(),
        site,
    }
}

/// The largest frame a relay may send back.
const RELAY_ANSWER_BYTES: usize = 256 * 1024;

/// Relays the owner listed that may be contacted.
fn usable_relays(app: &App) -> Vec<String> {
    app.site()
        .directory
        .relays
        .iter()
        .filter(|relay| {
            app.endpoints.allow_local_instances
                || url::Url::parse(&relay.replacen("wss://", "https://", 1))
                    .is_ok_and(|url| relay.starts_with("wss://") && check_public_url(&url).is_ok())
        })
        .cloned()
        .collect()
}

/// Sends the note to one relay and waits for its `OK`.
async fn send_to(relay: &str, event: &Event) -> RelayResult {
    let outcome = timeout(RELAY_TIMEOUT, async {
        // A relay only answers `OK`; an answer the size the library allows (64 MiB) is refused.
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(RELAY_ANSWER_BYTES))
            .max_frame_size(Some(RELAY_ANSWER_BYTES));
        let (mut socket, _) =
            tokio_tungstenite::connect_async_with_config(relay, Some(config), false)
                .await
                .map_err(|_| "не вдалося з'єднатися".to_owned())?;
        let message = json!(["EVENT", event]).to_string();
        socket
            .send(Message::Text(message.into()))
            .await
            .map_err(|_| "з'єднання обірвалося".to_owned())?;
        while let Some(frame) = socket.next().await {
            let Ok(Message::Text(text)) = frame else {
                continue;
            };
            let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(text.as_str()) else {
                continue;
            };
            if parts.first().and_then(Value::as_str) == Some("OK")
                && parts.get(1).and_then(Value::as_str) == Some(event.id.as_str())
            {
                // Closing politely is a courtesy; the note is already stored or refused.
                let _ = socket.close(None).await;
                let detail = parts
                    .get(3)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                return Ok((parts.get(2) == Some(&Value::Bool(true)), detail));
            }
        }
        Err("ретранслятор не відповів".to_owned())
    })
    .await;
    let (ok, detail) = match outcome {
        Ok(Ok((ok, detail))) => (
            ok,
            if detail.is_empty() {
                "збережено".into()
            } else {
                detail
            },
        ),
        Ok(Err(detail)) => (false, detail),
        Err(_) => (false, "ретранслятор не відповів вчасно".into()),
    };
    RelayResult {
        relay: relay.to_owned(),
        ok,
        detail,
    }
}

fn set_status(app: &App, status: DirectoryStatus) {
    *app.directory.lock().unwrap_or_else(PoisonError::into_inner) = status;
}

/// Signs and sends the note now. `force` sends it even when nothing changed.
///
/// # Errors
/// Fails when the stored secrets cannot be read.
pub async fn publish(app: &App, force: bool) -> Result<DirectoryStatus, AppError> {
    let previous = app
        .directory
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let status_with = |note: &str| DirectoryStatus {
        note: Some(note.to_owned()),
        ..previous.clone()
    };
    if !app.site().directory.enabled {
        let status = status_with("Участь у стрічці вимкнено.");
        set_status(app, status.clone());
        return Ok(status);
    }
    let Some(site) = public_site(app) else {
        let status =
            status_with("Сайт ще не має публічної адреси з https://, тому в стрічку не потрапляє.");
        set_status(app, status.clone());
        return Ok(status);
    };
    let (secret, joined) = key(app).await?;
    let listing = listing(app, site, joined);
    let fingerprint = format!(
        "{}|{}|{}|{}|{:?}|{}",
        listing.live,
        listing.name,
        listing.title,
        listing.game,
        listing.image,
        listing.viewers / 10
    );
    let now = now_ms();
    let due = renewal_due(previous.published_at_ms, now, listing.live);
    if !force && fingerprint == previous.fingerprint && !due {
        return Ok(previous);
    }
    let aux = random_bytes::<32>()?;
    let event = sign_listing(&secret, &listing, now / 1_000, &aux)
        .map_err(|_| AppError::Crypto(crate::crypto::CryptoError::Random))?;
    let relays = usable_relays(app);
    let results =
        futures_util::future::join_all(relays.iter().map(|relay| send_to(relay, &event))).await;
    let status = DirectoryStatus {
        pubkey: Some(event.pubkey.clone()),
        published_at_ms: Some(now),
        note: results
            .is_empty()
            .then(|| "Немає жодного придатного ретранслятора.".to_owned()),
        relays: results,
        fingerprint,
    };
    set_status(app, status.clone());
    Ok(status)
}

/// Keeps the note current: on every change of the stream and regularly while live.
pub async fn run(app: Arc<App>) {
    let mut tick = tokio::time::interval(CHECK_EVERY);
    loop {
        tick.tick().await;
        if let Err(error) = publish(&app, false).await {
            tracing::warn!(%error, "could not update the shared streamer list");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offline_channel_renews_its_note_once_a_day_and_a_live_one_every_ten_minutes() {
        let sent = 1_700_000_000_000;
        let after = |minutes: i64, live| renewal_due(Some(sent), sent + minutes * 60_000, live);
        assert!(renewal_due(None, sent, false));
        assert!(!after(9, true) && after(10, true));
        assert!(!after(10, false) && !after(23 * 60, false));
        assert!(after(24 * 60, false));
    }
}
