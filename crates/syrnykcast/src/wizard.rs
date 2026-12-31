//! Local setup wizard, reachable only from this computer.
//!
//! It runs separately from the site, on a random token, so domain and port changes work even when
//! the site itself is down. It never holds root rights: changes to Caddy and the firewall go
//! through `network-apply`, which the owner authorises explicitly.

use crate::config::{Config, DyndnsProvider, TunnelProvider};
use crate::crypto::random_token;
use crate::http::pages::{asset, embedded_text, empty_css, themes_css};
use crate::http::policy_for;
use crate::netguard::{GuardedClient, is_public_ip};
use crate::netplan::{self, CADDYFILE, NetworkPlan, site_exists, validate_domain};
use crate::{dyndns, tunnel, vps_relay};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::timeout;

/// A text in the owner's language: English when their browser asked for it, Ukrainian otherwise
/// (В-744). The wizard runs before the site exists, so it carries both texts itself.
macro_rules! tr {
    ($en:expr, $uk:literal, $english:literal) => {
        if $en { $english } else { $uk }
    };
}

/// [`tr!`] for a text with values filled in.
macro_rules! trf {
    ($en:expr, $uk:literal, $english:literal $(, $arg:expr)* $(,)?) => {
        if $en { format!($english $(, $arg)*) } else { format!($uk $(, $arg)*) }
    };
}
use url::Url;

const DEFAULT_PORT: u16 = 8765;
const NAT_PMP_PORT: u16 = 5351;
const NAT_PMP_TIMEOUT: Duration = Duration::from_millis(700);
const TOOL_TIMEOUT: Duration = Duration::from_secs(5);
const IP_HISTORY_KEPT: usize = 50;
const PUBLIC_IP_SERVICES: [&str; 2] = ["https://api.ipify.org", "https://icanhazip.com"];
/// Words providers commonly put in reverse DNS names of dynamic customer addresses.
const DYNAMIC_HINTS: [&str; 8] = [
    "dyn",
    "dhcp",
    "pool",
    "ppp",
    "dsl",
    "broadband",
    "cust",
    "client",
];

/// UDP ports offered for video, best first.
const MEDIA_PORTS: [(u16, &str, &str); 4] = [
    (
        3478,
        "Стандартний порт WebRTC. Найчастіше дозволений навіть у суворих мережах.",
        "The standard WebRTC port. Most often allowed even on strict networks.",
    ),
    (
        8189,
        "Звичний порт для WebRTC-серверів.",
        "A usual port for WebRTC servers.",
    ),
    (
        10000,
        "Запасний варіант, якщо перші зайняті.",
        "A fallback if the first ones are taken.",
    ),
    (
        50000,
        "Високий порт, рідко чимось зайнятий.",
        "A high port, rarely taken by anything.",
    ),
];

/// Local ports tried for the server, so a fresh install avoids programs already running.
const APP_PORTS: [u16; 4] = [8080, 8088, 18080, 28080];

struct Wizard {
    config_path: PathBuf,
    data_dir: PathBuf,
    token: String,
    origin_hosts: [String; 2],
    server: Mutex<Option<Child>>,
    guarded: GuardedClient,
    /// The owner's browser asked for English, as the last check or save said: «Apply» and
    /// «Start» send no choice of their own.
    english: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
struct Check {
    level: &'static str,
    /// A stable name for the page to act on, whatever the language: empty for most checks.
    id: &'static str,
    title: String,
    detail: String,
    fix: String,
}

impl Check {
    /// Names the check for the page (`wizard.js` acts on a few of them).
    const fn id(mut self, id: &'static str) -> Self {
        self.id = id;
        self
    }
}

fn check(
    level: &'static str,
    title: &str,
    detail: impl Into<String>,
    fix: impl Into<String>,
) -> Check {
    Check {
        level,
        id: "",
        title: title.to_owned(),
        detail: detail.into(),
        fix: fix.into(),
    }
}

fn default_config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| home().join(".config"), PathBuf::from)
        .join("syrnykcast")
}

fn default_data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map_or_else(|| home().join(".local/share"), PathBuf::from)
        .join("syrnykcast")
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// Default location of the configuration file.
#[must_use]
pub fn default_config_path() -> PathBuf {
    default_config_dir().join("config.toml")
}

fn write_private(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    }
    let temporary = path.with_extension("new");
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(temporary, path)
}

/// Creates a local-only configuration when none exists.
///
/// # Errors
/// Fails when the file cannot be written.
pub fn ensure_config(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    let data_dir = default_data_dir();
    let app_port = APP_PORTS
        .into_iter()
        .find(|port| tcp_port_free(*port))
        .unwrap_or(APP_PORTS[0]);
    let media_port = MEDIA_PORTS
        .iter()
        .map(|(port, _, _)| *port)
        .find(|port| udp_port_free(*port))
        .unwrap_or(MEDIA_PORTS[0].0);
    let mut media = toml::Table::new();
    media.insert("udp_bind".into(), format!("0.0.0.0:{media_port}").into());
    let mut table = toml::Table::new();
    table.insert(
        "base_url".into(),
        format!("http://localhost:{app_port}").into(),
    );
    table.insert("bind".into(), format!("127.0.0.1:{app_port}").into());
    table.insert(
        "data_dir".into(),
        data_dir.to_string_lossy().into_owned().into(),
    );
    table.insert("trusted_proxy".into(), false.into());
    table.insert("media".into(), media.into());
    write_private(
        path,
        &toml::to_string_pretty(&table).map_err(std::io::Error::other)?,
    )
}

/// The old domain that leads to `domain` since an earlier run. Left out of the next plan it would stop
/// leading anywhere, though the owner only came to change a port.
fn previous_domain(saved_plan: &str, domain: &str) -> Option<String> {
    serde_json::from_str::<NetworkPlan>(saved_plan)
        .ok()
        .filter(|plan| plan.domain == domain && plan.validate().is_ok())
        .and_then(|plan| plan.previous_domain)
}

fn current_values(path: &Path) -> Value {
    let Ok(config) = Config::load(path) else {
        return json!({});
    };
    let local = config.is_local_development();
    let plan = std::fs::read_to_string(netplan::SAVED_PLAN).unwrap_or_default();
    json!({
        "previous_domain": previous_domain(&plan, config.base_url.host_str().unwrap_or_default()),
        "domain": if local { String::new() } else { config.base_url.host_str().unwrap_or_default().to_owned() },
        "https_port": if local { 443 } else { config.base_url.port().unwrap_or(443) },
        "app_port": config.bind.port(),
        "media_port": config.media.udp_bind.port(),
        "local_only": local,
        "tunnel": config.tunnel.provider == TunnelProvider::Cloudflare,
        "tunnel_token_saved": tunnel_token_saved(&config.data_dir),
        "dyndns": dyndns_name(config.dyndns.provider),
        "vps_address": saved_vps_address(&config),
        "dyndns_token_saved": saved_secrets(&config.data_dir)
            .and_then(|secrets| dyndns::load_token(&secrets, &config.data_dir))
            .is_some(),
    })
}

/// The VPS's address when the saved settings use the VPS path: video bound to the tunnel.
fn saved_vps_address(config: &Config) -> Option<String> {
    (config.media.udp_bind.ip() == IpAddr::V4(vps_relay::HOME_ADDRESS))
        .then(|| {
            config
                .media
                .announce
                .as_deref()?
                .split(':')
                .next()
                .map(str::to_owned)
        })
        .flatten()
}

/// The provider as the wizard's form names it; empty when dynamic DNS is off.
const fn dyndns_name(provider: DyndnsProvider) -> &'static str {
    match provider {
        DyndnsProvider::None => "",
        DyndnsProvider::Cloudflare => "cloudflare",
        DyndnsProvider::Desec => "desec",
    }
}

/// The provider the form chose; none for an empty or unknown name.
fn dyndns_provider(name: &str) -> DyndnsProvider {
    match name {
        "cloudflare" => DyndnsProvider::Cloudflare,
        "desec" => DyndnsProvider::Desec,
        _ => DyndnsProvider::None,
    }
}

/// The site's key when it exists. Creates nothing: before the first start there is no key and
/// so no saved token.
fn saved_secrets(data_dir: &Path) -> Option<crate::crypto::SecretBox> {
    let key = data_dir.join("secret.key");
    key.exists()
        .then(|| crate::crypto::SecretBox::load_or_create(&key).ok())
        .flatten()
}

/// True when a tunnel token is saved and opens with the site's key. Creates nothing: before the
/// first start there is no key and so no token.
fn tunnel_token_saved(data_dir: &Path) -> bool {
    saved_secrets(data_dir)
        .and_then(|secrets| tunnel::load_token(&secrets, data_dir))
        .is_some()
}

fn udp_port_free(port: u16) -> bool {
    UdpSocket::bind(("0.0.0.0", port)).is_ok()
}

fn tcp_port_free(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

async fn state(State(wizard): State<Arc<Wizard>>) -> Json<Value> {
    let ports: Vec<Value> = MEDIA_PORTS
        .iter()
        .map(|(port, why, why_en)| json!({ "port": port, "why": why, "why_en": why_en, "free": udp_port_free(*port) }))
        .collect();
    let running = wizard.server.lock().await.is_some();
    // Shown in the «Вручну» panels (В-757): where the wizard writes what it sets up.
    let paths = json!({
        "config": wizard.config_path,
        "data": wizard.data_dir,
        "plan": wizard.config_path.with_file_name("network-plan.json"),
        "caddyfile": CADDYFILE,
    });
    Json(
        json!({ "current": current_values(&wizard.config_path), "media_ports": ports, "server_running": running, "paths": paths }),
    )
}

/// «Скопіювати опис для ШІ» (В-758): the page's description with secrets and addresses removed.
/// The saved domain and the ones typed on the page are hidden when the person ticks the box.
async fn ai_report(
    State(wizard): State<Arc<Wizard>>,
    Json(request): Json<crate::ai_report::Request>,
) -> Json<Value> {
    let saved = Config::load(&wizard.config_path)
        .ok()
        .filter(|config| !config.is_local_development())
        .and_then(|config| config.base_url.host_str().map(str::to_owned));
    Json(crate::ai_report::answer(request, saved.as_slice()))
}

/// This computer's own IPv4 address on the network it reaches the internet through.
pub(crate) fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

/// Finds the default gateway in the text of `/proc/net/route`.
#[must_use]
pub fn parse_gateway(routes: &str) -> Option<Ipv4Addr> {
    routes.lines().skip(1).find_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.get(1) != Some(&"00000000") {
            return None;
        }
        let raw = u32::from_str_radix(fields.get(2)?, 16).ok()?;
        let [a, b, c, d] = raw.to_le_bytes();
        Some(Ipv4Addr::new(a, b, c, d))
    })
}

