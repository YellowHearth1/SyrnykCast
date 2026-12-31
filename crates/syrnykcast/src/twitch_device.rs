//! Linking the Twitch bot and channel with a code on twitch.tv/activate
//! (requirement В-394).
//!
//! The site asks Twitch for a code through the public SyrnykCast application, the owner signs in
//! on Twitch's own page and types the code there, and Twitch hands the tokens straight to this
//! server: the site needs no Twitch keys of its own and nothing passes through anyone else's
//! server. This way is optional. The site's own Twitch application stays the main way, and it is
//! the only one that signs viewers in, because Twitch returns them only to an address written in
//! the application.

use crate::app::{App, AppError};
use crate::linked::{LinkedAccount, account_key, load_account, restart_bridge};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use syrnyk_bridge::tokens::scopes_from;
use syrnyk_bridge::twitch::{BOT_SCOPES, BROADCASTER_SCOPES};
use syrnyk_bridge::{AccountKind, OAuthTokens, now_ms};
use thiserror::Error;

/// Client id of the public SyrnykCast application on Twitch. Client ids are public by design;
/// this one stays empty until the project owner registers the application, and the code button
/// is hidden until then.
pub const SHARED_CLIENT_ID: &str = "";

const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Seconds between checks when Twitch does not say.
const DEFAULT_INTERVAL_S: u64 = 5;
/// Seconds added when Twitch asks to check less often.
const SLOW_DOWN_S: u64 = 5;
/// A code is never waited for longer than this, whatever Twitch says.
const LONGEST_WAIT_MS: i64 = 30 * 60 * 1000;
/// Access tokens are renewed this long before Twitch says they expire.
const DEFAULT_TOKEN_LIFETIME_S: i64 = 3_600;

/// Where linking one account stands, as the creator's panel shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkState {
    /// Twitch waits for the code on its page.
    Waiting {
        /// Code to type on Twitch.
        user_code: String,
        /// Twitch page for the code; it already carries the code.
        verification_uri: String,
        /// When the code stops working, Unix milliseconds.
        expires_at: i64,
    },
    /// The account is linked.
    Linked {
        /// Twitch login of the linked account.
        login: String,
    },
    /// Linking stopped; the reason is written for the owner.
    Failed {
        /// What happened and what to do.
        reason: String,
    },
}

