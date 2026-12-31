//! Sign-in through external accounts: OAuth 2 with PKCE and Steam OpenID.
//!
//! A person is always identified by the provider's permanent account id, never by a name.

use crate::app::{App, AppError};
use crate::crypto::{pkce_challenge, random_token, secrets_equal, sha256_hex};
use crate::http::local;
use crate::netguard::check_public_url;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use syrnyk_bridge::tokens::scopes_from;
use syrnyk_bridge::{OAuthTokens, now_ms, twitch, youtube};
use thiserror::Error;
use url::Url;

/// A started sign-in must finish within this time.
const FLOW_TTL_MS: i64 = 600_000;
const STEAM_ID_PREFIX: &str = "https://steamcommunity.com/openid/id/";
const OPENID_NS: &str = "http://specs.openid.net/auth/2.0";
const OPENID_IDENTIFIER: &str = "http://specs.openid.net/auth/2.0/identifier_select";

/// Addresses of external services.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// Twitch sign-in pages.
    pub twitch_id: String,
    /// Helix.
    pub twitch_api: String,
    /// EventSub.
    pub twitch_eventsub: String,
    /// GitHub sign-in pages.
    pub github: String,
    /// GitHub API.
    pub github_api: String,
    /// Google sign-in page.
    pub google_auth: String,
    /// Google token endpoint.
    pub google_token: String,
    /// Google account details of the signed-in person.
    pub google_userinfo: String,
    /// Patreon's site: its sign-in page and its API share the host.
    pub patreon: String,
    /// Piper's official voice collection, followed by a file's path (`piper_voices`).
    pub piper_voices: String,
    /// YouTube Data API.
    pub youtube_api: String,
    /// YouTube gRPC.
    pub youtube_grpc: String,
    /// Steam OpenID endpoint.
    pub steam_openid: String,
    /// Steam community profiles.
    pub steam_profiles: String,
    /// Public Bluesky API.
    pub bluesky_api: String,
    /// Game catalog that replaces the configured one. Only tests set this.
    pub game_catalog: Option<String>,
    /// Skip the public-address check for instance URLs. Only tests set this.
    pub allow_local_instances: bool,
    /// Client id of the shared public SyrnykCast application on Twitch, for linking the bot and
    /// the channel with a code; empty when this build has none (`twitch_device`).
    pub twitch_shared_client_id: String,
    /// Donatello API.
    pub donatello_api: String,
    /// YouTube's open oEmbed address, which tells whether a video exists and may be embedded.
    pub youtube_oembed: String,
    /// Kitsu's open API: full-length anime for the «Кінозал».
    pub kitsu_api: String,
    /// Wikidata's open API: films for the «Кінозал».
    pub wikidata_api: String,
    /// Wikimedia Commons' address of a file by its name, for film posters.
    pub commons_file: String,
    /// How often Donatello is checked for new donations; tests shorten it.
    pub donatello_poll: std::time::Duration,
    /// monobank's API for the streamer's own jar.
    pub monobank_api: String,
    /// How often the jar is read: monobank answers once a minute; tests shorten it.
    pub monobank_poll: std::time::Duration,
    /// How often the server looks whether the file with monobank donations changed; tests shorten it.
    pub monobank_file_poll: std::time::Duration,
    /// Ask monobank to push movements even to a site without HTTPS. Only tests set this.
    pub monobank_hook_anywhere: bool,
    /// Fluxer's API for the subscribers' community bot, without `/v1`.
    pub fluxer_api: String,
    /// Where Fluxer's invites open, followed by the invite's code.
    pub fluxer_invite: String,
    /// How often the subscribers' Fluxer roles are checked; tests shorten it.
    pub fluxer_sync: std::time::Duration,
    /// ПриватБанк's API for a sole trader's account («Автоклієнт»).
    pub privatbank_api: String,
    /// How often the account's statement is read; tests shorten it.
    pub privatbank_poll: std::time::Duration,
    /// The NudeNet model file of the nudity filter.
    pub nudenet_model: String,
    /// Where Twitch keeps badge pictures; the server downloads them from nowhere else
    /// (`platform_badges`).
    pub twitch_badges: String,
    /// Hosts treated like the registry of safe sites (`syrnyk_core::links::SAFE_SITES`); only
    /// tests set it, for their imitations of such sites.
    pub extra_safe_hosts: Vec<String>,
    /// Where DB-IP publishes its free country database (`geo`).
    pub dbip: String,
    /// A list of blocked sites in the repository's format that replaces the one the program
    /// carries (`syrnyk_core::blocked_sites`, В-736); only tests set it.
    pub blocked_sites: Option<syrnyk_core::blocked_sites::BlockedSites>,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            twitch_id: "https://id.twitch.tv/oauth2".into(),
            twitch_api: twitch::HELIX_URL.into(),
            twitch_eventsub: twitch::EVENTSUB_URL.into(),
            github: "https://github.com/login/oauth".into(),
            github_api: "https://api.github.com".into(),
            google_auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            google_token: youtube::TOKEN_URL.into(),
            google_userinfo: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            patreon: "https://www.patreon.com".into(),
            piper_voices: "https://huggingface.co/rhasspy/piper-voices/resolve/main".into(),
            youtube_api: youtube::DATA_API_URL.into(),
            youtube_grpc: youtube::GRPC_URL.into(),
            steam_openid: "https://steamcommunity.com/openid/login".into(),
            steam_profiles: "https://steamcommunity.com/profiles".into(),
            bluesky_api: "https://public.api.bsky.app/xrpc".into(),
            game_catalog: None,
            allow_local_instances: false,
            twitch_shared_client_id: crate::twitch_device::SHARED_CLIENT_ID.into(),
            donatello_api: "https://donatello.to/api/v1".into(),
            youtube_oembed: "https://www.youtube.com/oembed".into(),
            kitsu_api: "https://kitsu.io/api/edge".into(),
            wikidata_api: "https://www.wikidata.org/w/api.php".into(),
            commons_file: "https://commons.wikimedia.org/wiki/Special:FilePath".into(),
            donatello_poll: std::time::Duration::from_secs(10),
            monobank_api: "https://api.monobank.ua".into(),
            monobank_poll: std::time::Duration::from_secs(61),
            monobank_file_poll: std::time::Duration::from_secs(5),
            monobank_hook_anywhere: false,
            fluxer_api: "https://api.fluxer.app".into(),
            fluxer_invite: "https://fluxer.gg".into(),
            fluxer_sync: std::time::Duration::from_secs(300),
            privatbank_api: "https://acp.privatbank.ua".into(),
            privatbank_poll: std::time::Duration::from_secs(60),
            nudenet_model: crate::nudity::MODEL_URL.into(),
            twitch_badges: "https://static-cdn.jtvnw.net/badges/v1/".into(),
            extra_safe_hosts: Vec::new(),
            dbip: crate::geo::DBIP_BASE.into(),
            blocked_sites: None,
        }
    }
}

