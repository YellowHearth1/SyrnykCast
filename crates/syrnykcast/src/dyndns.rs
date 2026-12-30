//! Dynamic DNS: keeps the site's own name on the home address when the internet provider changes
//! it (В-738).
//!
//! For a home connection with a public but changing IPv4 address. The server learns its outside
//! address — its own when it has a public one, from the router over NAT-PMP when the router
//! answers, otherwise from the two address services the setup wizard asks — and writes it into
//! the `A` record of the host of `base_url` at the service the owner chose. The
//! record stays "DNS only": visitors reach this computer directly, so video works as with a
//! static address and no intermediary sees the traffic. An address that is not public (the
//! router's outside address behind CGNAT) is never written: the owner's check says that only a
//! tunnel or a VPS helps then.

use crate::app::App;
use crate::config::{Config, DyndnsProvider};
use crate::crypto::SecretBox;
use crate::netguard::{GuardedClient, is_public_ip, read_capped};
use crate::system_files::{self, SystemFile};
use crate::tunnel::{TokenError, write_private};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_bridge::now_ms;
use tokio::sync::Notify;

/// File in the data directory holding the sealed token of the DNS service.
pub(crate) const TOKEN_FILE: &str = "dyndns.sealed";
/// Label the token is sealed under, so it cannot be swapped with another secret.
const TOKEN_LABEL: &str = "dyndns_token";
/// Cloudflare API tokens are 40 characters and deSEC tokens 28; this range only catches paste
/// errors such as an empty field or a whole page.
const TOKEN_LENGTH: std::ops::RangeInclusive<usize> = 16..=512;
/// How often the outside address is found out anew. deSEC allows two updates per two minutes for a
/// domain, and the record is written only when the address changed, so this stays far below.
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);
/// How often this computer and its router are asked in between, which costs one small packet at
/// home; the address services are not asked without a sign of a new address. Also the shortest time
/// between two checks and the first wait after a failed one.
const LOOK_EVERY: Duration = Duration::from_secs(30);
/// The record is written again after this long even without a change, which repairs a record
/// someone edited by hand in the meantime.
const REFRESH_EVERY: Duration = Duration::from_secs(60 * 60);
/// Longest wait for one answer of a DNS service.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Answers of both services are a few hundred bytes; anything far larger is not theirs.
const ANSWER_LIMIT: usize = 64 * 1024;
/// Longest error text kept for the owner's check.
const DETAIL_LIMIT: usize = 300;
/// Cloudflare's "automatic" time to live: five minutes for records that are DNS only. So long do
/// visitors go to the old address.
const CLOUDFLARE_AUTOMATIC_TTL: u32 = 1;
/// The shortest time to live Cloudflare allows everybody, in seconds.
const CLOUDFLARE_SHORT_TTL: u32 = 60;

/// Addresses of the DNS services; tests replace them with a local server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// Root of Cloudflare's API, without a trailing slash.
    pub cloudflare_api: String,
    /// deSEC's dyndns2 update address.
    pub desec_update: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            cloudflare_api: "https://api.cloudflare.com/client/v4".to_owned(),
            desec_update: "https://update.dedyn.io/".to_owned(),
        }
    }
}

/// What dynamic DNS is doing, for the owner's checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Dynamic DNS is not in the settings.
    Off,
    /// It is on, but no token was saved.
    NoToken,
    /// Started, first check not finished yet.
    Waiting,
    /// The record holds the current outside address.
    Current,
    /// The router's outside address is not public: no DNS record can bring visitors here.
    NoPublicAddress,
    /// The last attempt failed; the detail says why.
    Failed,
}

/// The state of dynamic DNS and the last thing worth telling the owner.
#[derive(Debug, Clone, Serialize)]
pub struct DyndnsStatus {
    /// Current phase.
    pub phase: Phase,
    /// Outside address found at the last check.
    pub address: Option<Ipv4Addr>,
    /// Why the last attempt failed.
    pub detail: String,
    /// When the last check finished.
    pub checked_ms: i64,
}

/// Shared dynamic DNS state.
#[derive(Debug)]
pub struct DyndnsState {
    status: Mutex<DyndnsStatus>,
    /// The internet is back after a break, maybe with another address.
    back: Notify,
}