/// Reads the external address from a NAT-PMP answer (RFC 6886). A router without a line at the
/// moment answers `0.0.0.0`, which is no address.
#[must_use]
pub fn parse_nat_pmp(answer: &[u8]) -> Option<Ipv4Addr> {
    match answer {
        [0, 128, 0, 0, _, _, _, _, 0, 0, 0, 0, ..] => None,
        [0, 128, 0, 0, _, _, _, _, a, b, c, d, ..] => Some(Ipv4Addr::new(*a, *b, *c, *d)),
        _ => None,
    }
}

/// The router's outside address, asked over NAT-PMP; none when the router does not answer.
pub(crate) async fn router_external_address(gateway: Ipv4Addr) -> Option<Ipv4Addr> {
    let socket = tokio::net::UdpSocket::bind(("0.0.0.0", 0)).await.ok()?;
    socket.connect((gateway, NAT_PMP_PORT)).await.ok()?;
    socket.send(&[0, 0]).await.ok()?;
    let mut answer = [0_u8; 16];
    let length = timeout(NAT_PMP_TIMEOUT, socket.recv(&mut answer))
        .await
        .ok()?
        .ok()?;
    parse_nat_pmp(&answer[..length])
}

/// The outside address as two address services see it.
pub(crate) async fn public_ipv4(guarded: &GuardedClient) -> Option<Ipv4Addr> {
    let mut answers = Vec::new();
    for service in PUBLIC_IP_SERVICES {
        let Ok(url) = Url::parse(service) else {
            continue;
        };
        if let Ok(body) = guarded.fetch(&url, "text/plain", 64).await
            && let Ok(ip) = String::from_utf8_lossy(&body).trim().parse::<Ipv4Addr>()
        {
            answers.push(ip);
        }
    }
    // Two independent answers must agree before anything is concluded from them.
    match answers.as_slice() {
        [first, second] if first == second => Some(*first),
        [only] => Some(*only),
        _ => None,
    }
}

async fn tool_output(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = timeout(TOOL_TIMEOUT, command.output()).await.ok()?.ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// True when a reverse DNS name looks like a dynamic customer address.
#[must_use]
pub fn looks_dynamic(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    DYNAMIC_HINTS.iter().any(|hint| name.contains(hint))
}

#[derive(Debug, Serialize, Deserialize)]
struct IpRecord {
    ip: Ipv4Addr,
    seen_ms: i64,
}

/// Remembers the public address and reports whether it has changed before.
fn record_public_ip(data_dir: &Path, ip: Ipv4Addr) -> bool {
    let path = data_dir.join("ip-history.json");
    let mut history: Vec<IpRecord> = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let changed = history.iter().any(|record| record.ip != ip);
    history.push(IpRecord {
        ip,
        seen_ms: now_ms(),
    });
    let excess = history.len().saturating_sub(IP_HISTORY_KEPT);
    history.drain(..excess);
    if let Ok(text) = serde_json::to_string(&history) {
        // The history only improves a hint, so a failed write is not worth stopping for.
        let _ = write_private(&path, &text);
    }
    changed
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    !is_public_ip(IpAddr::V4(ip))
}

/// What the wizard found out about the connection to the internet.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetworkFacts {
    /// The computer's own address is a home-network one, so a router stands in front of it.
    pub behind_router: bool,
    /// The router's outside address, as it reported it over NAT-PMP.
    pub router_wan: Option<Ipv4Addr>,
    /// The public address a checking service saw.
    pub public: Option<Ipv4Addr>,
    /// Earlier checks saw another public address.
    pub address_changed: bool,
    /// The public address's reverse DNS name looks like a home pool.
    pub name_looks_dynamic: bool,
}

/// How the site can be reached, which decides the path the wizard offers (В-738).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkCase {
    /// A public address that does not seem to change: directly, as before.
    Static,
    /// A public address that changes: dynamic DNS.
    Dynamic,
    /// No public address of its own (CGNAT or another NAT in front of the router).
    NoPublicAddress,
    /// Not enough facts to tell.
    Unknown,
}

/// Decides the case from the facts. A router with a service address, or one whose outside address
/// differs from the public one, means the provider shares the address; otherwise any sign of
/// change means a dynamic address.
#[must_use]
pub fn classify_network(facts: &NetworkFacts) -> NetworkCase {
    if let Some(wan) = facts.router_wan
        && (is_private_v4(wan) || facts.public.is_some_and(|public| public != wan))
    {
        return NetworkCase::NoPublicAddress;
    }
    if facts.public.is_none() {
        return NetworkCase::Unknown;
    }
    if facts.behind_router && facts.router_wan.is_none() && !facts.address_changed {
        // The router did not answer, so a shared address cannot be ruled out.
        return if facts.name_looks_dynamic {
            NetworkCase::Dynamic
        } else {
            NetworkCase::Unknown
        };
    }
    if facts.address_changed || facts.name_looks_dynamic {
        NetworkCase::Dynamic
    } else {
        NetworkCase::Static
    }
}