/// Keys the owner registered with a provider.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProviderKeys {
    /// Application id. Empty for Steam.
    pub client_id: String,
    /// Application secret, or the optional Steam Web API key.
    pub client_secret: String,
    /// Instance address for GitLab, Forgejo and Fluxer.
    #[serde(default)]
    pub base_url: String,
}

impl fmt::Debug for ProviderKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProviderKeys")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<hidden>")
            .field("base_url", &self.base_url)
            .finish()
    }
}

/// Providers offered on the settings page.
pub const PROVIDERS: &[(&str, &str)] = &[
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("codeberg", "Codeberg"),
    ("forgejo", "Forgejo"),
    ("gitea", "Gitea"),
    ("twitch", "Twitch"),
    ("fluxer", "Fluxer"),
    ("steam", "Steam"),
    ("google", "Google"),
    ("patreon", "Patreon"),
    ("youtube", "YouTube (лише для бота)"),
];

/// Google sign-in asks who the person is and their e-mail address, never YouTube access. Only a
/// hash of a verified address is kept, to recognise a banned person (В-703, В-704).
const GOOGLE_SCOPE: &str = "openid profile email";
/// Twitch sign-in asks only for the verified e-mail address, kept as a hash like Google's.
const TWITCH_SIGN_IN_SCOPE: &str = "user:read:email";
/// Patreon sign-in reads only who the person is: no e-mail address, no memberships. The tier comes
/// from the streamer's webhook (`patreon`).
const PATREON_SCOPE: &str = "identity";
/// The fields of a Patreon user the profile needs; Patreon sends only fields asked for.
const PATREON_IDENTITY: &str =
    "/api/oauth2/v2/identity?fields%5Buser%5D=full_name,vanity,image_url";