impl Default for DyndnsState {
    fn default() -> Self {
        Self {
            status: Mutex::new(DyndnsStatus {
                phase: Phase::Off,
                address: None,
                detail: String::new(),
                checked_ms: now_ms(),
            }),
            back: Notify::new(),
        }
    }
}

impl DyndnsState {
    /// A copy of the current state.
    #[must_use]
    pub fn status(&self) -> DyndnsStatus {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A lasting connection to a platform is there again. Providers change the address together
    /// with a break of the line, so the address is looked at now and not minutes later.
    pub fn connection_is_back(&self) {
        self.back.notify_one();
    }

    fn set(&self, phase: Phase, address: Option<Ipv4Addr>, detail: &str) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        status.phase = phase;
        status.address = address;
        status.detail = detail.chars().take(DETAIL_LIMIT).collect();
        status.checked_ms = now_ms();
    }
}

fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join(TOKEN_FILE)
}

/// True when the text can be a token of either service: one word of URL-safe characters.
#[must_use]
pub fn token_looks_valid(token: &str) -> bool {
    TOKEN_LENGTH.contains(&token.len())
        && token.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'+' | b'/' | b'=')
        })
}

/// Seals the token into the data directory, readable by the server's user only.
///
/// # Errors
/// Fails when sealing or writing fails.
pub fn save_token(secrets: &SecretBox, data_dir: &Path, token: &str) -> Result<(), TokenError> {
    let sealed = secrets.seal(TOKEN_LABEL, token.as_bytes())?;
    write_private(&token_path(data_dir), &sealed)?;
    Ok(())
}

/// Removes the saved token, when the owner turns dynamic DNS off.
pub fn forget_token(data_dir: &Path) {
    // A missing file is the wanted result already.
    let _ = std::fs::remove_file(token_path(data_dir));
}

/// The saved token, if there is one and it opens with this site's key.
#[must_use]
pub fn load_token(secrets: &SecretBox, data_dir: &Path) -> Option<String> {
    let sealed = std::fs::read(token_path(data_dir)).ok()?;
    let plain = secrets.open(TOKEN_LABEL, &sealed).ok()?;
    String::from_utf8(plain).ok()
}

/// Where the outside address came from and whether visitors can use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutsideAddress {
    /// A public address: this computer's own, the router's, or two services agreeing.
    Public(Ipv4Addr),
    /// The router's outside address is private or shared (CGNAT).
    NotPublic(Ipv4Addr),
    /// Nothing answered.
    Unknown,
}

/// Decides from what this computer and its router report, before any outside service is asked.
#[must_use]
pub fn judge_local_facts(own: Option<Ipv4Addr>, router: Option<Ipv4Addr>) -> OutsideAddress {
    if let Some(own) = own.filter(|ip| is_public_ip(IpAddr::V4(*ip))) {
        return OutsideAddress::Public(own);
    }
    match router {
        Some(ip) if is_public_ip(IpAddr::V4(ip)) => OutsideAddress::Public(ip),
        Some(ip) => OutsideAddress::NotPublic(ip),
        None => OutsideAddress::Unknown,
    }
}

/// Finds the outside address: this computer's own when public, then the router's, then the two
/// address services. Behind a router without NAT-PMP the services cannot tell CGNAT apart; the
/// setup wizard's network check covers that case.
pub async fn outside_address(guarded: &GuardedClient) -> OutsideAddress {
    match local_facts().await {
        OutsideAddress::Unknown => crate::wizard::public_ipv4(guarded)
            .await
            .map_or(OutsideAddress::Unknown, OutsideAddress::Public),
        known => known,
    }
}

/// What this computer and its router say by themselves.
async fn local_facts() -> OutsideAddress {
    let router = match system_files::read(SystemFile::Routes)
        .and_then(|routes| crate::wizard::parse_gateway(&routes))
    {
        Some(gateway) => crate::wizard::router_external_address(gateway).await,
        None => None,
    };
    judge_local_facts(crate::wizard::local_ipv4(), router)
}