/// The wizard's advice for a case, as a check row.
fn path_advice(case: NetworkCase, en: bool) -> Check {
    match case {
        NetworkCase::Static => check(
            "ok",
            tr!(en, "Рекомендований шлях: напряму", "Recommended path: directly"),
            tr!(en, "Публічна адреса не змінювалась. Глядачі під'єднуються до цього комп'ютера через Caddy.", "The public address has not changed. Viewers connect to this computer through Caddy."),
            "",
        ),
        NetworkCase::Dynamic => check(
            "info",
            tr!(en, "Рекомендований шлях: динамічний DNS", "Recommended path: dynamic DNS"),
            tr!(en, "Адреса публічна, але змінюється. Запис домену має оновлюватися сам, коли провайдер видає нову адресу; посередник для цього не потрібен.", "The address is public but changes. The domain's record has to update itself when the provider gives a new address; no middleman is needed for that."),
            tr!(en, "Позначте вгорі «Моя публічна IP-адреса змінюється», виберіть службу DNS і вставте її токен: сервер сам оновлюватиме запис A й оголошуватиме нову адресу для відео.", "Tick «My public IP address changes» at the top, choose the DNS service and paste its token: the server updates the A record and announces the new address for the video itself."),
        )
        .id("dyndns_advised"),
        NetworkCase::NoPublicAddress => check(
            "warn",
            tr!(en, "Рекомендований шлях: свій VPS або Cloudflare Tunnel", "Recommended path: your own VPS or Cloudflare Tunnel"),
            tr!(en, "Ззовні до цього підключення не достукатися. Свій VPS-ретранслятор пропускає все, разом із відео. Cloudflare Tunnel пропускає сайт, чат і OBS з домашньої мережі, але глядачі поза нею поки не отримають відео: для нього потрібен VPS або IPv6.", "This connection cannot be reached from outside. Your own VPS relay passes everything, video included. Cloudflare Tunnel passes the site, chat and OBS from the home network, but viewers outside it do not get video yet: that needs a VPS or IPv6."),
            tr!(en, "Попросіть у провайдера публічну адресу або виберіть угорі «через свій VPS» (усе разом із відео) чи «через Cloudflare Tunnel». Порівняння — у посібнику «Етер без статичної IP-адреси».", "Ask the provider for a public address, or choose «through your own VPS» (everything, video included) or «through Cloudflare Tunnel» at the top. The guide «Streaming without a static IP address» compares them."),
        ),
        NetworkCase::Unknown => check(
            "info",
            tr!(en, "Шлях не визначено", "Path not determined"),
            tr!(en, "Майстрові забракло даних: роутер не повідомив свою зовнішню адресу або служби перевірки не відповіли.", "The wizard lacked data: the router did not report its outside address, or the checking services did not answer."),
            tr!(en, "Порівняйте WAN-адресу на сторінці роутера з публічною адресою. Однакові — шлях напряму; різні або WAN починається з 10., 100.64–100.127 чи 192.168. — Cloudflare Tunnel або VPS.", "Compare the WAN address on the router's page with the public address. The same: the direct path; different, or WAN starts with 10., 100.64–100.127 or 192.168.: Cloudflare Tunnel or a VPS."),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct Choice {
    #[serde(default)]
    domain: String,
    #[serde(default)]
    previous_domain: Option<String>,
    https_port: u16,
    app_port: u16,
    media_port: u16,
    #[serde(default)]
    local_only: bool,
    #[serde(default)]
    external_checks: bool,
    /// Carry the site through Cloudflare Tunnel (В-738).
    #[serde(default)]
    tunnel: bool,
    /// What the owner pasted from Cloudflare's dashboard; empty keeps the saved token.
    #[serde(default)]
    tunnel_token: String,
    /// The owner read the warning about what Cloudflare sees.
    #[serde(default)]
    accept_cloudflare: bool,
    /// The service that keeps the domain on a changing home address: `cloudflare`, `desec`, or
    /// empty for none (В-738).
    #[serde(default)]
    dyndns: String,
    /// The token of that service; empty keeps the saved one.
    #[serde(default)]
    dyndns_token: String,
    /// Reach the site through the owner's VPS over WireGuard (В-738).
    #[serde(default)]
    relay: bool,
    /// The site's main language, from the owner's browser (В-743).
    #[serde(default)]
    language: Option<crate::site_language::SiteLanguage>,
    /// The VPS's public IPv4 address.
    #[serde(default)]
    vps_address: String,
}

impl Choice {
    /// True when the owner's browser asked for English: the wizard then answers in English.
    fn english(&self) -> bool {
        self.language == Some(crate::site_language::SiteLanguage::En)
    }

    /// True when the site is reached through the owner's VPS.
    const fn relay_on(&self) -> bool {
        self.relay && !self.local_only && !self.tunnel
    }

    /// The VPS's address in the VPS path, when it is a usable public IPv4 address.
    fn vps(&self) -> Option<Ipv4Addr> {
        self.relay_on()
            .then(|| self.vps_address.trim().parse::<Ipv4Addr>().ok())
            .flatten()
            .filter(|address| vps_relay::vps_address_usable(*address))
    }

    /// Dynamic DNS applies only to a domain reached directly, never beside a tunnel.
    fn dyndns_provider(&self) -> DyndnsProvider {
        if self.local_only || self.tunnel || self.relay {
            DyndnsProvider::None
        } else {
            dyndns_provider(&self.dyndns)
        }
    }
}

impl Choice {
    fn plan(&self) -> NetworkPlan {
        NetworkPlan {
            domain: self.domain.trim().to_ascii_lowercase(),
            previous_domain: self
                .previous_domain
                .as_deref()
                .map(|d| d.trim().to_ascii_lowercase())
                .filter(|d| !d.is_empty()),
            https_port: self.https_port,
            app_port: self.app_port,
            media_port: self.media_port,
        }
    }
}

async fn tool_checks(out: &mut Vec<Check>, local_only: bool, tunnel: bool, en: bool) {
    if !local_only && !tunnel {
        match tool_output("caddy", &["version"]).await {
            Some(version) => out.push(check(
                "ok",
                tr!(en, "Caddy встановлено", "Caddy is installed"),
                version.split_whitespace().next().unwrap_or_default(),
                "",
            )),
            None => out.push(check(
                "error",
                tr!(en, "Caddy не знайдено", "Caddy not found"),
                tr!(
                    en,
                    "Caddy отримує HTTPS-сертифікат і приймає відвідувачів.",
                    "Caddy gets the HTTPS certificate and receives visitors."
                ),
                tr!(
                    en,
                    "Встановіть пакет caddy через менеджер пакунків і запустіть перевірку ще раз.",
                    "Install the caddy package with your package manager and run the check again."
                ),
            )),
        }
    }
    match tool_output("ffmpeg", &["-hide_banner", "-version"]).await {
        Some(version) => out.push(check(
            "ok",
            tr!(en, "FFmpeg встановлено", "FFmpeg is installed"),
            version.lines().next().unwrap_or_default(),
            "",
        )),
        None => out.push(check(
            "warn",
            tr!(en, "FFmpeg не знайдено", "FFmpeg not found"),
            tr!(
                en,
                "Етер з OBS ітиме й без нього, але не буде записів, кліпів, легших якостей для глядачів, пересилання на Twitch і YouTube, своїх картинок і звуків.",
                "The broadcast from OBS works without it, but there will be no recordings, clips, lighter qualities for viewers, forwarding to Twitch and YouTube, or pictures and sounds of your own."
            ),
            tr!(
                en,
                "Встановіть пакунок ffmpeg і запустіть перевірку ще раз.",
                "Install the ffmpeg package and run the check again."
            ),
        )),
    }
}

fn port_checks(out: &mut Vec<Check>, choice: &Choice, server_running: bool, en: bool) {
    if !server_running {
        if !tcp_port_free(choice.app_port) {
            out.push(
                check(
                    "error",
                    tr!(en, "Внутрішній порт зайнято", "Internal port in use"),
                    trf!(
                        en,
                        "Порт {} уже використовує інша програма.",
                        "Another program already uses port {}.",
                        choice.app_port
                    ),
                    tr!(
                        en,
                        "Виберіть інший внутрішній порт.",
                        "Choose another internal port."
                    ),
                )
                .id("app_port_busy"),
            );
        }
        if !udp_port_free(choice.media_port) {
            out.push(
                check(
                    "error",
                    tr!(en, "Порт відео зайнято", "Video port in use"),
                    trf!(
                        en,
                        "UDP-порт {} уже використовується.",
                        "UDP port {} is already in use.",
                        choice.media_port
                    ),
                    tr!(
                        en,
                        "Натисніть один із запропонованих вільних портів.",
                        "Press one of the free ports offered."
                    ),
                )
                .id("media_port_busy"),
            );
        }
    }
}

async fn dns_checks(out: &mut Vec<Check>, domain: &str, public: Option<Ipv4Addr>, en: bool) {
    let resolved: Vec<IpAddr> = tokio::net::lookup_host((domain, 443)).await.map_or_else(
        |_| Vec::new(),
        |list| list.map(|address| address.ip()).collect(),
    );
    if resolved.is_empty() {
        out.push(check("error", tr!(en, "Домен ще не вказує на сервер", "The domain does not point to the server yet"), tr!(en, "DNS не повертає жодної адреси.", "DNS returns no address."), tr!(en, "У панелі реєстратора домену створіть запис A з вашою публічною адресою. Зміни можуть діяти до кількох годин.", "In the domain registrar's panel, create an A record with your public address. Changes can take up to a few hours.")));
        return;
    }
    match public {
        Some(public) if resolved.contains(&IpAddr::V4(public)) => out.push(check(
            "ok",
            tr!(en, "DNS налаштовано", "DNS is set up"),
            tr!(
                en,
                "Домен вказує на цей інтернет-канал.",
                "The domain points to this internet connection."
            ),
            "",
        )),
        Some(_) => out.push(check(
            "error",
            tr!(
                en,
                "Домен вказує на іншу адресу",
                "The domain points to another address"
            ),
            tr!(
                en,
                "Запис A не збігається з публічною адресою цього підключення.",
                "The A record does not match the public address of this connection."
            ),
            tr!(
                en,
                "Змініть запис A домену на адресу, показану в перевірці публічної адреси.",
                "Change the domain's A record to the address shown in the public address check."
            ),
        )),
        None => out.push(check(
            "info",
            tr!(en, "DNS відповідає", "DNS answers"),
            tr!(
                en,
                "Домен має адресу, але публічну адресу цього комп'ютера не перевіряли.",
                "The domain has an address, but this computer's public address was not checked."
            ),
            "",
        )),
    }
}

/// True when a video card the server could encode with is visible: a render node of the kernel's
/// graphics drivers or an NVIDIA device (the same test as `scripts/lib/host-checks.sh`).
fn has_video_card() -> bool {
    Path::new("/dev/nvidia0").exists()
        || std::fs::read_dir("/dev/dri").is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
        })
}

/// Advice for a computer with its own public address, as a rented VPS has, and for one without a
/// video card (В-756). `direct` is false when visitors come through a tunnel or the owner's VPS.
fn server_checks(
    out: &mut Vec<Check>,
    local: Option<Ipv4Addr>,
    plan: &NetworkPlan,
    direct: bool,
    en: bool,
) {
    if direct && local.is_some_and(|ip| !is_private_v4(ip)) {
        out.push(check(
            "info",
            tr!(en, "Брандмауер у панелі провайдера VPS", "Firewall in the VPS provider's panel"),
            tr!(en, "У цього сервера власна публічна адреса, як на VPS. Брандмауер у панелі провайдера (Firewall, Security group) звідси не видно, а брандмауер самого сервера майстер налаштує на кроці «Застосування».", "This server has its own public address, as a VPS does. The firewall in the provider's panel (Firewall, Security group) cannot be seen from here; the wizard sets up the server's own firewall at the «Applying» step."),
            trf!(
                en,
                "Якщо в панелі провайдера є брандмауер, відкрийте в ньому TCP 80, TCP {}, UDP {} і TCP {} (TCP — для глядачів, чия мережа не пропускає UDP). Після запуску відкрийте {}/check з телефона через мобільний інтернет.",
                "If the provider's panel has a firewall, open TCP 80, TCP {}, UDP {} and TCP {} in it (TCP is for viewers whose network blocks UDP). After the start, open {}/check on a phone over mobile internet.",
                plan.https_port,
                plan.media_port,
                plan.media_port,
                plan.base_url()
            ),
        ));
    }
    if !has_video_card() {
        out.push(check(
            "info",
            tr!(en, "Відеокарти не знайдено", "No video card found"),
            tr!(en, "Легші якості відео сервер без відеокарти міг би робити лише процесором, а на недорогому VPS його не вистачить.", "Without a video card the server could make lighter video qualities only with the processor, and a cheap VPS does not have enough of it."),
            tr!(en, "Лишіть у панелі автора «Хто робить якості для глядачів» → «Комп'ютер з OBS» (так типово) і виберіть в OBS 32.1 або новішому 3 шари симулкасту: посібник «Підключення OBS», розділ «Кілька якостей».", "In the creator's panel keep «Who makes qualities for viewers» → «The computer with OBS» (the default) and choose 3 simulcast layers in OBS 32.1 or newer: the guide «Connecting OBS», section «Several qualities»."),
        ));
    }
}

async fn network_checks(
    out: &mut Vec<Check>,
    wizard: &Wizard,
    choice: &Choice,
    plan: &NetworkPlan,
) {
    let en = choice.english();
    let local = local_ipv4();
    let mut facts = NetworkFacts::default();
    let public = if choice.external_checks {
        public_ipv4(&wizard.guarded).await
    } else {
        None
    };
    if let Some(public) = public {
        out.push(check(
            "ok",
            tr!(en, "Публічну адресу визначено", "Public address found"),
            public.to_string(),
            "",
        ));
        facts.public = Some(public);
        if record_public_ip(&wizard.data_dir, public) {
            facts.address_changed = true;
            out.push(check(
                "warn",
                tr!(
                    en,
                    "Публічна адреса вже змінювалась",
                    "The public address has changed before"
                ),
                tr!(
                    en,
                    "Раніше ця програма бачила іншу адресу. Схоже, вона динамічна.",
                    "This program saw another address earlier. It looks dynamic."
                ),
                tr!(
                    en,
                    "Попросіть у провайдера статичну IP-адресу або налаштуйте динамічний DNS.",
                    "Ask the provider for a static IP address or set up dynamic DNS."
                ),
            ));
        }
        if let Some(name) = tool_output("getent", &["hosts", &public.to_string()]).await
            && looks_dynamic(&name)
        {
            facts.name_looks_dynamic = true;
            out.push(check("warn", tr!(en, "Адреса схожа на динамічну", "The address looks dynamic"), tr!(en, "Її зворотне DNS-ім'я виглядає як адреса домашнього пулу. Точно це знає лише провайдер.", "Its reverse DNS name looks like an address from a home pool. Only the provider knows for sure."), tr!(en, "Запитайте провайдера про статичну IP-адресу.", "Ask the provider about a static IP address.")));
        }
    } else if choice.external_checks {
        out.push(check(
            "warn",
            tr!(
                en,
                "Публічну адресу не визначено",
                "Public address not found"
            ),
            tr!(
                en,
                "Служби перевірки не відповіли.",
                "The checking services did not answer."
            ),
            tr!(
                en,
                "Перевірте інтернет і спробуйте ще раз.",
                "Check the internet connection and try again."
            ),
        ));
    }
    let gateway = std::fs::read_to_string("/proc/net/route")
        .ok()
        .and_then(|routes| parse_gateway(&routes));
    let behind_router = local.is_some_and(is_private_v4);
    facts.behind_router = behind_router;
    if behind_router && !choice.tunnel && !choice.relay_on() {
        out.push(check(
            "info",
            tr!(
                en,
                "Комп'ютер стоїть за роутером",
                "The computer is behind a router"
            ),
            tr!(
                en,
                "На роутері потрібно перенаправити порти на цей комп'ютер.",
                "Ports have to be forwarded to this computer on the router."
            ),
            trf!(
                en,
                "Перенаправте TCP 80, TCP {}, UDP {} і TCP {} на адресу {}. TCP-порт відео — для глядачів, чия мережа не пропускає UDP.",
                "Forward TCP 80, TCP {}, UDP {} and TCP {} to the address {}. The video TCP port is for viewers whose network blocks UDP.",
                plan.https_port,
                plan.media_port,
                plan.media_port,
                local.map(|ip| ip.to_string()).unwrap_or_default()
            ),
        ));
    }
    if behind_router && let Some(gateway) = gateway {
        let wan = router_external_address(gateway).await;
        facts.router_wan = wan;
        match wan {
            Some(wan) if is_private_v4(wan) => out.push(check("error", tr!(en, "Провайдер використовує спільну адресу (CGNAT)", "The provider uses a shared address (CGNAT)"), trf!(
                en,
                "Роутер отримав службову адресу {wan}. Ззовні до нього неможливо підключитися навіть після перенаправлення портів.",
                "The router got a service address {wan}. It cannot be reached from outside, even with ports forwarded."), tr!(en, "Зверніться до провайдера й попросіть публічну, краще статичну, IP-адресу. Інший варіант — недорогий VPS.", "Contact the provider and ask for a public, preferably static, IP address. Another option is a cheap VPS."))),
            Some(wan) if public.is_some_and(|public| public != wan) => out.push(check("error", tr!(en, "Адреса роутера не збігається з публічною", "The router's address does not match the public one"), tr!(en, "Між роутером та інтернетом є ще один рівень NAT.", "There is one more NAT level between the router and the internet."), tr!(en, "Попросіть у провайдера публічну IP-адресу або перевірте другий роутер.", "Ask the provider for a public IP address, or check the second router."))),
            Some(_) => out.push(check("ok", tr!(en, "Роутер має справжню публічну адресу", "The router has a real public address"), tr!(en, "Спільної адреси провайдера (CGNAT) не виявлено.", "No shared provider address (CGNAT) found."), "")),
            None => out.push(check("info", tr!(en, "Роутер не повідомив свою адресу", "The router did not report its address"), tr!(en, "Перевірити спільну адресу провайдера автоматично не вдалося.", "A shared provider address could not be checked automatically."), tr!(en, "Порівняйте WAN-адресу на сторінці роутера з публічною адресою. Якщо вони різні, зверніться до провайдера.", "Compare the WAN address on the router's page with the public address. If they differ, contact the provider."))),
        }
    }
    if choice.external_checks {
        out.push(path_advice(classify_network(&facts), en));
    }
    server_checks(out, local, plan, !choice.tunnel && !choice.relay_on(), en);
    if choice.tunnel {
        tunnel_checks(out, wizard, choice, &plan.domain).await;
    } else if choice.relay_on() {
        vps_checks(out, choice, &plan.domain).await;
    } else if choice.dyndns_provider() == DyndnsProvider::None {
        dns_checks(out, &plan.domain, public, en).await;
    } else {
        dyndns_checks(out, wizard, choice, &plan.domain, &facts);
    }
}

/// Checks for dynamic DNS: the token and whether a DNS record can bring visitors here at all.
fn dyndns_checks(
    out: &mut Vec<Check>,
    wizard: &Wizard,
    choice: &Choice,
    domain: &str,
    facts: &NetworkFacts,
) {
    let en = choice.english();
    let provider = choice.dyndns_provider();
    let saved = saved_secrets(&wizard.data_dir)
        .and_then(|secrets| dyndns::load_token(&secrets, &wizard.data_dir))
        .is_some();
    let token = choice.dyndns_token.trim();
    if token.is_empty() && saved {
        out.push(check(
            "ok",
            tr!(en, "Токен служби DNS збережено", "DNS service token saved"),
            tr!(
                en,
                "Поле можна лишити порожнім: майстер візьме збережений.",
                "You can leave the field empty: the wizard uses the saved one."
            ),
            "",
        ));
    } else if token.is_empty() {
        out.push(check(
            "error",
            tr!(en, "Немає токена служби DNS", "No DNS service token"),
            tr!(
                en,
                "Без токена сервер не зможе змінювати запис домену.",
                "Without a token the server cannot change the domain's record."
            ),
            dyndns_token_help(provider, en),
        ));
    } else if dyndns::token_looks_valid(token) {
        out.push(check("ok", tr!(en, "Токен служби DNS має правильний вигляд", "The DNS service token looks right"), tr!(en, "Справжність токена перевірить сервер під час першого оновлення: результат буде в «Перевірці мережі» адмінки.", "The server checks that the token is genuine on the first update: the result shows in «Network check» in the admin panel."), ""));
    } else {
        out.push(check(
            "error",
            tr!(
                en,
                "Це не схоже на токен служби DNS",
                "This does not look like a DNS service token"
            ),
            tr!(
                en,
                "Токен — одне слово з латинських літер і цифр, без пробілів.",
                "A token is one word of Latin letters and digits, without spaces."
            ),
            dyndns_token_help(provider, en),
        ));
    }
    if let Some(wan) = facts.router_wan.filter(|wan| is_private_v4(*wan)) {
        out.push(check("error", tr!(en, "Динамічний DNS тут не допоможе", "Dynamic DNS will not help here"), trf!(
                en,
                "Роутер отримав службову адресу {wan}: ззовні до нього не достукатися, хоч куди вкаже запис домену.",
                "The router got a service address {wan}: it cannot be reached from outside, wherever the domain's record points."), tr!(en, "Виберіть угорі «через свій VPS» або «через Cloudflare Tunnel».", "Choose «through your own VPS» or «through Cloudflare Tunnel» at the top.")));
    }
    if provider == DyndnsProvider::Desec && !domain.ends_with(".dedyn.io") {
        out.push(check("info", tr!(en, "Домен має бути в deSEC", "The domain has to be in deSEC"), tr!(en, "deSEC оновлює лише домени, записи яких лежать у ньому: безплатні імена dedyn.io або ваш домен, перенесений туди.", "deSEC updates only domains whose records it holds: free dedyn.io names or your domain moved there."), tr!(en, "Інакше виберіть службу, де лежать записи домену зараз.", "Otherwise choose the service that holds the domain's records now.")));
    }
    out.push(check(
        "info",
        tr!(en, "Запис домену оновлюватиме сервер", "The server will update the domain's record"),
        trf!(
                en,
                "Після запуску сервер щоп'ять хвилин перевіряє свою зовнішню адресу й, коли вона зміниться, записує її в запис A домену {domain}. Запис лишається «лише DNS»: глядачі під'єднуються напряму, без посередника.",
                "After the start, the server checks its outside address every five minutes and, when it changes, writes it into the A record of the domain {domain}. The record stays «DNS only»: viewers connect directly, without a middleman."),
        "",
    ));
}

/// Checks for the VPS path: WireGuard's tools, the VPS address, the domain and the tunnel.
async fn vps_checks(out: &mut Vec<Check>, choice: &Choice, domain: &str) {
    let en = choice.english();
    if tool_output("wg", &["--version"]).await.is_some() {
        out.push(check(
            "ok",
            tr!(en, "WireGuard встановлено", "WireGuard is installed"),
            tr!(
                en,
                "Програма wg створить ключі тунелю.",
                "The wg program creates the tunnel's keys."
            ),
            "",
        ));
    } else {
        out.push(check(
            "error",
            tr!(en, "WireGuard не знайдено", "WireGuard not found"),
            tr!(
                en,
                "Без програми wg тунель до VPS не створити.",
                "The tunnel to the VPS cannot be created without the wg program."
            ),
            tr!(
                en,
                "Встановіть пакунок: sudo pacman -S wireguard-tools",
                "Install the package: sudo pacman -S wireguard-tools"
            ),
        ));
    }
    let Some(vps) = choice.vps() else {
        out.push(check(
            "error",
            tr!(en, "Адреса VPS має вигляд 203.0.113.5", "A VPS address looks like 203.0.113.5"),
            tr!(en, "Потрібна публічна IPv4-адреса VPS з панелі вашого провайдера VPS.", "The VPS's public IPv4 address from your VPS provider's panel is needed."),
            tr!(en, "Скопіюйте адресу IPv4 сервера з панелі провайдера VPS у поле «Адреса VPS».", "Copy the server's IPv4 address from the VPS provider's panel into the «VPS address» field."),
        ));
        return;
    };
    let resolved: Vec<IpAddr> = tokio::net::lookup_host((domain, 443)).await.map_or_else(
        |_| Vec::new(),
        |list| list.map(|address| address.ip()).collect(),
    );
    if resolved.contains(&IpAddr::V4(vps)) {
        out.push(check(
            "ok",
            tr!(en, "Домен вказує на VPS", "The domain points to the VPS"),
            format!("{domain} → {vps}"),
            "",
        ));
    } else {
        out.push(check("error", tr!(en, "Домен ще не вказує на VPS", "The domain does not point to the VPS yet"), tr!(en, "Глядачі мають приходити на VPS, а не на домашню адресу.", "Viewers have to come to the VPS, not to the home address."), trf!(
                en,
                "У панелі реєстратора домену змініть запис A для {domain} на {vps}. Зміни можуть діяти до кількох годин.",
                "In the domain registrar's panel, change the A record of {domain} to {vps}. Changes can take up to a few hours.")));
    }
    if vps_relay::tunnel_is_up() {
        out.push(check(
            "ok",
            tr!(en, "Тунель до VPS піднято", "The tunnel to the VPS is up"),
            trf!(
                en,
                "Цей комп'ютер має адресу тунелю {}.",
                "This computer has the tunnel address {}.",
                vps_relay::HOME_ADDRESS
            ),
            "",
        ));
    } else {
        out.push(check("info", tr!(en, "Тунель до VPS ще не піднято", "The tunnel to the VPS is not up yet"), tr!(en, "Після «Зберегти й застосувати» майстер покаже скрипт для VPS і команди для цього комп'ютера.", "After «Save and apply» the wizard shows a script for the VPS and commands for this computer."), tr!(en, "Без тунелю сервер не відкриє порт відео: він слухає адресу тунелю.", "Without the tunnel the server does not open the video port: it listens on the tunnel's address.")));
    }
}

/// Where to create the token of the chosen DNS service.
const fn dyndns_token_help(provider: DyndnsProvider, en: bool) -> &'static str {
    match provider {
        DyndnsProvider::Desec => {
            tr!(
                en,
                "На desec.io увійдіть, відкрийте Token Management, створіть токен і вставте його в поле «Токен служби DNS».",
                "Sign in at desec.io, open Token Management, create a token and paste it into the «Token of the DNS service» field."
            )
        }
        DyndnsProvider::Cloudflare | DyndnsProvider::None => {
            tr!(
                en,
                "У панелі Cloudflare: My Profile → API Tokens → Create Token → шаблон «Edit zone DNS», у Zone Resources виберіть свій домен. Вставте створений токен у поле «Токен служби DNS».",
                "In the Cloudflare panel: My Profile → API Tokens → Create Token → template «Edit zone DNS»; under Zone Resources choose your domain. Paste the new token into the «Token of the DNS service» field."
            )
        }
    }
}