/// A sign-in failed.
#[derive(Debug, Error)]
pub enum LoginError {
    /// The provider is not configured.
    #[error("цей спосіб входу не налаштовано")]
    NotConfigured,
    /// State or browser check failed.
    #[error("сеанс входу застарів, спробуйте ще раз")]
    BadState,
    /// The provider refused.
    #[error("сервіс входу відмовив")]
    Rejected,
    /// The instance address is not allowed.
    #[error("адреса сервера не дозволена")]
    BadInstance,
    /// The provider's answer lacks required fields.
    #[error("сервіс входу надіслав неповні дані")]
    BadProfile,
    /// The bot and the channel would be one account (requirement В-382).
    #[error("бот і канал мають бути різними акаунтами")]
    SameAccount,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<reqwest::Error> for LoginError {
    fn from(_: reqwest::Error) -> Self {
        Self::Rejected
    }
}

/// Verified account data.
#[derive(Clone, PartialEq, Eq)]
pub struct ExternalProfile {
    /// Provider name used in the database.
    pub provider: String,
    /// Permanent id.
    pub subject: String,
    /// Handle shown to people.
    pub handle: String,
    /// Suggested chat name.
    pub display_name: String,
    /// Picture on the provider, if any.
    pub avatar_url: String,
    /// The e-mail address, only when the provider says it is verified. It is hashed and never
    /// stored as it is.
    pub email: Option<String>,
}

impl std::fmt::Debug for ExternalProfile {
    // The address stays out of every log line.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExternalProfile")
            .field("provider", &self.provider)
            .field("subject", &self.subject)
            .field("handle", &self.handle)
            .field("display_name", &self.display_name)
            .field("email", &self.email.as_ref().map(|_| "<hidden>"))
            .finish_non_exhaustive()
    }
}

/// The address a provider reports as verified: Google says so in `email_verified`, and Twitch
/// returns only a verified address.
fn verified_email(provider: &str, user: &Value) -> Option<String> {
    let (address, verified) = match provider {
        "google" => (&user["email"], user["email_verified"] == Value::Bool(true)),
        "twitch" => (&user["data"][0]["email"], true),
        _ => return None,
    };
    verified
        .then(|| address.as_str().map(str::to_owned))
        .flatten()
}

struct OAuthRoutes {
    authorize: String,
    token: String,
    scope: String,
}

/// The server these keys belong to, refused when the program must not contact it.
pub(crate) fn instance_url(
    app: &App,
    keys: &ProviderKeys,
    default: &str,
) -> Result<Url, LoginError> {
    let raw = if keys.base_url.is_empty() {
        default
    } else {
        keys.base_url.as_str()
    };
    let url = Url::parse(raw).map_err(|_| LoginError::BadInstance)?;
    if !app.endpoints.allow_local_instances {
        check_public_url(&url).map_err(|_| LoginError::BadInstance)?;
    }
    Ok(url)
}

fn trimmed(url: &Url) -> String {
    url.as_str().trim_end_matches('/').to_owned()
}

async fn fluxer_api(app: &App, keys: &ProviderKeys) -> Result<String, LoginError> {
    let instance = instance_url(app, keys, "https://api.fluxer.app")?;
    let discovery = instance
        .join("/.well-known/fluxer")
        .map_err(|_| LoginError::BadInstance)?;
    let value: Value = client_for(app)
        .get(discovery)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let api = value["endpoints"]["api_public"]
        .as_str()
        .ok_or(LoginError::BadProfile)?;
    let api = Url::parse(api).map_err(|_| LoginError::BadProfile)?;
    if !app.endpoints.allow_local_instances {
        check_public_url(&api).map_err(|_| LoginError::BadInstance)?;
    }
    Ok(trimmed(&api))
}

/// Where this service exchanges codes for tokens.
pub(crate) async fn token_url(
    app: &App,
    provider: &str,
    keys: &ProviderKeys,
) -> Result<String, LoginError> {
    Ok(routes(app, provider, keys, "login").await?.token)
}

/// The client for a service's token address. Addresses the owner typed go through the guard.
pub(crate) fn token_client<'a>(app: &'a App, provider: &str) -> &'a reqwest::Client {
    if matches!(
        provider,
        "github" | "twitch" | "youtube" | "google" | "patreon"
    ) {
        &app.http
    } else {
        client_for(app)
    }
}

/// Instance-specific requests use the guarded client unless a test explicitly allows local hosts.
fn client_for(app: &App) -> &reqwest::Client {
    if app.endpoints.allow_local_instances {
        &app.http
    } else {
        app.guarded.inner()
    }
}