/// The address video should be announced on at startup when dynamic DNS is on: the record may
/// still hold yesterday's address, so the current one is asked for directly.
pub async fn startup_announce(config: &Config) -> Option<Ipv4Addr> {
    if config.dyndns.provider == DyndnsProvider::None {
        return None;
    }
    let guarded = GuardedClient::new().ok()?;
    match outside_address(&guarded).await {
        OutsideAddress::Public(address) => Some(address),
        OutsideAddress::NotPublic(_) | OutsideAddress::Unknown => None,
    }
}

/// Whether the record had to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The record already held the address.
    Unchanged,
    /// The record was written.
    Written,
}

/// Why an update failed, in words the owner's check shows.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// The service refused the token.
    #[error("служба DNS не прийняла токен: створіть новий із правом змінювати DNS цього домену")]
    BadToken,
    /// No Cloudflare zone holds the site's name.
    #[error("у цьому обліковому записі Cloudflare немає домену для {0}")]
    NoZone(String),
    /// The name has several `A` records, so it is unclear which one is the site's.
    #[error("для {0} у Cloudflare кілька записів A: залиште один")]
    SeveralRecords(String),
    /// The record is proxied, so visitors would pass through Cloudflare without the owner having
    /// agreed to it, and video could not reach this computer.
    #[error(
        "запис {0} у Cloudflare іде через проксі (помаранчева хмарка); перемкніть його на «DNS only»"
    )]
    Proxied(String),
    /// The service asked to slow down.
    #[error("служба DNS просить зачекати з оновленнями")]
    RateLimited,
    /// The service answered with an error.
    #[error("служба DNS відповіла: {0}")]
    Refused(String),
    /// The service could not be reached.
    #[error("немає зв'язку зі службою DNS: {0}")]
    Network(String),
}

/// Writes the address into the record of `hostname` at the chosen service.
///
/// # Errors
/// Fails when the service refuses the token or the change, or cannot be reached.
pub async fn update(
    http: &reqwest::Client,
    endpoints: &Endpoints,
    provider: DyndnsProvider,
    token: &str,
    hostname: &str,
    address: Ipv4Addr,
) -> Result<Outcome, UpdateError> {
    match provider {
        DyndnsProvider::None => Ok(Outcome::Unchanged),
        DyndnsProvider::Cloudflare => {
            cloudflare_update(http, &endpoints.cloudflare_api, token, hostname, address).await
        }
        DyndnsProvider::Desec => {
            desec_update(http, &endpoints.desec_update, token, hostname, address).await
        }
    }
}

/// Cloudflare's answer envelope.
#[derive(Debug, Deserialize)]
struct Envelope<T> {
    success: bool,
    #[serde(default)]
    errors: Vec<ApiMessage>,
    result: Option<T>,
}

#[derive(Debug, Deserialize)]
struct ApiMessage {
    #[serde(default)]
    message: String,
}

#[derive(Debug, Deserialize)]
struct Zone {
    id: String,
}

#[derive(Debug, Deserialize)]
struct Record {
    id: String,
    content: String,
    #[serde(default)]
    proxied: bool,
    #[serde(default)]
    ttl: u32,
}

/// Identifiers from Cloudflare go into request paths, so only plain ones are accepted.
fn plain_id(id: &str) -> Result<&str, UpdateError> {
    if !id.is_empty() && id.len() <= 64 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        Ok(id)
    } else {
        Err(UpdateError::Refused(
            "незвичний ідентифікатор у відповіді".to_owned(),
        ))
    }
}

/// The name and its parent domains down to two labels: the zone is one of them.
fn zone_candidates(hostname: &str) -> Vec<&str> {
    let mut candidates = Vec::new();
    let mut rest = hostname;
    while rest.contains('.') {
        candidates.push(rest);
        match rest.split_once('.') {
            Some((_, parent)) => rest = parent,
            None => break,
        }
    }
    candidates
}

async fn cloudflare_call<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
    token: &str,
) -> Result<T, UpdateError> {
    let response = request
        .bearer_auth(token)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|error| UpdateError::Network(error.without_url().to_string()))?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(UpdateError::BadToken);
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(UpdateError::RateLimited);
    }
    let body = read_capped(response, ANSWER_LIMIT)
        .await
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    let envelope: Envelope<T> = serde_json::from_slice(&body)
        .map_err(|_| UpdateError::Refused(format!("незрозуміла відповідь ({status})")))?;
    match envelope.result {
        Some(result) if envelope.success => Ok(result),
        _ => Err(UpdateError::Refused(
            envelope
                .errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
                .join("; "),
        )),
    }
}