/// Checks for the Cloudflare Tunnel path: the connector, the token, the warning and the domain.
async fn tunnel_checks(out: &mut Vec<Check>, wizard: &Wizard, choice: &Choice, domain: &str) {
    let en = choice.english();
    match tool_output("cloudflared", &["--version"]).await {
        Some(version) => out.push(check(
            "ok",
            tr!(en, "cloudflared встановлено", "cloudflared is installed"),
            version.lines().next().unwrap_or_default(),
            "",
        )),
        None => out.push(check(
            "error",
            tr!(en, "cloudflared не знайдено", "cloudflared not found"),
            tr!(
                en,
                "Ця програма Cloudflare з'єднує сайт із Cloudflare.",
                "This Cloudflare program connects the site to Cloudflare."
            ),
            tr!(
                en,
                "Встановіть пакунок: sudo pacman -S cloudflared",
                "Install the package: sudo pacman -S cloudflared"
            ),
        )),
    }
    let saved = tunnel_token_saved(&wizard.data_dir);
    if choice.tunnel_token.trim().is_empty() {
        if saved {
            out.push(check(
                "ok",
                tr!(en, "Токен тунелю збережено", "Tunnel token saved"),
                tr!(
                    en,
                    "Поле можна лишити порожнім: майстер візьме збережений.",
                    "You can leave the field empty: the wizard uses the saved one."
                ),
                "",
            ));
        } else {
            out.push(check("error", tr!(en, "Немає токена тунелю", "No tunnel token"), tr!(en, "Без токена cloudflared не знає, до якого тунелю під'єднатися.", "Without a token, cloudflared does not know which tunnel to connect to."), tr!(en, "У панелі Cloudflare: Networking → Tunnels → ваш тунель → Add a replica. Скопіюйте команду встановлення й вставте її в поле «Токен тунелю» цілком.", "In the Cloudflare panel: Networking → Tunnels → your tunnel → Add a replica. Copy the install command and paste all of it into the «Tunnel token» field.")));
        }
    } else if tunnel::token_from_paste(&choice.tunnel_token).is_some() {
        out.push(check(
            "ok",
            tr!(
                en,
                "Токен тунелю має правильний вигляд",
                "The tunnel token looks right"
            ),
            tr!(
                en,
                "Справжність токена перевірить cloudflared під час запуску.",
                "cloudflared checks that the token is genuine when it starts."
            ),
            "",
        ));
    } else {
        out.push(check(
            "error",
            tr!(en, "Це не схоже на токен тунелю", "This does not look like a tunnel token"),
            tr!(en, "Токен — довгий рядок, що починається з eyJ.", "A token is a long line starting with eyJ."),
            tr!(en, "Скопіюйте з панелі Cloudflare команду встановлення тунелю й вставте її в поле цілком.", "Copy the tunnel install command from the Cloudflare panel and paste all of it into the field."),
        ));
    }
    if !choice.accept_cloudflare {
        out.push(check(
            "error",
            tr!(
                en,
                "Підтвердьте попередження про Cloudflare",
                "Confirm the warning about Cloudflare"
            ),
            tr!(
                en,
                "Без вашої згоди майстер не вмикає тунель.",
                "The wizard does not turn the tunnel on without your consent."
            ),
            tr!(
                en,
                "Прочитайте попередження під вибором тунелю й поставте позначку.",
                "Read the warning under the tunnel choice and tick the box."
            ),
        ));
    }
    out.push(check(
        "info",
        tr!(en, "Що вписати в панелі Cloudflare", "What to enter in the Cloudflare panel"),
        trf!(
                en,
                "Routes → Add route → Published application: Subdomain і Domain — {domain}, Service URL — http://localhost:{}.",
                "Routes → Add route → Published application: Subdomain and Domain — {domain}, Service URL — http://localhost:{}.", tunnel_port(choice.app_port)),
        tr!(en, "Інший порт у Service URL не підійде: лише цей приймає відвідувачів з Cloudflare.", "Another port in Service URL will not work: only this one receives visitors from Cloudflare."),
    ));
    out.push(check(
        "warn",
        tr!(en, "Відео через тунель", "Video through the tunnel"),
        tr!(en, "Тунель пропускає сайт, чат і запити OBS. Саме відео йде окремо (UDP): OBS у тій самій домашній мережі його передасть, а глядачі поза нею без публічної адреси, IPv6 чи свого VPS картинки не отримають.", "The tunnel passes the site, the chat and OBS's requests. The video itself goes separately (UDP): OBS on the same home network sends it, but viewers outside it get no picture without a public address, IPv6 or your own VPS."),
        tr!(en, "Перевірте етер з телефона через мобільний інтернет. Немає картинки — посібник «Етер без статичної IP-адреси» розповідає про VPS-ретранслятор.", "Check the stream on a phone over mobile internet. No picture: the guide «Streaming without a static IP address» explains the VPS relay."),
    ));
    let resolved = tokio::net::lookup_host((domain, 443))
        .await
        .map(|mut list| list.next().is_some());
    if !matches!(resolved, Ok(true)) {
        out.push(check("info", tr!(en, "Домен ще не відповідає", "The domain does not answer yet"), tr!(en, "Запис для домену Cloudflare створить сам, коли ви додасте маршрут Published application.", "Cloudflare creates the domain's record itself when you add the Published application route."), tr!(en, "Зачекайте кілька хвилин після збереження маршруту й перевірте знову.", "Wait a few minutes after saving the route and check again.")));
    }
}