/// Linking that cannot start.
#[derive(Debug, Error)]
pub enum DeviceError {
    /// This build has no shared application.
    #[error(
        "Підключення кодом у цій версії недоступне: спільного застосунку Twitch ще немає. Підключіть через власний застосунок сайту."
    )]
    NotAvailable,
    /// Only Twitch accounts link with a code.
    #[error("Кодом підключаються лише бот і канал Twitch.")]
    WrongKind,
    /// The other Twitch account was linked through the site's own application.
    #[error(
        "{0} уже підключено через власний застосунок сайту. Бот і канал мають бути підключені однаково: натисніть «Підключити» або спершу відключіть {0}."
    )]
    MixedApps(&'static str),
    /// Twitch refused to give a code.
    #[error("Twitch не дав код. Спробуйте за хвилину.")]
    Refused,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<reqwest::Error> for DeviceError {
    fn from(_: reqwest::Error) -> Self {
        Self::Refused
    }
}

/// Codes in progress, one per account.
#[derive(Default)]
pub struct DeviceLinks {
    flows: Mutex<HashMap<AccountKind, Flow>>,
    next_id: Mutex<u64>,
}

struct Flow {
    /// Changes with every new code, so an old check stops instead of overwriting the new one.
    id: u64,
    state: LinkState,
}

impl DeviceLinks {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<AccountKind, Flow>> {
        self.flows.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin(&self, kind: AccountKind, state: LinkState) -> u64 {
        let id = {
            let mut next = self.next_id.lock().unwrap_or_else(PoisonError::into_inner);
            *next += 1;
            *next
        };
        self.lock().insert(kind, Flow { id, state });
        id
    }

    fn is_current(&self, kind: AccountKind, id: u64) -> bool {
        self.lock().get(&kind).is_some_and(|flow| flow.id == id)
    }

    fn finish(&self, kind: AccountKind, id: u64, state: LinkState) {
        if let Some(flow) = self.lock().get_mut(&kind)
            && flow.id == id
        {
            flow.state = state;
        }
    }

    /// Where linking this account stands, if it was started since the server started.
    #[must_use]
    pub fn state(&self, kind: AccountKind) -> Option<LinkState> {
        self.lock().get(&kind).map(|flow| flow.state.clone())
    }

    /// Stops waiting for the code.
    pub fn cancel(&self, kind: AccountKind) {
        self.lock().remove(&kind);
    }
}

/// The shared application's client id, when this build has one.
#[must_use]
pub fn shared_client_id(app: &App) -> Option<&str> {
    let id = app.endpoints.twitch_shared_client_id.as_str();
    (!id.is_empty()).then_some(id)
}

/// The other Twitch account: the channel for the bot and the bot for the channel.
const fn partner(kind: AccountKind) -> Option<(AccountKind, &'static str)> {
    match kind {
        AccountKind::TwitchBot => Some((AccountKind::TwitchBroadcaster, "Канал Twitch")),
        AccountKind::TwitchBroadcaster => Some((AccountKind::TwitchBot, "Бота Twitch")),
        AccountKind::YouTubeBot => None,
    }
}

#[derive(Deserialize)]
struct DeviceAnswer {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: i64,
    interval: Option<u64>,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    #[serde(default)]
    scope: Value,
}

#[derive(Deserialize)]
struct Validation {
    client_id: String,
    login: Option<String>,
    user_id: Option<String>,
}

/// Asks Twitch for a code and starts waiting for the owner to type it.
///
/// # Errors
/// Fails when this build has no shared application, the other Twitch account was linked through
/// the site's own application, or Twitch gives no code.
pub async fn start(
    app: &Arc<App>,
    kind: AccountKind,
    actor: &str,
) -> Result<LinkState, DeviceError> {
    let client_id = shared_client_id(app)
        .ok_or(DeviceError::NotAvailable)?
        .to_owned();
    let (other, other_name) = partner(kind).ok_or(DeviceError::WrongKind)?;
    if let Some(account) = load_account(app, other).await?
        && account.issued_to.as_deref() != Some(client_id.as_str())
    {
        return Err(DeviceError::MixedApps(other_name));
    }
    let scopes = if kind == AccountKind::TwitchBot {
        BOT_SCOPES
    } else {
        BROADCASTER_SCOPES
    };
    let response = app
        .http
        .post(format!("{}/device", app.endpoints.twitch_id))
        .form(&[("client_id", client_id.as_str()), ("scopes", scopes)])
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(DeviceError::Refused);
    }
    let answer: DeviceAnswer = response.json().await?;
    let expires_at = now_ms() + answer.expires_in.saturating_mul(1_000).min(LONGEST_WAIT_MS);
    let state = LinkState::Waiting {
        user_code: answer.user_code,
        verification_uri: answer.verification_uri,
        expires_at,
    };
    let id = app.device_links.begin(kind, state.clone());
    let wait = Wait {
        app: Arc::clone(app),
        kind,
        id,
        client_id,
        scopes,
        device_code: answer.device_code,
        interval_s: answer.interval.unwrap_or(DEFAULT_INTERVAL_S).max(1),
        expires_at,
        actor: actor.to_owned(),
    };
    tokio::spawn(wait.run());
    Ok(state)
}

/// One code being waited for.
struct Wait {
    app: Arc<App>,
    kind: AccountKind,
    id: u64,
    client_id: String,
    scopes: &'static str,
    device_code: String,
    interval_s: u64,
    expires_at: i64,
    actor: String,
}

/// What one check of the code returned.
enum Check {
    Tokens(OAuthTokens),
    Pending,
    SlowDown,
    Stopped(String),
}

impl Wait {
    async fn run(mut self) {
        let state = loop {
            tokio::time::sleep(Duration::from_secs(self.interval_s)).await;
            if !self.app.device_links.is_current(self.kind, self.id) {
                return;
            }
            if now_ms() > self.expires_at {
                break failed("Час на код минув. Натисніть «Кодом» ще раз.");
            }
            match self.check().await {
                // A dropped connection is not an answer: the next check tries again.
                Err(_) | Ok(Check::Pending) => {}
                Ok(Check::SlowDown) => self.interval_s += SLOW_DOWN_S,
                Ok(Check::Stopped(reason)) => break LinkState::Failed { reason },
                Ok(Check::Tokens(tokens)) => break self.link(tokens).await,
            }
        };
        self.app.device_links.finish(self.kind, self.id, state);
    }

    async fn check(&self) -> Result<Check, reqwest::Error> {
        let response = self
            .app
            .http
            .post(format!("{}/token", self.app.endpoints.twitch_id))
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("scopes", self.scopes),
                ("device_code", self.device_code.as_str()),
                ("grant_type", DEVICE_GRANT),
            ])
            .send()
            .await?;
        if response.status().is_success() {
            let answer: TokenAnswer = response.json().await?;
            return Ok(Check::Tokens(OAuthTokens {
                access_token: answer.access_token,
                refresh_token: answer.refresh_token,
                expires_at_ms: now_ms().saturating_add(
                    answer
                        .expires_in
                        .unwrap_or(DEFAULT_TOKEN_LIFETIME_S)
                        .saturating_mul(1_000),
                ),
                scopes: scopes_from(&answer.scope),
            }));
        }
        let answer: Value = crate::netguard::read_json(response)
            .await
            .unwrap_or_default();
        let message = answer["message"].as_str().unwrap_or_default();
        Ok(match message {
            "authorization_pending" => Check::Pending,
            "slow_down" => Check::SlowDown,
            "access_denied" => Check::Stopped(
                "На сторінці Twitch підключення відхилили. Натисніть «Кодом» ще раз, якщо це помилка."
                    .to_owned(),
            ),
            _ => Check::Stopped("Twitch більше не приймає цей код. Натисніть «Кодом» ще раз.".to_owned()),
        })
    }

    async fn link(&self, tokens: OAuthTokens) -> LinkState {
        match self.store(tokens).await {
            Ok(state) => state,
            Err(error) => {
                tracing::error!(%error, "saving a Twitch account linked with a code failed");
                failed("Не вдалося зберегти акаунт. Спробуйте ще раз.")
            }
        }
    }

    async fn store(&self, tokens: OAuthTokens) -> Result<LinkState, AppError> {
        let Some(who) = self.validate(&tokens.access_token).await else {
            return Ok(failed(
                "Twitch не підтвердив акаунт. Натисніть «Кодом» ще раз.",
            ));
        };
        let (user_id, login) = who;
        if let Some((other, _)) = partner(self.kind)
            && let Some(account) = load_account(&self.app, other).await?
            && account.user_id == user_id
        {
            return Ok(failed(&same_account_reason(self.kind, &login)));
        }
        self.app
            .save_secret(
                account_key(self.kind),
                &LinkedAccount {
                    user_id,
                    login: login.clone(),
                    tokens,
                    issued_to: Some(self.client_id.clone()),
                },
            )
            .await?;
        let key = account_key(self.kind);
        self.app
            .audit(
                &self.actor,
                "account_linked_with_code",
                key.trim_start_matches("account:"),
                &login,
            )
            .await?;
        restart_bridge(&self.app).await?;
        Ok(LinkState::Linked { login })
    }

    /// Asks Twitch whose token this is; the answer counts only for this application's tokens.
    async fn validate(&self, access_token: &str) -> Option<(String, String)> {
        let response = self
            .app
            .http
            .get(format!("{}/validate", self.app.endpoints.twitch_id))
            .header("Authorization", format!("OAuth {access_token}"))
            .send()
            .await
            .ok()?;
        let answer: Validation = crate::netguard::read_json(response.error_for_status().ok()?)
            .await
            .ok()?;
        if answer.client_id != self.client_id {
            return None;
        }
        Some((answer.user_id?, answer.login?))
    }
}