async fn cloudflare_zone(
    http: &reqwest::Client,
    api: &str,
    token: &str,
    hostname: &str,
) -> Result<String, UpdateError> {
    for candidate in zone_candidates(hostname) {
        let zones: Vec<Zone> = cloudflare_call(
            http.get(format!("{api}/zones"))
                .query(&[("name", candidate)]),
            token,
        )
        .await?;
        if let Some(zone) = zones.first() {
            return Ok(plain_id(&zone.id)?.to_owned());
        }
    }
    Err(UpdateError::NoZone(hostname.to_owned()))
}

async fn cloudflare_update(
    http: &reqwest::Client,
    api: &str,
    token: &str,
    hostname: &str,
    address: Ipv4Addr,
) -> Result<Outcome, UpdateError> {
    let zone = cloudflare_zone(http, api, token, hostname).await?;
    let records_url = format!("{api}/zones/{zone}/dns_records");
    let records: Vec<Record> = cloudflare_call(
        http.get(&records_url)
            .query(&[("type", "A"), ("name", hostname)]),
        token,
    )
    .await?;
    let content = address.to_string();
    match records.as_slice() {
        [] => {
            let _: serde_json::Value = cloudflare_call(
                http.post(&records_url).json(&serde_json::json!({
                    "type": "A",
                    "name": hostname,
                    "content": content,
                    "ttl": CLOUDFLARE_SHORT_TTL,
                    "proxied": false,
                })),
                token,
            )
            .await?;
            Ok(Outcome::Written)
        }
        [record] if record.proxied => Err(UpdateError::Proxied(hostname.to_owned())),
        [record] => {
            let mut change = serde_json::Map::new();
            if record.content != content {
                change.insert("content".to_owned(), content.into());
            }
            // A time the owner chose stays; the automatic one is too long for a changing address.
            if record.ttl == CLOUDFLARE_AUTOMATIC_TTL {
                change.insert("ttl".to_owned(), CLOUDFLARE_SHORT_TTL.into());
            }
            if change.is_empty() {
                return Ok(Outcome::Unchanged);
            }
            let id = plain_id(&record.id)?;
            let _: serde_json::Value = cloudflare_call(
                http.patch(format!("{records_url}/{id}")).json(&change),
                token,
            )
            .await?;
            Ok(Outcome::Written)
        }
        _ => Err(UpdateError::SeveralRecords(hostname.to_owned())),
    }
}

async fn desec_update(
    http: &reqwest::Client,
    url: &str,
    token: &str,
    hostname: &str,
    address: Ipv4Addr,
) -> Result<Outcome, UpdateError> {
    let address = address.to_string();
    let response = http
        .get(url)
        .query(&[
            ("hostname", hostname),
            ("myipv4", address.as_str()),
            // Keeps an IPv6 record the owner may have; without it deSEC would remove it.
            ("myipv6", "preserve"),
        ])
        .header(reqwest::header::AUTHORIZATION, format!("Token {token}"))
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|error| UpdateError::Network(error.without_url().to_string()))?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(UpdateError::BadToken);
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(UpdateError::RateLimited);
    }
    let body = read_capped(response, ANSWER_LIMIT)
        .await
        .map_err(|error| UpdateError::Network(error.to_string()))?;
    let answer = String::from_utf8_lossy(&body);
    let answer = answer.trim();
    match (status.is_success(), answer.split_whitespace().next()) {
        (true, Some("good")) => Ok(Outcome::Written),
        (true, Some("nochg")) => Ok(Outcome::Unchanged),
        _ => Err(UpdateError::Refused(
            answer.chars().take(DETAIL_LIMIT).collect(),
        )),
    }
}