/// The port the tunnel's connector delivers visitors to: two after the server's own (`Config::tunnel_address`).
fn tunnel_port(app_port: u16) -> u16 {
    app_port.saturating_add(2)
}

async fn reachability_check(out: &mut Vec<Check>, wizard: &Wizard, plan: &NetworkPlan, en: bool) {
    let Ok(url) = Url::parse(&format!("{}/healthz", plan.base_url())) else {
        return;
    };
    match wizard.guarded.fetch(&url, "text/plain", 64).await {
        Ok(_) => out.push(check("ok", tr!(en, "Сайт відповідає через HTTPS", "The site answers over HTTPS"), plan.base_url(), "")),
        Err(_) => out.push(check("info", tr!(en, "Сайт поки не відповідає через HTTPS", "The site does not answer over HTTPS yet"), tr!(en, "Це нормально до застосування налаштувань. Деякі роутери також не пускають до власної зовнішньої адреси зсередини.", "This is normal before the settings are applied. Some routers also do not let you reach their own outside address from inside."), trf!(
                en,
                "Після запуску відкрийте {}/check з телефона через мобільний інтернет: сторінка перевірить HTTPS і порт відео.",
                "After the start, open {}/check on a phone over mobile internet: the page checks HTTPS and the video port.", plan.base_url()))),
    }
}

/// The plan's error in the owner's language.
fn plan_error_text(error: &netplan::PlanError, en: bool) -> String {
    if !en {
        return error.to_string();
    }
    match error {
        netplan::PlanError::Domain => {
            "Enter a domain like stream.example.ua, without https:// and without a path".to_owned()
        }
        netplan::PlanError::Port(port) => format!("Port {port} cannot be used"),
        netplan::PlanError::SamePort => "The ports must not be the same: the video port is taken over both UDP and TCP, and the server uses the two numbers after the internal port for the owner's pages and the tunnel".to_owned(),
        netplan::PlanError::SiteExists(domain) => format!(
            "The domain {domain} is already in the Caddyfile. Remove that block or choose another domain"
        ),
    }
}

async fn diagnose(State(wizard): State<Arc<Wizard>>, Json(choice): Json<Choice>) -> Json<Value> {
    let mut out = Vec::new();
    let en = choice.english();
    wizard.english.store(en, Ordering::Relaxed);
    let running = wizard.server.lock().await.is_some();
    tool_checks(&mut out, choice.local_only, choice.tunnel, en).await;
    port_checks(&mut out, &choice, running, en);
    if !choice.local_only {
        let plan = choice.plan();
        match plan.validate().and_then(|()| plan.ports_apart()) {
            Err(error) => out.push(
                check(
                    "error",
                    tr!(en, "Перевірте введені дані", "Check what you entered"),
                    plan_error_text(&error, en),
                    "",
                )
                .id("input_invalid"),
            ),
            Ok(()) => {
                if std::fs::read_to_string(CADDYFILE)
                    .is_ok_and(|text| site_exists(&text, &plan.domain))
                {
                    out.push(check(
                        "warn",
                        tr!(
                            en,
                            "Цей домен уже є в Caddyfile",
                            "This domain is already in the Caddyfile"
                        ),
                        tr!(
                            en,
                            "Наявний блок не буде змінено, а застосування зупиниться.",
                            "The existing block is not changed, and applying stops."
                        ),
                        trf!(
                            en,
                            "Приберіть блок {} з {CADDYFILE} або виберіть інший домен.",
                            "Remove the {} block from {CADDYFILE} or choose another domain.",
                            plan.domain
                        ),
                    ));
                }
                network_checks(&mut out, &wizard, &choice, &plan).await;
                reachability_check(&mut out, &wizard, &plan, en).await;
            }
        }
    }
    Json(json!({ "checks": out }))
}

