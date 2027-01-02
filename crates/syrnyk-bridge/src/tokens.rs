//! OAuth tokens of linked accounts, refreshed before they expire.

use crate::{AccountKind, BridgeError, BridgeEvent, now_ms};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::{Mutex, mpsc};

/// Tokens are renewed this long before they expire.
const REFRESH_MARGIN_MS: i64 = 120_000;

/// Access and refresh tokens of one account.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthTokens {
    /// Bearer token.
    pub access_token: String,
    /// Token used to obtain a new access token.
    pub refresh_token: Option<String>,
    /// Expiry, Unix milliseconds.
    pub expires_at_ms: i64,
    /// Permissions the account granted. Empty for accounts linked before this was recorded.
    #[serde(default)]
    pub scopes: Vec<String>,
}

/// Reads a token answer's `scope`: Twitch sends a list, Google a space-separated string.
#[must_use]
pub fn scopes_from(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        serde_json::Value::String(text) => text.split_whitespace().map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

impl fmt::Debug for OAuthTokens {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OAuthTokens")
            .field("access_token", &"<hidden>")
            .field("refresh_token", &"<hidden>")
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

/// OAuth application and endpoint used for refreshing.
#[derive(Clone)]
pub struct OAuthApp {
    /// Application id.
    pub client_id: String,
    /// Application secret; empty for a public application.
    pub client_secret: String,
    /// Token endpoint.
    pub token_url: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    #[serde(default)]
    scope: serde_json::Value,
}

/// Shared, self-renewing token of one account.
#[derive(Clone)]
pub struct TokenCell {
    account: AccountKind,
    app: OAuthApp,
    http: reqwest::Client,
    tokens: Arc<Mutex<OAuthTokens>>,
    events: mpsc::Sender<BridgeEvent>,
    retired: Arc<AtomicBool>,
}

impl TokenCell {
    /// Wraps tokens loaded from storage.
    #[must_use]
    pub fn new(
        account: AccountKind,
        app: OAuthApp,
        http: reqwest::Client,
        tokens: OAuthTokens,
        events: mpsc::Sender<BridgeEvent>,
    ) -> Self {
        Self {
            account,
            app,
            http,
            tokens: Arc::new(Mutex::new(tokens)),
            events,
            retired: Arc::default(),
        }
    }

    /// Renews nothing from now on and waits for a renewal under way, whose new tokens are then
    /// already among the events. A refresh token may work only once, so a renewal cut off in the
    /// middle would lose the account's link.
    pub async fn retire(&self) {
        self.retired.store(true, Ordering::SeqCst);
        drop(self.tokens.lock().await);
    }

    /// Returns a valid access token, refreshing it first when needed.
    ///
    /// # Errors
    /// Fails when the refresh is refused or the network is down.
    pub async fn access_token(&self) -> Result<String, BridgeError> {
        let mut tokens = self.tokens.lock().await;
        if tokens.expires_at_ms - REFRESH_MARGIN_MS <= now_ms() {
            self.refresh_locked(&mut tokens).await?;
        }
        Ok(tokens.access_token.clone())
    }

    /// Forces a refresh after the platform rejected `rejected`.
    ///
    /// # Errors
    /// Fails when the refresh is refused or the network is down.
    pub async fn renew_after_rejection(&self, rejected: &str) -> Result<String, BridgeError> {
        let mut tokens = self.tokens.lock().await;
        // Another task may already have renewed it while this one waited for the lock.
        if tokens.access_token == rejected {
            self.refresh_locked(&mut tokens).await?;
        }
        Ok(tokens.access_token.clone())
    }

    async fn refresh_locked(&self, tokens: &mut OAuthTokens) -> Result<(), BridgeError> {
        if self.retired.load(Ordering::SeqCst) {
            return Err(BridgeError::Unavailable("the bridge is stopping"));
        }
        let replaced = tokens.clone();
        let refresh = tokens
            .refresh_token
            .clone()
            .ok_or(BridgeError::Reauthorize)?;
        let mut form = vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.as_str()),
            ("client_id", self.app.client_id.as_str()),
        ];
        // A public application, such as the shared SyrnykCast one on Twitch, has no secret and
        // renews tokens without one.
        if !self.app.client_secret.is_empty() {
            form.push(("client_secret", self.app.client_secret.as_str()));
        }
        let response = self
            .http
            .post(&self.app.token_url)
            .form(&form)
            .send()
            .await?;
        if matches!(response.status().as_u16(), 400 | 401) {
            return Err(BridgeError::Reauthorize);
        }
        let fresh: TokenResponse = response.error_for_status()?.json().await?;
        tokens.access_token = fresh.access_token;
        // Google keeps the old refresh token and omits this field.
        if fresh.refresh_token.is_some() {
            tokens.refresh_token = fresh.refresh_token;
        }
        tokens.expires_at_ms =
            now_ms().saturating_add(fresh.expires_in.unwrap_or(3_600).saturating_mul(1_000));
        let scopes = scopes_from(&fresh.scope);
        if !scopes.is_empty() {
            tokens.scopes = scopes;
        }
        let event = BridgeEvent::TokensRefreshed {
            account: self.account,
            replaced,
            tokens: tokens.clone(),
        };
        // The refresh token may be single-use, so saving it must not be skipped under load.
        self.events
            .send(event)
            .await
            .map_err(|_| BridgeError::Unavailable("the bridge is stopping"))
    }
}