/// Keeps the record current while the server runs. Does nothing unless dynamic DNS is on.
pub async fn run(app: Arc<App>, endpoints: Endpoints) {
    let provider = app.config.dyndns.provider;
    if provider == DyndnsProvider::None {
        return;
    }
    let Some(hostname) = app.config.base_url.host_str().map(str::to_owned) else {
        return;
    };
    app.dyndns.set(Phase::Waiting, None, "");
    let mut record = SiteRecord {
        provider,
        hostname,
        endpoints,
        written: None,
        announced: None,
    };
    let mut failures = 0;
    loop {
        let (known, wait) = match load_token(&app.secrets, &app.config.data_dir) {
            None => {
                app.dyndns.set(Phase::NoToken, None, "");
                (None, CHECK_EVERY)
            }
            Some(token) => {
                let (address, soon) = record.check(&app, &token).await;
                failures = if soon { failures + 1 } else { 0 };
                (Some(address), wait_after(failures))
            }
        };
        rest(&app.dyndns, known, wait, LOOK_EVERY, local_facts).await;
    }
}

/// How long until the next check: the usual time, less after a check that a broken line spoiled.
fn wait_after(failures: u32) -> Duration {
    match failures {
        0 => CHECK_EVERY,
        failures => (LOOK_EVERY * 2_u32.pow((failures - 1).min(4))).min(CHECK_EVERY),
    }
}

/// Waits for the next check, less when something tells of a new address: this computer or the
/// router has another one, or a connection to a platform is back after a break.
async fn rest<Look: Future<Output = OutsideAddress>>(
    state: &DyndnsState,
    known: Option<OutsideAddress>,
    wait: Duration,
    look_every: Duration,
    look: impl Fn() -> Look,
) {
    let Some(known) = known else {
        return tokio::time::sleep(wait).await;
    };
    let checked = tokio::time::Instant::now();
    loop {
        let left = wait.saturating_sub(checked.elapsed());
        if left.is_zero() {
            return;
        }
        tokio::select! {
            () = tokio::time::sleep(left.min(look_every)) => {
                let now = look().await;
                if now != OutsideAddress::Unknown && now != known {
                    return;
                }
            }
            () = state.back.notified() => {
                return tokio::time::sleep_until(checked + look_every).await;
            }
        }
    }
}

/// The record of this site and what is known to be in it.
struct SiteRecord {
    provider: DyndnsProvider,
    hostname: String,
    endpoints: Endpoints,
    written: Option<(Ipv4Addr, Instant)>,
    /// The address the relay gives new sessions; the server started on the current one.
    announced: Option<Ipv4Addr>,
}