fn failed(reason: &str) -> LinkState {
    LinkState::Failed {
        reason: reason.to_owned(),
    }
}

/// The bot and the channel must be two accounts (requirement В-382).
fn same_account_reason(kind: AccountKind, login: &str) -> String {
    if kind == AccountKind::TwitchBot {
        format!(
            "На Twitch увійшов ваш канал «{login}», а бот має бути окремим акаунтом. Вийдіть на Twitch, увійдіть акаунтом бота й натисніть «Кодом» ще раз."
        )
    } else {
        format!(
            "На Twitch увійшов бот «{login}», а потрібен ваш канал. Вийдіть на Twitch, увійдіть своїм основним акаунтом і натисніть «Кодом» ще раз."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bot_and_the_channel_are_each_others_partner() {
        assert_eq!(
            partner(AccountKind::TwitchBot).map(|(kind, _)| kind),
            Some(AccountKind::TwitchBroadcaster)
        );
        assert_eq!(
            partner(AccountKind::TwitchBroadcaster).map(|(kind, _)| kind),
            Some(AccountKind::TwitchBot)
        );
        assert!(partner(AccountKind::YouTubeBot).is_none());
    }

    #[test]
    fn link_states_reach_the_panel_with_their_name() {
        let waiting = serde_json::to_value(LinkState::Waiting {
            user_code: "ABCD".into(),
            verification_uri: "https://www.twitch.tv/activate".into(),
            expires_at: 1,
        })
        .unwrap();
        assert_eq!(waiting["state"], "waiting");
        assert_eq!(waiting["user_code"], "ABCD");
        let failed = serde_json::to_value(failed("x")).unwrap();
        assert_eq!(failed["state"], "failed");
    }
}