async fn routes(
    app: &App,
    provider: &str,
    keys: &ProviderKeys,
    purpose: &str,
) -> Result<OAuthRoutes, LoginError> {
    let endpoints = &app.endpoints;
    let plain = |authorize: String, token: String, scope: &str| OAuthRoutes {
        authorize,
        token,
        scope: scope.to_owned(),
    };
    Ok(match provider {
        "github" => plain(
            format!("{}/authorize", endpoints.github),
            format!("{}/access_token", endpoints.github),
            "read:user",
        ),
        "gitlab" => {
            let base = trimmed(&instance_url(app, keys, "https://gitlab.com")?);
            plain(
                format!("{base}/oauth/authorize"),
                format!("{base}/oauth/token"),
                "read_user",
            )
        }
        "codeberg" => {
            let base = trimmed(&instance_url(app, keys, "https://codeberg.org")?);
            plain(
                format!("{base}/login/oauth/authorize"),
                format!("{base}/login/oauth/access_token"),
                "read:user",
            )
        }
        "forgejo" | "gitea" => {
            let base = trimmed(&instance_url(app, keys, "")?);
            plain(
                format!("{base}/login/oauth/authorize"),
                format!("{base}/login/oauth/access_token"),
                "read:user",
            )
        }
        "fluxer" => {
            let api = fluxer_api(app, keys).await?;
            plain(
                format!("{api}/v1/oauth2/authorize"),
                format!("{api}/v1/oauth2/token"),
                "identify",
            )
        }
        "twitch" => {
            let scope = match purpose {
                "bot:twitch_bot" => twitch::BOT_SCOPES,
                "bot:twitch_broadcaster" => twitch::BROADCASTER_SCOPES,
                _ => TWITCH_SIGN_IN_SCOPE,
            };
            plain(
                format!("{}/authorize", endpoints.twitch_id),
                format!("{}/token", endpoints.twitch_id),
                scope,
            )
        }
        "google" => plain(
            endpoints.google_auth.clone(),
            endpoints.google_token.clone(),
            GOOGLE_SCOPE,
        ),
        "youtube" => plain(
            endpoints.google_auth.clone(),
            endpoints.google_token.clone(),
            youtube::SCOPE,
        ),
        "patreon" => plain(
            format!("{}/oauth2/authorize", endpoints.patreon),
            format!("{}/api/oauth2/token", endpoints.patreon),
            PATREON_SCOPE,
        ),
        _ => return Err(LoginError::NotConfigured),
    })
}

/// Loads a provider's keys.
pub async fn provider_keys(app: &App, provider: &str) -> Result<Option<ProviderKeys>, AppError> {
    app.load_secret(format!("provider:{provider}")).await
}

fn callback_url(app: &App, provider: &str) -> String {
    app.config.absolute(&format!("/auth/callback/{provider}"))
}

/// Address to enter in the provider's application settings.
#[must_use]
pub fn redirect_uri(app: &App, provider: &str) -> String {
    callback_url(app, provider)
}

/// Second address for services whose bot accounts are linked from the owner's computer.
#[must_use]
pub fn local_redirect_uri(app: &App, provider: &str) -> Option<String> {
    if !matches!(provider, "twitch" | "youtube") {
        return None;
    }
    app.config
        .local_url()
        .map(|origin| format!("{origin}/auth/callback/{provider}"))
}

/// Where the service sends this browser back.
///
/// The owner links bot accounts through the local door. The public site has no cookie of that
/// browser, so such a flow has to return to the door it started from.
fn flow_callback(app: &App, provider: &str, purpose: &str) -> String {
    if purpose.starts_with("bot:") && local::on_local_door() {
        format!("{}/auth/callback/{provider}", local::request_origin(app))
    } else {
        callback_url(app, provider)
    }
}

/// A sign-in that was just started.
#[derive(Debug)]
pub struct StartedFlow {
    /// Where to send the browser.
    pub redirect: String,
    /// Secret stored in a cookie to tie the flow to this browser.
    pub browser_secret: String,
}