impl SiteRecord {
    /// Finds the outside address and brings the record up to it. The second value says that the
    /// line failed and not the owner's settings, so another try soon makes sense.
    async fn check(&mut self, app: &App, token: &str) -> (OutsideAddress, bool) {
        let found = outside_address(&app.guarded).await;
        let address = match found {
            OutsideAddress::NotPublic(address) => {
                app.dyndns.set(Phase::NoPublicAddress, Some(address), "");
                return (found, false);
            }
            OutsideAddress::Unknown => {
                app.dyndns
                    .set(Phase::Failed, None, "не вдалося дізнатися зовнішню адресу");
                return (found, true);
            }
            OutsideAddress::Public(address) => address,
        };
        // Video follows the new address at once, without a restart: whoever connects from now on
        // gets it, even before the DNS record changes.
        if self.announced != Some(address) {
            app.media.set_announce_ip(IpAddr::V4(address));
            self.announced = Some(address);
        }
        let fresh = self
            .written
            .is_some_and(|(last, at)| last == address && at.elapsed() < REFRESH_EVERY);
        if fresh {
            app.dyndns.set(Phase::Current, Some(address), "");
            return (found, false);
        }
        match update(
            &app.http,
            &self.endpoints,
            self.provider,
            token,
            &self.hostname,
            address,
        )
        .await
        {
            Ok(outcome) => {
                if outcome == Outcome::Written {
                    tracing::info!(%address, "dynamic DNS record written");
                }
                self.written = Some((address, Instant::now()));
                app.dyndns.set(Phase::Current, Some(address), "");
                (found, false)
            }
            Err(error) => {
                tracing::warn!(%error, "dynamic DNS update failed");
                app.dyndns
                    .set(Phase::Failed, Some(address), &error.to_string());
                (found, matches!(error, UpdateError::Network(_)))
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use axum::extract::{Query, State};
    use axum::http::HeaderMap;
    use axum::routing::get;
    use axum::{Json, Router};
    use std::collections::HashMap;

    const TOKEN: &str = "cf-token-0123456789abcdefghijklmnopqrstuv";
    const HOME: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 23);

    /// Requests the fake service saw: method, path with query, and the authorization header.
    type Seen = Arc<Mutex<Vec<String>>>;

    async fn serve(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{address}")
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().build().unwrap()
    }

    /// A Cloudflare API with one zone `example.ua` and the given `A` records.
    async fn fake_cloudflare(records: serde_json::Value, seen: Seen) -> String {
        fn note(seen: &Seen, line: String) {
            seen.lock().unwrap().push(line);
        }
        let router = Router::new()
            .route(
                "/zones",
                get(
                    |State((seen, _)): State<(Seen, serde_json::Value)>,
                     headers: HeaderMap,
                     Query(query): Query<HashMap<String, String>>| async move {
                        let auth = headers["authorization"].to_str().unwrap().to_owned();
                        note(&seen, format!("GET zones {} {auth}", query["name"]));
                        if auth != format!("Bearer {TOKEN}") {
                            return (StatusCode::FORBIDDEN, Json(serde_json::json!({"success": false})));
                        }
                        let result = if query["name"] == "example.ua" {
                            serde_json::json!([{ "id": "0123abcd" }])
                        } else {
                            serde_json::json!([])
                        };
                        (StatusCode::OK, Json(serde_json::json!({"success": true, "errors": [], "result": result})))
                    },
                ),
            )
            .route(
                "/zones/0123abcd/dns_records",
                get(
                    |State((seen, records)): State<(Seen, serde_json::Value)>,
                     Query(query): Query<HashMap<String, String>>| async move {
                        note(&seen, format!("GET records {} {}", query["type"], query["name"]));
                        Json(serde_json::json!({"success": true, "errors": [], "result": records}))
                    },
                )
                .post(
                    |State((seen, _)): State<(Seen, serde_json::Value)>,
                     Json(body): Json<serde_json::Value>| async move {
                        note(&seen, format!("POST {body}"));
                        Json(serde_json::json!({"success": true, "errors": [], "result": body}))
                    },
                ),
            )
            .route(
                "/zones/0123abcd/dns_records/{id}",
                axum::routing::patch(
                    |State((seen, _)): State<(Seen, serde_json::Value)>,
                     axum::extract::Path(id): axum::extract::Path<String>,
                     Json(body): Json<serde_json::Value>| async move {
                        note(&seen, format!("PATCH {id} {body}"));
                        Json(serde_json::json!({"success": true, "errors": [], "result": body}))
                    },
                ),
            )
            .with_state((seen, records));
        serve(router).await
    }

    async fn cloudflare_case(
        records: serde_json::Value,
        token: &str,
    ) -> (Result<Outcome, UpdateError>, Vec<String>) {
        let seen = Seen::default();
        let api = fake_cloudflare(records, Arc::clone(&seen)).await;
        let endpoints = Endpoints {
            cloudflare_api: api,
            desec_update: String::new(),
        };
        let result = update(
            &client(),
            &endpoints,
            DyndnsProvider::Cloudflare,
            token,
            "stream.example.ua",
            HOME,
        )
        .await;
        let lines = seen.lock().unwrap().clone();
        (result, lines)
    }

    #[tokio::test]
    async fn cloudflare_changes_only_a_stale_record_and_keeps_it_dns_only() {
        let (result, seen) = cloudflare_case(
            serde_json::json!([{ "id": "rec1", "content": "192.0.2.10", "proxied": false }]),
            TOKEN,
        )
        .await;
        assert_eq!(result.unwrap(), Outcome::Written);
        assert_eq!(
            seen,
            [
                format!("GET zones stream.example.ua Bearer {TOKEN}"),
                format!("GET zones example.ua Bearer {TOKEN}"),
                "GET records A stream.example.ua".to_owned(),
                "PATCH rec1 {\"content\":\"198.51.100.23\"}".to_owned(),
            ]
        );

        let (result, seen) = cloudflare_case(
            serde_json::json!([{ "id": "rec1", "content": "198.51.100.23", "proxied": false }]),
            TOKEN,
        )
        .await;
        assert_eq!(result.unwrap(), Outcome::Unchanged);
        assert!(!seen.iter().any(|line| line.starts_with("PATCH")));

        let (result, seen) = cloudflare_case(serde_json::json!([]), TOKEN).await;
        assert_eq!(result.unwrap(), Outcome::Written);
        let created: serde_json::Value =
            serde_json::from_str(seen.last().unwrap().strip_prefix("POST ").unwrap()).unwrap();
        assert_eq!(
            created["ttl"], 60,
            "visitors learn a new address in a minute"
        );
        assert_eq!(created["type"], "A");
        assert_eq!(created["name"], "stream.example.ua");
        assert_eq!(created["content"], "198.51.100.23");
        assert_eq!(created["proxied"], false);
    }

    #[tokio::test]
    async fn cloudflare_shortens_only_the_automatic_time() {
        let record = |ttl: u32| {
            serde_json::json!([
                { "id": "rec1", "content": "198.51.100.23", "proxied": false, "ttl": ttl }
            ])
        };
        let (result, seen) = cloudflare_case(record(1), TOKEN).await;
        assert_eq!(result.unwrap(), Outcome::Written);
        assert_eq!(seen.last().unwrap(), "PATCH rec1 {\"ttl\":60}");

        // The owner chose this one.
        let (result, seen) = cloudflare_case(record(3600), TOKEN).await;
        assert_eq!(result.unwrap(), Outcome::Unchanged);
        assert!(!seen.iter().any(|line| line.starts_with("PATCH")));
    }

    #[tokio::test]
    async fn cloudflare_refusals_are_explained_and_change_nothing() {
        let (result, _) = cloudflare_case(serde_json::json!([]), "wrong-token-0123456789").await;
        assert!(matches!(result, Err(UpdateError::BadToken)));

        // A proxied record would put Cloudflare between viewers and the site without the
        // owner's consent, so it is reported instead of changed.
        let (result, seen) = cloudflare_case(
            serde_json::json!([{ "id": "rec1", "content": "192.0.2.10", "proxied": true }]),
            TOKEN,
        )
        .await;
        assert!(matches!(result, Err(UpdateError::Proxied(_))));
        assert!(!seen.iter().any(|line| line.starts_with("PATCH")));

        let (result, _) = cloudflare_case(
            serde_json::json!([
                { "id": "rec1", "content": "192.0.2.10" },
                { "id": "rec2", "content": "192.0.2.11" }
            ]),
            TOKEN,
        )
        .await;
        assert!(matches!(result, Err(UpdateError::SeveralRecords(_))));

        let (result, _) = cloudflare_case(
            serde_json::json!([{ "id": "../../zones", "content": "192.0.2.10" }]),
            TOKEN,
        )
        .await;
        assert!(
            matches!(result, Err(UpdateError::Refused(_))),
            "odd ids never reach a path"
        );
    }

    #[tokio::test]
    async fn desec_gets_the_address_and_keeps_ipv6() {
        let seen = Seen::default();
        let router = Router::new()
            .route(
                "/",
                get(
                    |State(seen): State<Seen>,
                     headers: HeaderMap,
                     Query(query): Query<HashMap<String, String>>| async move {
                        let auth = headers["authorization"].to_str().unwrap().to_owned();
                        seen.lock().unwrap().push(format!(
                            "{} {} {} {auth}",
                            query["hostname"], query["myipv4"], query["myipv6"]
                        ));
                        if auth == "Token desec-token-0123456789" {
                            (StatusCode::OK, "good")
                        } else {
                            (StatusCode::UNAUTHORIZED, "badauth")
                        }
                    },
                ),
            )
            .with_state(Arc::clone(&seen));
        let endpoints = Endpoints {
            cloudflare_api: String::new(),
            desec_update: format!("{}/", serve(router).await),
        };
        let outcome = update(
            &client(),
            &endpoints,
            DyndnsProvider::Desec,
            "desec-token-0123456789",
            "stream.dedyn.io",
            HOME,
        )
        .await
        .unwrap();
        assert_eq!(outcome, Outcome::Written);
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            ["stream.dedyn.io 198.51.100.23 preserve Token desec-token-0123456789"]
        );
        let refused = update(
            &client(),
            &endpoints,
            DyndnsProvider::Desec,
            "another-token-0123456789",
            "stream.dedyn.io",
            HOME,
        )
        .await;
        assert!(matches!(refused, Err(UpdateError::BadToken)));
    }

    #[test]
    fn only_a_public_address_is_ever_written() {
        // A public resolver stands in for a home address: documentation ranges count as not public.
        let home = Ipv4Addr::new(149, 112, 112, 112);
        let router_cgnat = Ipv4Addr::new(100, 72, 5, 9);
        let lan = Ipv4Addr::new(192, 168, 1, 10);
        assert_eq!(
            judge_local_facts(Some(lan), Some(home)),
            OutsideAddress::Public(home)
        );
        assert_eq!(
            judge_local_facts(Some(lan), Some(router_cgnat)),
            OutsideAddress::NotPublic(router_cgnat)
        );
        assert_eq!(judge_local_facts(Some(lan), None), OutsideAddress::Unknown);
        // A VPS has the public address itself and needs no router.
        assert_eq!(
            judge_local_facts(Some(Ipv4Addr::new(9, 9, 9, 9)), None),
            OutsideAddress::Public(Ipv4Addr::new(9, 9, 9, 9))
        );
    }

    /// How long the server rests with these signs, when it looks every 50 ms.
    async fn rested(
        state: &DyndnsState,
        known: Option<OutsideAddress>,
        wait: Duration,
        sign: OutsideAddress,
    ) -> Duration {
        let started = Instant::now();
        rest(state, known, wait, Duration::from_millis(50), || {
            std::future::ready(sign)
        })
        .await;
        started.elapsed()
    }

    #[tokio::test]
    async fn a_sign_of_a_new_address_ends_the_wait() {
        let home = OutsideAddress::Public(HOME);
        let moved = OutsideAddress::Public(Ipv4Addr::new(198, 51, 100, 77));
        let long = Duration::from_secs(20);
        let short = Duration::from_millis(400);
        let state = DyndnsState::default();

        // The router says another address.
        assert!(rested(&state, Some(home), long, moved).await < long);
        // It says the same one, or nothing: the usual time passes.
        assert!(rested(&state, Some(home), short, home).await >= short);
        let silent = OutsideAddress::Unknown;
        assert!(rested(&state, Some(home), short, silent).await >= short);

        // A platform is connected again after a break, though the router says nothing. The
        // services are still asked no sooner than after one look's time.
        state.connection_is_back();
        let after = rested(&state, Some(home), long, silent).await;
        assert!(
            after < long && after >= Duration::from_millis(50),
            "{after:?}"
        );
        // One sign means one check.
        assert!(rested(&state, Some(home), short, silent).await >= short);

        // Without a token there is nothing to hurry for.
        assert!(rested(&state, None, short, moved).await >= short);
    }

    #[test]
    fn a_failed_check_is_repeated_soon_and_then_more_rarely() {
        let seconds: Vec<u64> = (0..8).map(|n| wait_after(n).as_secs()).collect();
        assert_eq!(seconds, [300, 30, 60, 120, 240, 300, 300, 300]);
    }

    #[test]
    fn the_zone_is_looked_for_from_the_full_name_down() {
        assert_eq!(
            zone_candidates("live.stream.example.ua"),
            ["live.stream.example.ua", "stream.example.ua", "example.ua"]
        );
        assert_eq!(zone_candidates("example.ua"), ["example.ua"]);
        assert!(zone_candidates("localhost").is_empty());
    }

    #[test]
    fn the_token_is_checked_and_sealed() {
        assert!(token_looks_valid(TOKEN));
        assert!(!token_looks_valid("short"));
        assert!(!token_looks_valid("two words-0123456789abc"));
        let dir = std::env::temp_dir().join(format!(
            "syrnyk-dyndns-token-{}",
            crate::crypto::random_id().unwrap()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let secrets = SecretBox::load_or_create(&dir.join("secret.key")).unwrap();
        save_token(&secrets, &dir, TOKEN).unwrap();
        assert!(
            !std::fs::read(token_path(&dir))
                .unwrap()
                .windows(12)
                .any(|w| w == &TOKEN.as_bytes()[..12])
        );
        assert_eq!(load_token(&secrets, &dir).as_deref(), Some(TOKEN));
        forget_token(&dir);
        assert_eq!(load_token(&secrets, &dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