fn set_value(table: &mut toml::Table, key: &str, value: toml::Value) {
    table.insert(key.to_owned(), value);
}

fn updated_config(
    existing: &str,
    choice: &Choice,
    plan: &NetworkPlan,
    data_dir: &Path,
) -> Result<String, String> {
    // A file with a slip of the hand is not replaced: everything else set in it would be lost.
    let mut table: toml::Table = existing.parse().map_err(|error: toml::de::Error| {
        trf!(
            choice.english(),
            "У файлі налаштувань сервера є помилка, тож майстер його не змінює. Виправте її або приберіть файл: {}",
            "The server's settings file has a mistake in it, so the wizard does not change it. Correct it or take the file away: {}",
            error.message()
        )
    })?;
    let base_url = if choice.local_only {
        format!("http://localhost:{}", choice.app_port)
    } else {
        plan.base_url()
    };
    set_value(&mut table, "base_url", base_url.into());
    if let Some(language) = choice.language {
        let name = match language {
            crate::site_language::SiteLanguage::Uk => "uk",
            crate::site_language::SiteLanguage::En => "en",
        };
        set_value(&mut table, "language", name.into());
    }
    set_value(
        &mut table,
        "bind",
        format!("127.0.0.1:{}", choice.app_port).into(),
    );
    set_value(
        &mut table,
        "data_dir",
        data_dir.to_string_lossy().into_owned().into(),
    );
    let tunnel_on = choice.tunnel && !choice.local_only;
    set_value(
        &mut table,
        "trusted_proxy",
        (!choice.local_only && !tunnel_on).into(),
    );
    if tunnel_on {
        let mut tunnel = toml::Table::new();
        tunnel.insert("provider".into(), "cloudflare".into());
        tunnel.insert(
            "bind".into(),
            format!("127.0.0.1:{}", tunnel_port(choice.app_port)).into(),
        );
        set_value(&mut table, "tunnel", tunnel.into());
    } else {
        table.remove("tunnel");
    }
    match dyndns_name(choice.dyndns_provider()) {
        "" => {
            table.remove("dyndns");
        }
        name => {
            let mut dyndns = toml::Table::new();
            dyndns.insert("provider".into(), name.into());
            set_value(&mut table, "dyndns", dyndns.into());
        }
    }
    let media = table
        .entry("media")
        .or_insert_with(|| toml::Table::new().into());
    let toml::Value::Table(media) = media else {
        return Err("розділ media має неправильний вигляд".into());
    };
    media.insert(
        "udp_bind".into(),
        format!("0.0.0.0:{}", choice.media_port).into(),
    );
    if let Some(vps) = choice.vps() {
        // Video listens on the tunnel address, so its replies leave through the VPS, and viewers
        // are given the VPS's address.
        let (bind, announce) = vps_relay::media_addresses(vps, choice.media_port);
        media.insert("udp_bind".into(), bind.to_string().into());
        media.insert("announce".into(), announce.to_string().into());
    } else if choice.local_only || tunnel_on {
        // Behind a tunnel the domain points at Cloudflare, whose addresses must never be
        // announced for video; the server finds its own address instead.
        media.remove("announce");
    } else {
        media.insert(
            "announce".into(),
            format!("{}:{}", plan.domain, choice.media_port).into(),
        );
    }
    let text = toml::to_string_pretty(&table).map_err(|error| error.to_string())?;
    Config::parse(&text).map_err(|error| error.to_string())?;
    Ok(text)
}

fn save_choice(wizard: &Wizard, choice: &Choice) -> Result<Option<PathBuf>, String> {
    let en = choice.english();
    let plan = choice.plan();
    if !choice.local_only {
        plan.validate()
            .and_then(|()| plan.ports_apart())
            .map_err(|error| plan_error_text(&error, en))?;
    }
    if choice.relay_on() && choice.vps().is_none() {
        return Err(tr!(
            en,
            "Впишіть публічну IPv4-адресу VPS, наприклад 203.0.113.5.",
            "Enter the VPS's public IPv4 address, for example 203.0.113.5."
        )
        .into());
    }
    let existing = match std::fs::read_to_string(&wizard.config_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    let text = updated_config(&existing, choice, &plan, &wizard.data_dir)?;
    let tunnel_on = choice.tunnel && !choice.local_only;
    let dyndns_on = choice.dyndns_provider() != DyndnsProvider::None;
    if tunnel_on {
        save_tunnel_token(wizard, choice)?;
    }
    if dyndns_on {
        save_dyndns_token(wizard, choice)?;
    }
    write_private(&wizard.config_path, &text).map_err(|error| error.to_string())?;
    // The tokens and keys of the paths not chosen go only once the new choice is saved.
    if !tunnel_on {
        tunnel::forget_token(&wizard.data_dir);
    }
    if !dyndns_on {
        dyndns::forget_token(&wizard.data_dir);
    }
    if !choice.relay_on() {
        vps_relay::forget_keys(&wizard.data_dir);
    }
    // Behind a tunnel neither Caddy nor the firewall needs changing: nothing comes in from outside.
    if choice.local_only || tunnel_on {
        return Ok(None);
    }
    let plan_path = wizard.config_path.with_file_name("network-plan.json");
    let json = serde_json::to_string_pretty(&plan).map_err(|error| error.to_string())?;
    write_private(&plan_path, &json).map_err(|error| error.to_string())?;
    Ok(Some(plan_path))
}

/// Seals the DNS service's token, or keeps the saved one when the field was left empty.
fn save_dyndns_token(wizard: &Wizard, choice: &Choice) -> Result<(), String> {
    let en = choice.english();
    std::fs::create_dir_all(&wizard.data_dir).map_err(|error| error.to_string())?;
    let secrets = crate::crypto::SecretBox::load_or_create(&wizard.data_dir.join("secret.key"))
        .map_err(|error| error.to_string())?;
    let token = choice.dyndns_token.trim();
    if token.is_empty() {
        return dyndns::load_token(&secrets, &wizard.data_dir)
            .map(|_| ())
            .ok_or_else(|| {
                tr!(
                    en,
                    "Вставте токен служби DNS.",
                    "Paste the DNS service token."
                )
                .into()
            });
    }
    if !dyndns::token_looks_valid(token) {
        return Err(tr!(
            en,
            "Це не схоже на токен служби DNS: скопіюйте його ще раз, без пробілів.",
            "This does not look like a DNS service token: copy it again, without spaces."
        )
        .into());
    }
    dyndns::save_token(&secrets, &wizard.data_dir, token).map_err(|error| error.to_string())
}

/// Seals the pasted token, or keeps the saved one when the field was left empty.
fn save_tunnel_token(wizard: &Wizard, choice: &Choice) -> Result<(), String> {
    let en = choice.english();
    if !choice.accept_cloudflare {
        return Err(tr!(
            en,
            "Підтвердьте, що прочитали попередження про Cloudflare.",
            "Confirm that you have read the warning about Cloudflare."
        )
        .into());
    }
    std::fs::create_dir_all(&wizard.data_dir).map_err(|error| error.to_string())?;
    let secrets = crate::crypto::SecretBox::load_or_create(&wizard.data_dir.join("secret.key"))
        .map_err(|error| error.to_string())?;
    if choice.tunnel_token.trim().is_empty() {
        return tunnel::load_token(&secrets, &wizard.data_dir)
            .map(|_| ())
            .ok_or_else(|| {
                tr!(
                    en,
                    "Вставте токен тунелю з панелі Cloudflare.",
                    "Paste the tunnel token from the Cloudflare panel."
                )
                .into()
            });
    }
    let token = tunnel::token_from_paste(&choice.tunnel_token).ok_or_else(|| {
        tr!(en, "Це не схоже на токен тунелю: вставте команду з панелі Cloudflare цілком.", "This does not look like a tunnel token: paste the whole command from the Cloudflare panel.").to_owned()
    })?;
    tunnel::save_token(&secrets, &wizard.data_dir, &token).map_err(|error| error.to_string())
}

/// Generates the VPS path's keys and files; empty outside that path.
async fn prepare_relay(wizard: &Wizard, choice: &Choice) -> Result<Value, String> {
    let Some(vps) = choice.vps() else {
        return Ok(Value::Null);
    };
    std::fs::create_dir_all(&wizard.data_dir).map_err(|error| error.to_string())?;
    let secrets = crate::crypto::SecretBox::load_or_create(&wizard.data_dir.join("secret.key"))
        .map_err(|error| error.to_string())?;
    let keys = vps_relay::load_or_create_keys(&secrets, &wizard.data_dir)
        .await
        .map_err(|error| error.to_string())?;
    let ports = vps_relay::ForwardedPorts {
        https: choice.https_port,
        media: choice.media_port,
    };
    let folder = vps_relay::write_files(&wizard.data_dir, &keys, vps, ports)
        .map_err(|error| error.to_string())?;
    Ok(json!({
        "vps_script": vps_relay::vps_script(&keys, ports),
        "home_commands": [vps_relay::home_command(&folder)],
        "folder": folder,
    }))
}

async fn save(State(wizard): State<Arc<Wizard>>, Json(choice): Json<Choice>) -> Response {
    wizard.english.store(choice.english(), Ordering::Relaxed);
    let relay = match prepare_relay(&wizard, &choice).await {
        Ok(relay) => relay,
        Err(message) => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response();
        }
    };
    match save_choice(&wizard, &choice) {
        Ok(plan_path) => {
            let exe = std::env::current_exe().unwrap_or_default();
            let command = plan_path.map(|plan| {
                format!(
                    "sudo '{}' network-apply --plan '{}'",
                    exe.display(),
                    plan.display()
                )
            });
            Json(json!({ "saved": true, "command": command, "relay": relay })).into_response()
        }
        Err(message) => {
            (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
        }
    }
}

/// Asks the desktop for administrator approval and runs the network step.
async fn apply(State(wizard): State<Arc<Wizard>>) -> Response {
    let en = wizard.english.load(Ordering::Relaxed);
    let plan_path = wizard.config_path.with_file_name("network-plan.json");
    let Ok(exe) = std::env::current_exe() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut command = Command::new("pkexec");
    command
        .arg(exe)
        .arg("network-apply")
        .arg("--plan")
        .arg(plan_path)
        .stdin(Stdio::null());
    match command.output().await {
        Ok(output) if output.status.success() => {
            let steps: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
            Json(json!({ "ok": true, "steps": steps })).into_response()
        }
        Ok(output) => {
            let steps: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
            Json(json!({ "ok": false, "steps": steps, "detail": tr!(en, "Не вдалося завершити зміни або підтвердження скасовано.", "The changes could not be finished, or the confirmation was cancelled.") })).into_response()
        }
        Err(_) => Json(json!({ "ok": false, "detail": tr!(en, "pkexec недоступний. Скористайтеся командою для термінала.", "pkexec is not available. Use the command for the terminal.") })).into_response(),
    }
}

/// Characters of the server's own words kept in case it stops.
const LAST_WORDS: usize = 600;

/// Reads what the server writes about itself until it ends, so it never waits for a reader, and
/// gives the end of it.
async fn last_words(mut words: impl tokio::io::AsyncRead + Unpin) -> String {
    use tokio::io::AsyncReadExt;
    let mut kept = Vec::new();
    let mut piece = [0_u8; 1024];
    while let Ok(length @ 1..) = words.read(&mut piece).await {
        kept.extend_from_slice(&piece[..length]);
        let excess = kept.len().saturating_sub(LAST_WORDS * 4);
        kept.drain(..excess);
    }
    let text = String::from_utf8_lossy(&kept);
    let text = text.trim();
    let start = text
        .char_indices()
        .nth_back(LAST_WORDS - 1)
        .map_or(0, |(at, _)| at);
    text[start..].to_owned()
}

async fn launch(State(wizard): State<Arc<Wizard>>) -> Response {
    let en = wizard.english.load(Ordering::Relaxed);
    let mut server = wizard.server.lock().await;
    if let Some(mut child) = server.take() {
        // A failed kill means it already exited.
        let _ = child.kill().await;
    }
    let Ok(exe) = std::env::current_exe() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut command = Command::new(exe);
    command
        .arg("serve")
        .arg("--config")
        .arg(&wizard.config_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": tr!(en, "Не вдалося запустити сервер.", "The server could not be started.") })),
            )
                .into_response();
        }
    };
    let said = child
        .stderr
        .take()
        .map(|words| tokio::spawn(last_words(words)));
    tokio::time::sleep(Duration::from_millis(900)).await;
    // A server that stops at once names the reason, such as a taken port or a disk not connected.
    if let Ok(Some(_)) = child.try_wait() {
        let why = match said {
            Some(said) => said.await.unwrap_or_default(),
            None => String::new(),
        };
        let error = trf!(
            en,
            "Сервер одразу зупинився. {}",
            "The server stopped at once. {}",
            why
        );
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": error.trim_end() })),
        )
            .into_response();
    }
    *server = Some(child);
    drop(server);
    let config = Config::load(&wizard.config_path).ok();
    let site = config.as_ref().map(Config::origin).unwrap_or_default();
    let setup_url = config
        .as_ref()
        .and_then(Config::local_url)
        .unwrap_or_else(|| site.clone());
    let code = config.and_then(|config| {
        std::fs::read_to_string(config.data_dir.join(crate::owner_link::SETUP_FILE))
            .ok()
            .map(|code| code.trim().to_owned())
    });
    Json(json!({ "site": site, "owner_url": setup_url, "setup_code": code })).into_response()
}