async fn remember_flow(
    app: &App,
    state: &str,
    provider: &str,
    verifier: String,
    browser_secret: &str,
    purpose: &str,
    person: Option<String>,
) -> Result<(), AppError> {
    let row = (
        sha256_hex(state.as_bytes()),
        provider.to_owned(),
        verifier,
        sha256_hex(browser_secret.as_bytes()),
        purpose.to_owned(),
        person,
    );
    let now = now_ms();
    app.db
        .run(move |db| {
            db.execute("DELETE FROM login_flows WHERE created_at < ?1", [now - FLOW_TTL_MS])?;
            db.execute(
                "INSERT INTO login_flows (state_hash, provider, verifier, browser_hash, purpose, person_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![row.0, row.1, row.2, row.3, row.4, row.5, now],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Starts a sign-in or an account link.
pub async fn begin(
    app: &App,
    provider: &str,
    purpose: &str,
    person: Option<String>,
) -> Result<StartedFlow, LoginError> {
    let keys = provider_keys(app, provider).await?;
    let state = random_token().map_err(AppError::from)?;
    let browser_secret = random_token().map_err(AppError::from)?;
    let verifier = random_token().map_err(AppError::from)?;
    let redirect = if provider == "steam" {
        steam_redirect(app, &state)?
    } else {
        let keys = keys
            .filter(|keys| !keys.client_id.is_empty())
            .ok_or(LoginError::NotConfigured)?;
        let routes = routes(app, provider, &keys, purpose).await?;
        let mut url = Url::parse(&routes.authorize).map_err(|_| LoginError::BadInstance)?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("client_id", &keys.client_id)
                .append_pair("redirect_uri", &flow_callback(app, provider, purpose))
                .append_pair("response_type", "code")
                .append_pair("state", &state)
                .append_pair("code_challenge", &pkce_challenge(&verifier))
                .append_pair("code_challenge_method", "S256");
            if !routes.scope.is_empty() {
                query.append_pair("scope", &routes.scope);
            }
            if purpose.starts_with("bot:") {
                if provider == "youtube" {
                    query
                        .append_pair("access_type", "offline")
                        .append_pair("prompt", "consent");
                } else {
                    query.append_pair("force_verify", "true");
                }
            }
        }
        url.into()
    };
    remember_flow(
        app,
        &state,
        provider,
        verifier,
        &browser_secret,
        purpose,
        person,
    )
    .await?;
    Ok(StartedFlow {
        redirect,
        browser_secret,
    })
}

fn steam_redirect(app: &App, state: &str) -> Result<String, LoginError> {
    let mut url = Url::parse(&app.endpoints.steam_openid).map_err(|_| LoginError::BadInstance)?;
    let return_to = format!("{}?state={state}", callback_url(app, "steam"));
    url.query_pairs_mut()
        .append_pair("openid.ns", OPENID_NS)
        .append_pair("openid.mode", "checkid_setup")
        .append_pair("openid.return_to", &return_to)
        .append_pair("openid.realm", &app.config.origin())
        .append_pair("openid.identity", OPENID_IDENTIFIER)
        .append_pair("openid.claimed_id", OPENID_IDENTIFIER);
    Ok(url.into())
}

/// Details of a flow, consumed once.
#[derive(Debug)]
pub struct FinishedFlow {
    /// Why it was started.
    pub purpose: String,
    /// Person who asked to link, if any.
    pub person: Option<String>,
    /// PKCE verifier.
    verifier: String,
}

/// Validates the state value and the browser cookie, then forgets the flow.
pub async fn consume_flow(
    app: &App,
    provider: &str,
    state: &str,
    browser_secret: &str,
) -> Result<FinishedFlow, LoginError> {
    let state_hash = sha256_hex(state.as_bytes());
    let provider_name = provider.to_owned();
    let minimum = now_ms() - FLOW_TTL_MS;
    let row: Option<(String, String, String, Option<String>)> = app
        .db
        .run(move |db| {
            let row = db
                .query_row(
                    "SELECT verifier, browser_hash, purpose, person_id FROM login_flows
                     WHERE state_hash = ?1 AND provider = ?2 AND created_at >= ?3",
                    params![state_hash, provider_name, minimum],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;
            db.execute(
                "DELETE FROM login_flows WHERE state_hash = ?1",
                [&state_hash],
            )?;
            Ok(row)
        })
        .await
        .map_err(AppError::from)?;
    let (verifier, browser_hash, purpose, person) = row.ok_or(LoginError::BadState)?;
    if !secrets_equal(&browser_hash, &sha256_hex(browser_secret.as_bytes())) {
        return Err(LoginError::BadState);
    }
    Ok(FinishedFlow {
        purpose,
        person,
        verifier,
    })
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    #[serde(default)]
    scope: Value,
}

/// Exchanges the authorisation code.
pub async fn exchange_code(
    app: &App,
    provider: &str,
    code: &str,
    flow: &FinishedFlow,
) -> Result<OAuthTokens, LoginError> {
    let keys = provider_keys(app, provider)
        .await?
        .ok_or(LoginError::NotConfigured)?;
    let routes = routes(app, provider, &keys, &flow.purpose).await?;
    let redirect = flow_callback(app, provider, &flow.purpose);
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect.as_str()),
        ("client_id", keys.client_id.as_str()),
        ("client_secret", keys.client_secret.as_str()),
        ("code_verifier", flow.verifier.as_str()),
    ];
    let response = token_client(app, provider)
        .post(&routes.token)
        .header("Accept", "application/json")
        .form(&form)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(LoginError::Rejected);
    }
    let answer: TokenAnswer = crate::netguard::read_json(response)
        .await
        .map_err(|_| LoginError::Rejected)?;
    Ok(OAuthTokens {
        access_token: answer.access_token,
        refresh_token: answer.refresh_token,
        expires_at_ms: now_ms()
            .saturating_add(answer.expires_in.unwrap_or(3_600).saturating_mul(1_000)),
        scopes: scopes_from(&answer.scope),
    })
}

fn id_text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_i64().map(|id| id.to_string()))
}