async fn stop(State(wizard): State<Arc<Wizard>>) -> Json<Value> {
    if let Some(mut child) = wizard.server.lock().await.take() {
        // A failed kill means it already exited.
        let _ = child.kill().await;
    }
    Json(json!({ "ok": true }))
}

async fn page() -> Response {
    embedded_text("wizard.html").map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |html| Html(html).into_response(),
    )
}

async fn help_page() -> Response {
    embedded_text("help.html").map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |html| {
            Html(
                html.replace("{{THEME}}", "syrnyk")
                    .replace("{{SITE_NAME}}", "SyrnykCast"),
            )
            .into_response()
        },
    )
}

/// Blocks other websites, DNS rebinding and other local users' programs.
async fn guard(State(wizard): State<Arc<Wizard>>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !wizard.origin_hosts.iter().any(|allowed| allowed == host) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if request.uri().path().starts_with("/api/") {
        let token = headers
            .get("x-wizard-token")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let origin_ok = headers
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
            .is_none_or(|origin| {
                wizard
                    .origin_hosts
                    .iter()
                    .any(|allowed| origin == format!("http://{allowed}"))
            });
        if !origin_ok || !crate::crypto::secrets_equal(token, &wizard.token) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let mut response = next.run(request).await;
    let origin = format!("http://{}", wizard.origin_hosts[0]);
    if let Ok(policy) = HeaderValue::from_str(&policy_for(&origin)) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// Runs the wizard until it is stopped.
///
/// # Errors
/// Fails when the configuration or the local port cannot be prepared.
pub async fn run(config_path: PathBuf, open_browser: bool) -> Result<(), String> {
    ensure_config(&config_path).map_err(|error| error.to_string())?;
    let data_dir =
        Config::load(&config_path).map_or_else(|_| default_data_dir(), |config| config.data_dir);
    std::fs::create_dir_all(&data_dir).map_err(|error| error.to_string())?;
    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", DEFAULT_PORT)).await {
        Ok(listener) => listener,
        Err(_) => tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| error.to_string())?,
    };
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let token = random_token().map_err(|error| error.to_string())?;
    let wizard = Arc::new(Wizard {
        config_path,
        data_dir,
        origin_hosts: [format!("127.0.0.1:{port}"), format!("localhost:{port}")],
        token: token.clone(),
        server: Mutex::new(None),
        guarded: GuardedClient::new().map_err(|error| error.to_string())?,
        english: AtomicBool::new(false),
    });
    let router = Router::new()
        .route("/", get(page))
        .route("/help", get(help_page))
        .route("/assets/{*path}", get(asset))
        .route("/themes.css", get(themes_css))
        .route("/theme.css", get(empty_css))
        .route("/api/state", get(state))
        .route("/api/diagnose", post(diagnose))
        .route("/api/save", post(save))
        .route("/api/apply", post(apply))
        .route("/api/launch", post(launch))
        .route("/api/stop", post(stop))
        .route("/api/ai-report", post(ai_report))
        .layer(middleware::from_fn_with_state(Arc::clone(&wizard), guard))
        .with_state(Arc::clone(&wizard));
    let address = format!("http://127.0.0.1:{port}/#{token}");
    println!(
        "Майстер налаштування SyrnykCast відкрито:\n{address}\nЩоб завершити, натисніть Ctrl+C."
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();
    // Opening a browser is a convenience; the link above still works without it.
    if open_browser {
        let _ = Command::new("xdg-open")
            .arg(&address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|error| error.to_string())
}

/// Tells whether a TCP service answers on this computer.
#[must_use]
pub fn local_port_open(port: u16) -> bool {
    TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(200),
    )
    .is_ok()
}

/// Validates a domain for the command line.
///
/// # Errors
/// Returns a message when the domain is unusable.
pub fn check_domain(domain: &str) -> Result<(), String> {
    validate_domain(domain).map_err(|error| error.to_string())
}

/// Applies a saved plan. Must run as root; returns the process exit code.
#[must_use]
pub fn network_apply(plan_path: &Path, firewall_only: bool) -> u8 {
    use std::os::unix::fs::MetadataExt;
    if std::fs::metadata("/proc/self").map_or(true, |meta| meta.uid() != 0) {
        eprintln!("Цю дію можна виконати лише з правами адміністратора.");
        return 77;
    }
    let plan: Option<NetworkPlan> = std::fs::read_to_string(plan_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let Some(plan) = plan.filter(|plan| plan.validate().is_ok()) else {
        eprintln!("Файл плану неправильний.");
        return 64;
    };
    let mut system = netplan::RealSystem;
    let mut steps = Vec::new();
    if !firewall_only {
        steps.extend(netplan::apply_caddy(&mut system, &plan));
    }
    if steps.iter().all(|step| step.ok) {
        steps.push(netplan::apply_firewall(&mut system, &plan));
        if let Ok(text) = serde_json::to_string_pretty(&plan) {
            use netplan::System;
            // The saved copy only serves re-applying rules after a reboot.
            let _ = system.write(netplan::SAVED_PLAN, &text);
        }
    }
    let ok = steps.iter().all(|step| step.ok);
    println!(
        "{}",
        serde_json::to_string(&steps).unwrap_or_else(|_| "[]".into())
    );
    u8::from(!ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_domain_of_an_earlier_run_is_kept_for_the_same_site() {
        let plan = |previous: &str| {
            format!(
                r#"{{"domain":"stream.example.ua","previous_domain":{previous},"https_port":443,"app_port":8080,"media_port":3478}}"#
            )
        };
        let old = plan(r#""old.example.ua""#);
        let kept = previous_domain(&old, "stream.example.ua");
        assert_eq!(kept.as_deref(), Some("old.example.ua"));
        assert_eq!(previous_domain(&old, "other.example.ua"), None);
        assert_eq!(previous_domain(&plan("null"), "stream.example.ua"), None);
        let damaged = plan(r#""old.example.ua { respond }""#);
        assert_eq!(previous_domain(&damaged, "stream.example.ua"), None);
        assert_eq!(previous_domain("", "stream.example.ua"), None);
    }

    #[test]
    fn default_gateway_is_read_from_the_route_table() {
        let routes =
            "Iface Destination Gateway Flags\neth0 0058A8C0 00000000 1\neth0 00000000 0158A8C0 3\n";
        assert_eq!(parse_gateway(routes), Some(Ipv4Addr::new(192, 168, 88, 1)));
    }

    #[test]
    fn nat_pmp_answer_gives_the_router_address() {
        let answer = [0, 128, 0, 0, 0, 0, 0, 1, 100, 64, 1, 2];
        assert_eq!(parse_nat_pmp(&answer), Some(Ipv4Addr::new(100, 64, 1, 2)));
        assert!(
            is_private_v4(Ipv4Addr::new(100, 64, 1, 2)),
            "carrier-grade NAT counts as private"
        );
        assert_eq!(
            parse_nat_pmp(&[0, 128, 0, 3, 0, 0, 0, 1, 1, 2, 3, 4]),
            None,
            "an error result has no address"
        );
        assert_eq!(
            parse_nat_pmp(&[0, 128, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]),
            None,
            "a router that waits for its line has none either"
        );
    }

    #[test]
    fn dynamic_address_names_are_recognised() {
        assert!(looks_dynamic("176-36-1-2.dynamic.pool.example.ua"));
        assert!(!looks_dynamic("mail.example.ua"));
    }

    #[test]
    fn configuration_update_keeps_other_values() {
        let choice = Choice {
            domain: "stream.example.ua".into(),
            previous_domain: None,
            https_port: 443,
            app_port: 8081,
            media_port: 3478,
            local_only: false,
            external_checks: false,
            tunnel: false,
            tunnel_token: String::new(),
            accept_cloudflare: false,
            dyndns: String::new(),
            dyndns_token: String::new(),
            relay: false,
            vps_address: String::new(),
            language: None,
        };
        let existing =
            "base_url = 'http://localhost:8080'\n[geo]\ncountry_header = 'CF-IPCountry'\n";
        let text = updated_config(
            existing,
            &choice,
            &choice.plan(),
            Path::new("/var/lib/syrnykcast"),
        )
        .unwrap_or_default();
        let config = Config::parse(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(config.origin(), "https://stream.example.ua");
        assert_eq!(config.geo.country_header, "CF-IPCountry");
        assert_eq!(
            config.media.announce.as_deref(),
            Some("stream.example.ua:3478")
        );
        assert_eq!(config.bind.port(), 8081);
        assert!(config.trusted_proxy);
        assert_eq!(config.tunnel_address(), None);
    }

    #[test]
    fn a_refused_choice_changes_neither_the_settings_nor_the_saved_tokens() {
        let dir = std::env::temp_dir().join(format!("syrnyk-wizard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wizard = Wizard {
            config_path: dir.join("config.toml"),
            data_dir: dir.clone(),
            token: String::new(),
            origin_hosts: [String::new(), String::new()],
            server: Mutex::new(None),
            guarded: GuardedClient::new().unwrap(),
            english: AtomicBool::new(true),
        };
        let choice = |fields: Value| -> Choice {
            let mut whole = json!({ "domain": "stream.example.ua", "https_port": 443, "app_port": 8081, "media_port": 8189, "language": "en" });
            whole
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            serde_json::from_value(whole).unwrap()
        };
        let token = "dedyn-token-0123456789abcdef";
        save_choice(
            &wizard,
            &choice(json!({ "dyndns": "desec", "dyndns_token": token })),
        )
        .unwrap();
        let settings = std::fs::read_to_string(&wizard.config_path).unwrap();
        let kept = || {
            saved_secrets(&dir)
                .and_then(|secrets| dyndns::load_token(&secrets, &dir))
                .is_some()
        };
        assert!(settings.contains("desec") && kept());
        // The VPS path without the address of the VPS.
        assert!(save_choice(&wizard, &choice(json!({ "relay": true }))).is_err());
        assert_eq!(
            std::fs::read_to_string(&wizard.config_path).unwrap(),
            settings
        );
        assert!(kept());
        // A slip of the hand in the file: the rest of it is not thrown away.
        let broken = format!("clips_dir = \"/srv/clips\nx =\n{settings}");
        std::fs::write(&wizard.config_path, &broken).unwrap();
        let refused = save_choice(&wizard, &choice(json!({}))).unwrap_err();
        assert!(refused.contains("mistake"), "{refused}");
        assert_eq!(
            std::fs::read_to_string(&wizard.config_path).unwrap(),
            broken
        );
        assert!(kept());
        // A choice that is saved forgets the token it no longer needs.
        std::fs::write(&wizard.config_path, &settings).unwrap();
        save_choice(&wizard, &choice(json!({}))).unwrap();
        assert!(!kept());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn the_last_words_of_a_server_that_stopped_are_kept_short() {
        assert_eq!(
            last_words("  Порт зайнятий\n".as_bytes()).await,
            "Порт зайнятий"
        );
        assert_eq!(last_words(&b""[..]).await, "");
        let long = "ї".repeat(5_000) + "кінець";
        let kept = last_words(long.as_bytes()).await;
        assert_eq!(kept.chars().count(), LAST_WORDS);
        assert!(kept.ends_with("їкінець"));
    }

    #[test]
    fn a_tunnel_announces_no_cloudflare_address_and_trusts_no_forwarding() {
        let choice = Choice {
            domain: "stream.example.ua".into(),
            previous_domain: None,
            https_port: 443,
            app_port: 8080,
            media_port: 3478,
            local_only: false,
            external_checks: false,
            tunnel: true,
            tunnel_token: String::new(),
            accept_cloudflare: true,
            dyndns: "cloudflare".to_owned(),
            dyndns_token: String::new(),
            relay: false,
            vps_address: String::new(),
            language: Some(crate::site_language::SiteLanguage::En),
        };
        let existing = "base_url = 'https://stream.example.ua'\n[media]\nannounce = 'stream.example.ua:3478'\n";
        let text = updated_config(
            existing,
            &choice,
            &choice.plan(),
            Path::new("/var/lib/syrnykcast"),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let config = Config::parse(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(config.media.announce, None);
        assert!(!config.trusted_proxy);
        assert_eq!(config.tunnel_address(), "127.0.0.1:8082".parse().ok());
        // The language the wizard read from the owner's browser (В-743).
        assert_eq!(
            config.language,
            Some(crate::site_language::SiteLanguage::En)
        );
        assert_eq!(
            config.dyndns.provider,
            DyndnsProvider::None,
            "a tunnel never runs beside dynamic DNS"
        );
        // Switching back to the direct path removes the tunnel again; the DNS service chosen in
        // the form now keeps the record.
        let direct = Choice {
            tunnel: false,
            ..choice
        };
        let text = updated_config(
            &text,
            &direct,
            &direct.plan(),
            Path::new("/var/lib/syrnykcast"),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let config = Config::parse(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(config.tunnel_address(), None);
        assert_eq!(config.dyndns.provider, DyndnsProvider::Cloudflare);
        assert_eq!(
            config.media.announce.as_deref(),
            Some("stream.example.ua:3478")
        );
        // Through the owner's VPS video listens on the tunnel address and is announced on the
        // VPS; dynamic DNS is not needed, since the domain points at the VPS.
        let relay = Choice {
            relay: true,
            // A public resolver stands in for a VPS: documentation ranges count as not public.
            vps_address: " 9.9.9.9 ".to_owned(),
            ..direct
        };
        let text = updated_config(
            &text,
            &relay,
            &relay.plan(),
            Path::new("/var/lib/syrnykcast"),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let config = Config::parse(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(Some(config.media.udp_bind), "10.66.66.2:3478".parse().ok());
        assert_eq!(config.media.announce.as_deref(), Some("9.9.9.9:3478"));
        assert_eq!(config.dyndns.provider, DyndnsProvider::None);
        assert!(
            config.trusted_proxy,
            "Caddy at home still forwards the visitor's address"
        );
        let home_address = Choice {
            vps_address: "192.168.1.10".to_owned(),
            ..relay
        };
        assert_eq!(home_address.vps(), None, "a home address is not a VPS");
    }

    fn facts(
        behind_router: bool,
        router_wan: Option<&str>,
        public: Option<&str>,
        address_changed: bool,
        name_looks_dynamic: bool,
    ) -> NetworkFacts {
        NetworkFacts {
            behind_router,
            router_wan: router_wan.and_then(|text| text.parse().ok()),
            public: public.and_then(|text| text.parse().ok()),
            address_changed,
            name_looks_dynamic,
        }
    }

    #[test]
    fn the_network_case_follows_the_facts() {
        use NetworkCase::{Dynamic, NoPublicAddress, Static, Unknown};
        // Public resolvers stand in for home addresses: documentation ranges count as not public.
        let public = Some("9.9.9.9");
        // CGNAT: the router got a service address from the provider's shared range.
        assert_eq!(
            classify_network(&facts(true, Some("100.64.12.5"), public, false, false)),
            NoPublicAddress
        );
        assert_eq!(
            classify_network(&facts(true, Some("10.20.0.3"), None, false, false)),
            NoPublicAddress
        );
        // Another NAT between the router and the internet.
        assert_eq!(
            classify_network(&facts(true, Some("1.1.1.1"), public, false, false)),
            NoPublicAddress
        );
        // The router's outside address is the public one.
        assert_eq!(
            classify_network(&facts(true, public, public, false, false)),
            Static
        );
        assert_eq!(
            classify_network(&facts(true, public, public, true, false)),
            Dynamic
        );
        assert_eq!(
            classify_network(&facts(true, public, public, false, true)),
            Dynamic
        );
        // A server with the public address on its own network card.
        assert_eq!(
            classify_network(&facts(false, None, public, false, false)),
            Static
        );
        assert_eq!(
            classify_network(&facts(false, None, public, true, false)),
            Dynamic
        );
        // The router said nothing: a shared address cannot be ruled out.
        assert_eq!(
            classify_network(&facts(true, None, public, false, false)),
            Unknown
        );
        assert_eq!(
            classify_network(&facts(true, None, public, true, false)),
            Dynamic
        );
        assert_eq!(
            classify_network(&facts(false, None, None, false, false)),
            Unknown
        );
    }

    #[test]
    fn the_checks_speak_the_language_of_the_owners_browser() {
        // An English browser gets English advice, with the same stable id the page acts on.
        let english = path_advice(NetworkCase::Dynamic, true);
        assert_eq!(english.title, "Recommended path: dynamic DNS");
        assert_eq!(english.id, "dyndns_advised");
        let ukrainian = path_advice(NetworkCase::Dynamic, false);
        assert_eq!(ukrainian.title, "Рекомендований шлях: динамічний DNS");
        assert_eq!(ukrainian.id, english.id);
        // Every case has an English text without Cyrillic letters in it.
        for case in [
            NetworkCase::Static,
            NetworkCase::Dynamic,
            NetworkCase::NoPublicAddress,
            NetworkCase::Unknown,
        ] {
            let advice = path_advice(case, true);
            let text = format!("{} {} {}", advice.title, advice.detail, advice.fix);
            assert!(
                !text.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c)),
                "{text}"
            );
        }
        assert_eq!(
            plan_error_text(&netplan::PlanError::Port(53), true),
            "Port 53 cannot be used"
        );
        assert_eq!(
            plan_error_text(&netplan::PlanError::Port(53), false),
            netplan::PlanError::Port(53).to_string()
        );
        // The ports offered for video explain themselves in both languages.
        for (_, uk, en) in MEDIA_PORTS {
            assert!(!uk.is_empty() && en.is_ascii(), "{en}");
        }
    }
}