fn name_or(value: &Value, fallback: &str) -> String {
    value
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn host_of(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_ascii_lowercase()
}

/// Maps a provider's user object onto a profile. Instances are part of the id, so the same
/// number on two GitLab servers is never the same person.
pub fn profile_from_json(
    provider: &str,
    instance_host: &str,
    user: &Value,
) -> Option<ExternalProfile> {
    if provider == "patreon" {
        return patreon_profile(user);
    }
    let (id, handle, name, avatar) = match provider {
        "github" => (
            &user["id"],
            &user["login"],
            &user["name"],
            &user["avatar_url"],
        ),
        "gitlab" => (
            &user["id"],
            &user["username"],
            &user["name"],
            &user["avatar_url"],
        ),
        "codeberg" | "forgejo" | "gitea" => (
            &user["id"],
            &user["login"],
            &user["full_name"],
            &user["avatar_url"],
        ),
        "fluxer" => (
            &user["id"],
            &user["username"],
            &user["global_name"],
            &Value::Null,
        ),
        // Google has no public user name, so the account's own name serves as the handle.
        "google" => (&user["sub"], &user["name"], &user["name"], &user["picture"]),
        "twitch" => {
            let entry = &user["data"][0];
            (
                &entry["id"],
                &entry["login"],
                &entry["display_name"],
                &entry["profile_image_url"],
            )
        }
        _ => return None,
    };
    let id = id_text(id)?;
    let handle = handle.as_str()?.to_owned();
    let subject = if instance_host.is_empty() {
        id
    } else {
        format!("{instance_host}:{id}")
    };
    Some(ExternalProfile {
        provider: provider.to_owned(),
        subject,
        display_name: name_or(name, &handle),
        handle,
        avatar_url: avatar.as_str().unwrap_or_default().to_owned(),
        email: verified_email(provider, user),
    })
}

/// Patreon's identity document: its user's number, page name, full name and picture. A patron
/// without a page of their own has no page name, so the full name serves as the handle.
fn patreon_profile(user: &Value) -> Option<ExternalProfile> {
    let data = &user["data"];
    let id = id_text(&data["id"]).filter(|id| !id.is_empty())?;
    let attributes = &data["attributes"];
    let full_name = attributes["full_name"].as_str().unwrap_or_default().trim();
    let handle = attributes["vanity"]
        .as_str()
        .map(str::trim)
        .filter(|vanity| !vanity.is_empty())
        .unwrap_or(full_name);
    let handle = if handle.is_empty() {
        id.as_str()
    } else {
        handle
    }
    .to_owned();
    Some(ExternalProfile {
        provider: "patreon".to_owned(),
        subject: id,
        display_name: name_or(&attributes["full_name"], &handle),
        handle,
        avatar_url: attributes["image_url"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        email: None,
    })
}

/// Fetches the signed-in user.
pub async fn fetch_profile(
    app: &App,
    provider: &str,
    access_token: &str,
) -> Result<ExternalProfile, LoginError> {
    let keys = provider_keys(app, provider)
        .await?
        .ok_or(LoginError::NotConfigured)?;
    let endpoints = &app.endpoints;
    let (url, host, client): (String, String, &reqwest::Client) = match provider {
        "github" => (
            format!("{}/user", endpoints.github_api),
            String::new(),
            &app.http,
        ),
        "twitch" => (
            format!("{}/users", endpoints.twitch_api),
            String::new(),
            &app.http,
        ),
        "google" => (endpoints.google_userinfo.clone(), String::new(), &app.http),
        "patreon" => (
            format!("{}{PATREON_IDENTITY}", endpoints.patreon),
            String::new(),
            &app.http,
        ),
        "gitlab" => {
            let base = instance_url(app, &keys, "https://gitlab.com")?;
            (
                format!("{}/api/v4/user", trimmed(&base)),
                host_of(&base),
                client_for(app),
            )
        }
        "codeberg" | "forgejo" | "gitea" => {
            let default = if provider == "codeberg" {
                "https://codeberg.org"
            } else {
                ""
            };
            let base = instance_url(app, &keys, default)?;
            (
                format!("{}/api/v1/user", trimmed(&base)),
                host_of(&base),
                client_for(app),
            )
        }
        "fluxer" => {
            let api = fluxer_api(app, &keys).await?;
            let host = Url::parse(&api)
                .map(|url| host_of(&url))
                .unwrap_or_default();
            (format!("{api}/v1/users/@me"), host, client_for(app))
        }
        _ => return Err(LoginError::NotConfigured),
    };
    let mut request = client
        .get(url)
        .bearer_auth(access_token)
        .header("Accept", "application/json")
        .header(
            "User-Agent",
            concat!("SyrnykCast/", env!("CARGO_PKG_VERSION")),
        );
    if provider == "twitch" {
        request = request.header("Client-Id", &keys.client_id);
    }
    let response = request.send().await?;
    if !response.status().is_success() {
        return Err(LoginError::Rejected);
    }
    let user: Value = crate::netguard::read_json(response)
        .await
        .map_err(|_| LoginError::BadProfile)?;
    profile_from_json(provider, &host, &user).ok_or(LoginError::BadProfile)
}

/// Extracts the numeric id from a Steam claimed id.
#[must_use]
pub fn steam_id_from_claim(claimed: &str) -> Option<&str> {
    let id = claimed.strip_prefix(STEAM_ID_PREFIX)?;
    (id.len() == 17 && id.bytes().all(|byte| byte.is_ascii_digit())).then_some(id)
}

/// Fields Steam must have signed, so a valid signature cannot be reused with altered values.
const STEAM_SIGNED_FIELDS: [&str; 6] = [
    "op_endpoint",
    "claimed_id",
    "identity",
    "return_to",
    "response_nonce",
    "assoc_handle",
];

/// Checks that the answer comes from the expected endpoint and signs every important field.
#[must_use]
pub fn steam_answer_is_complete(query: &HashMap<String, String>, endpoint: &str) -> bool {
    let signed: Vec<&str> = query
        .get("openid.signed")
        .map_or_else(Vec::new, |list| list.split(',').collect());
    query.get("openid.mode").map(String::as_str) == Some("id_res")
        && query.get("openid.op_endpoint").map(String::as_str) == Some(endpoint)
        && STEAM_SIGNED_FIELDS
            .iter()
            .all(|field| signed.contains(field))
}

/// Verifies a Steam OpenID answer with Steam itself.
pub async fn verify_steam(
    app: &App,
    query: &HashMap<String, String>,
    state: &str,
) -> Result<ExternalProfile, LoginError> {
    let expected_return = format!("{}?state={state}", callback_url(app, "steam"));
    if query.get("openid.return_to").map(String::as_str) != Some(expected_return.as_str()) {
        return Err(LoginError::BadState);
    }
    let claimed = query
        .get("openid.claimed_id")
        .ok_or(LoginError::BadProfile)?;
    if query.get("openid.identity") != Some(claimed) {
        return Err(LoginError::BadProfile);
    }
    let steam_id = steam_id_from_claim(claimed)
        .ok_or(LoginError::BadProfile)?
        .to_owned();
    let mut form: Vec<(&str, &str)> = query
        .iter()
        .filter(|(key, _)| key.starts_with("openid.") && key.as_str() != "openid.mode")
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    form.push(("openid.mode", "check_authentication"));
    let answer = app
        .http
        .post(&app.endpoints.steam_openid)
        .form(&form)
        .send()
        .await?
        .text()
        .await?;
    if !answer.lines().any(|line| line.trim() == "is_valid:true") {
        return Err(LoginError::Rejected);
    }
    let fallback = format!("Steam-{}", &steam_id[steam_id.len() - 6..]);
    let (display_name, avatar_url) = steam_public_profile(app, &steam_id)
        .await
        .unwrap_or((fallback, String::new()));
    Ok(ExternalProfile {
        provider: "steam".into(),
        handle: steam_id.clone(),
        subject: steam_id,
        display_name,
        avatar_url,
        email: None,
    })
}

fn xml_cdata<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}><![CDATA[");
    let start = xml.find(&open)? + open.len();
    let length = xml[start..].find("]]>")?;
    Some(xml[start..start + length].trim())
}

/// Reads the public name and picture. Steam needs no key for this.
async fn steam_public_profile(app: &App, steam_id: &str) -> Option<(String, String)> {
    let url = format!("{}/{steam_id}?xml=1", app.endpoints.steam_profiles);
    let xml = app
        .http
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .text()
        .await
        .ok()?;
    let name = xml_cdata(&xml, "steamID")
        .filter(|name| !name.is_empty())?
        .to_owned();
    let avatar = xml_cdata(&xml, "avatarMedium")
        .filter(|url| url.starts_with("https://"))
        .unwrap_or_default()
        .to_owned();
    Some((name, avatar))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identities_use_permanent_ids_and_include_the_instance() {
        let user = json!({"id": 42, "username": "olena", "name": "Олена"});
        let first = profile_from_json("gitlab", "gitlab.com", &user).unwrap();
        let second = profile_from_json("gitlab", "gitlab.example.ua", &user).unwrap();
        assert_eq!(first.subject, "gitlab.com:42");
        assert_ne!(first.subject, second.subject);
    }

    #[test]
    fn missing_name_falls_back_to_the_handle() {
        let user = json!({"id": 1, "login": "taras", "name": null});
        assert_eq!(
            profile_from_json("github", "", &user).unwrap().display_name,
            "taras"
        );
        assert!(profile_from_json("github", "", &json!({"login": "x"})).is_none());
    }

    #[test]
    fn a_google_person_is_known_by_the_permanent_id_and_only_a_verified_address_is_read() {
        let user = json!({"sub": "1093", "name": "Олена", "picture": "https://x.example/a.png", "email": "o@example.ua"});
        let profile = profile_from_json("google", "", &user).unwrap();
        assert_eq!(profile.subject, "1093");
        assert_eq!(profile.display_name, "Олена");
        assert_eq!(profile.email, None, "an unverified address is ignored");
        let verified = json!({"sub": "1093", "name": "Олена", "email": "o@example.ua", "email_verified": true});
        let profile = profile_from_json("google", "", &verified).unwrap();
        assert_eq!(profile.email.as_deref(), Some("o@example.ua"));
        assert!(
            !format!("{profile:?}").contains("example.ua"),
            "the address never reaches a log"
        );
        assert_eq!(GOOGLE_SCOPE, "openid profile email");
    }

    #[test]
    fn twitch_profile_is_read_from_the_data_array() {
        let user = json!({"data": [{"id": "5", "login": "olena", "display_name": "Олена"}]});
        let profile = profile_from_json("twitch", "", &user).unwrap();
        assert_eq!(
            (profile.subject.as_str(), profile.display_name.as_str()),
            ("5", "Олена")
        );
        assert_eq!(profile.email, None);
        let with_address =
            json!({"data": [{"id": "5", "login": "olena", "email": "o@example.ua"}]});
        let profile = profile_from_json("twitch", "", &with_address).unwrap();
        assert_eq!(profile.email.as_deref(), Some("o@example.ua"));
    }

    #[test]
    fn only_real_steam_claims_are_accepted() {
        assert_eq!(
            steam_id_from_claim("https://steamcommunity.com/openid/id/76561197960287930"),
            Some("76561197960287930")
        );
        for bad in [
            "https://steamcommunity.com/openid/id/1",
            "https://steamcommunity.com.evil.example/openid/id/76561197960287930",
            "http://steamcommunity.com/openid/id/76561197960287930",
            "https://steamcommunity.com/openid/id/7656119796028793a",
        ] {
            assert_eq!(steam_id_from_claim(bad), None, "{bad}");
        }
    }

    #[test]
    fn steam_answers_must_sign_the_identity() {
        let endpoint = "https://steamcommunity.com/openid/login";
        let mut query: HashMap<String, String> = [
            ("openid.mode", "id_res"),
            ("openid.op_endpoint", endpoint),
            (
                "openid.signed",
                "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle",
            ),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
        assert!(steam_answer_is_complete(&query, endpoint));
        query.insert(
            "openid.signed".into(),
            "signed,op_endpoint,return_to,response_nonce,assoc_handle".into(),
        );
        assert!(
            !steam_answer_is_complete(&query, endpoint),
            "claimed_id is not signed"
        );
        query.insert(
            "openid.signed".into(),
            "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle".into(),
        );
        query.insert(
            "openid.op_endpoint".into(),
            "https://evil.example/openid/login".into(),
        );
        assert!(!steam_answer_is_complete(&query, endpoint));
    }

    #[test]
    fn steam_profile_fields_are_read_from_cdata() {
        let xml = "<profile><steamID><![CDATA[Олена]]></steamID><avatarMedium><![CDATA[https://a.example/m.jpg]]></avatarMedium></profile>";
        assert_eq!(xml_cdata(xml, "steamID"), Some("Олена"));
        assert_eq!(
            xml_cdata(xml, "avatarMedium"),
            Some("https://a.example/m.jpg")
        );
        assert_eq!(xml_cdata(xml, "missing"), None);
    }

    #[test]
    fn keys_do_not_appear_in_debug_output() {
        let keys = ProviderKeys {
            client_id: "id".into(),
            client_secret: "very-secret".into(),
            base_url: String::new(),
        };
        assert!(!format!("{keys:?}").contains("very-secret"));
    }
}
