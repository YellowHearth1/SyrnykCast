//! Server configuration file.

use ipnet::IpNet;
use serde::Deserialize;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use thiserror::Error;
use url::Url;

/// The configuration cannot be used.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The file could not be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// File path.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// The TOML is invalid.
    #[error("invalid configuration: {0}")]
    Parse(#[from] toml::de::Error),
    /// A value is not acceptable.
    #[error("invalid configuration: {0}")]
    Invalid(&'static str),
}

/// Media relay settings.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MediaConfig {
    /// Local UDP address for WebRTC.
    pub udp_bind: SocketAddr,
    /// Public `host:port` announced to viewers and OBS. A domain is resolved at startup.
    pub announce: Option<String>,
    /// `ip:port` for devices in the local network.
    pub announce_local: Option<SocketAddr>,
    /// Maximum simultaneous viewers.
    pub max_viewers: usize,
    /// FFmpeg program used for hardware tests.
    pub ffmpeg: String,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            udp_bind: SocketAddr::from(([0, 0, 0, 0], 8189)),
            announce: None,
            announce_local: None,
            max_viewers: 500,
            ffmpeg: "ffmpeg".into(),
        }
    }
}

/// Country refusal (В-659): the site's own copy of DB-IP's country database, and optionally a
/// country header from a proxy or CDN in front of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct GeoConfig {
    /// Header holding the two-letter country code; empty means no such header.
    pub country_header: String,
    /// Refused country codes: muscovy and Iran (В-668). Belarus is not refused: the regime does
    /// not let people leave the country freely.
    pub blocked: Vec<String>,
    /// Download DB-IP's free country database and keep it up to date (`geo`).
    pub update_database: bool,
}

impl Default for GeoConfig {
    fn default() -> Self {
        Self {
            country_header: String::new(),
            blocked: vec!["RU".into(), "IR".into()],
            update_database: true,
        }
    }
}

impl GeoConfig {
    /// Whether visitors from this country are refused.
    #[must_use]
    pub fn refuses(&self, country: [u8; 2]) -> bool {
        self.blocked
            .iter()
            .any(|code| code.as_bytes().eq_ignore_ascii_case(&country))
    }
}

/// The intermediary that carries the site when the home connection has no usable public address
/// (В-738). Off by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TunnelProvider {
    /// Visitors reach the site directly, through Caddy.
    #[default]
    None,
    /// Cloudflare Tunnel: `cloudflared` on this computer carries HTTP and WebSocket.
    Cloudflare,
}

impl TunnelProvider {
    /// Name other sites, apps and viewers see; none when the site is reached directly (В-739).
    #[must_use]
    pub const fn public_name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Cloudflare => Some("cloudflare"),
        }
    }
}

/// Tunnel settings (В-738).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TunnelConfig {
    /// Which intermediary carries the site.
    pub provider: TunnelProvider,
    /// Local address only the tunnel's connector uses. Requests that arrive here are the only ones
    /// whose `CF-Connecting-IP` and `CF-IPCountry` headers are believed. By default the port two
    /// after `bind`, on loopback.
    pub bind: Option<SocketAddr>,
}

/// Service that keeps the site's DNS record on a home address that changes (В-738). Off by
/// default; the token lives sealed in the data directory, never in this file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DyndnsProvider {
    /// The record is kept by hand or by the router.
    #[default]
    None,
    /// Cloudflare's DNS API, with a token allowed to edit DNS of the site's zone.
    Cloudflare,
    /// deSEC's update service, for `dedyn.io` names and domains hosted at deSEC.
    Desec,
}

/// Dynamic DNS settings (В-738).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DyndnsConfig {
    /// Which service updates the record of the site's own name (the host of `base_url`).
    pub provider: DyndnsProvider,
}

/// Whole configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Public address of the site, for example `https://stream.example.ua`.
    pub base_url: Url,
    /// Local HTTP address. Caddy connects here.
    #[serde(default = "default_bind")]
    pub bind: SocketAddr,
    /// The owner's local door: an address, or `off`. By default the port after `bind` on loopback.
    #[serde(default)]
    pub local_bind: Option<String>,
    /// Address connections from the host arrive from, found at startup in a container.
    #[serde(skip)]
    pub local_gateway: Option<IpAddr>,
    /// Directory for the database and the key file.
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    /// Folder for clips kept on the site, on another disk (requirement В-143); by default
    /// `<data_dir>/clips/kept`. Set here, on the server's own computer, never from the panel.
    #[serde(default)]
    pub clips_dir: Option<PathBuf>,
    /// Folder for the backups the site makes by itself, best on another disk; by default
    /// `<data_dir>/backups`. Set here, on the server's own computer, never from the panel.
    #[serde(default)]
    pub backup_dir: Option<PathBuf>,
    /// A file with donations to the streamer's monobank jar, written by a separate program on this
    /// computer that keeps the bank's token to itself (requirement В-626, [`crate::monobank_file`]).
    /// While it is set, the site asks for no token and never contacts monobank. Set here, on the
    /// server's own computer, never from the panel.
    #[serde(default)]
    pub monobank_file: Option<PathBuf>,
    /// Trust `X-Forwarded-For` from the reverse proxy.
    #[serde(default = "default_trusted_proxy")]
    pub trusted_proxy: bool,
    /// Networks of a proxy that is not on loopback, such as a container network.
    #[serde(default)]
    pub trusted_proxy_networks: Vec<IpNet>,
    /// Media settings.
    #[serde(default)]
    pub media: MediaConfig,
    /// Country blocking.
    #[serde(default)]
    pub geo: GeoConfig,
    /// Tunnel for a connection without a usable public address (В-738).
    #[serde(default)]
    pub tunnel: TunnelConfig,
    /// Updating the site's DNS record when the home address changes (В-738).
    #[serde(default)]
    pub dyndns: DyndnsConfig,
    /// The site's main language chosen at setup, `uk` or `en` (В-743); without it the system's
    /// language decides. The owner changes it later in «Сайт».
    #[serde(default)]
    pub language: Option<crate::site_language::SiteLanguage>,
}

/// Value of `local_bind` that closes the local door.
const LOCAL_DOOR_OFF: &str = "off";
/// Inside a container the port must be reachable for publishing on the host's loopback.
const DEFAULT_CONTAINER_LOCAL_BIND: &str = "0.0.0.0:8081";

fn default_bind() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 8080))
}

fn default_data_dir() -> PathBuf {
    PathBuf::from("/var/lib/syrnykcast")
}

const fn default_trusted_proxy() -> bool {
    true
}

/// The isolated server may read the whole folder of the monobank file: the file is replaced by a new
/// one on every write, and Landlock follows folders, not names. So the folder has to be one of its
/// own, never the root, a top folder such as `/home` or `/etc`, or somebody's home folder.
fn check_monobank_file(file: &Path) -> Result<(), ConfigError> {
    use std::path::Component;
    let plain = file.is_absolute()
        && file
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)));
    let (Some(folder), Some(_), true) = (file.parent(), file.file_name(), plain) else {
        return Err(ConfigError::Invalid(
            "monobank_file must be a full path without `..`",
        ));
    };
    // Folders that hold other people's folders: `/home/user` or `/var/lib` is not one's own yet.
    let shared = [
        ("/var/home", 4),
        ("/run/media", 5),
        ("/run/user", 4),
        ("/home", 3),
        ("/var", 3),
        ("/run", 3),
        ("/mnt", 3),
        ("/media", 3),
    ];
    let least = shared
        .iter()
        .find(|(top, _)| folder.starts_with(top))
        .map_or(2, |(_, least)| *least);
    if folder.components().count() - 1 < least {
        return Err(ConfigError::Invalid(
            "monobank_file must lie in a folder of its own, not in a home or system folder",
        ));
    }
    Ok(())
}

impl Config {
    /// Parses and validates configuration text.
    ///
    /// # Errors
    /// Fails on invalid TOML, or when `base_url` is unusable or plain HTTP on a public name.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text)?;
        if config.base_url.host_str().is_none() {
            return Err(ConfigError::Invalid("base_url must contain a host"));
        }
        if config.base_url.path() != "/" || config.base_url.query().is_some() {
            return Err(ConfigError::Invalid("base_url must not contain a path"));
        }
        if config
            .tunnel
            .bind
            .is_some_and(|address| !address.ip().is_loopback())
        {
            return Err(ConfigError::Invalid(
                "tunnel.bind must be a loopback address",
            ));
        }
        if config.tunnel.provider != TunnelProvider::None
            && config.dyndns.provider != DyndnsProvider::None
        {
            // Through a tunnel the name points at Cloudflare; writing the home address into it
            // would send visitors past the tunnel to a router that does not answer.
            return Err(ConfigError::Invalid("dyndns and tunnel cannot both be on"));
        }
        if let Some(value) = config.local_bind.as_deref()
            && value != LOCAL_DOOR_OFF
            && value.parse::<SocketAddr>().is_err()
        {
            return Err(ConfigError::Invalid("local_bind must be an address or off"));
        }
        if config.base_url.scheme() != "https" && !config.is_local_development() {
            return Err(ConfigError::Invalid(
                "base_url must use https unless it is localhost",
            ));
        }
        if let Some(file) = &config.monobank_file {
            check_monobank_file(file)?;
        }
        Ok(config)
    }

    /// Builds the configuration of a container from `SYRNYKCAST_*` variables.
    ///
    /// # Errors
    /// Fails when `SYRNYKCAST_BASE_URL` is missing or a value is invalid.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_values(&std::env::vars().collect())
    }

    fn from_values(values: &HashMap<String, String>) -> Result<Self, ConfigError> {
        let get = |name: &str, default: &str| {
            values
                .get(name)
                .filter(|value| !value.is_empty())
                .map_or(default, String::as_str)
                .to_owned()
        };
        let base_url = values
            .get("SYRNYKCAST_BASE_URL")
            .filter(|value| !value.is_empty())
            .ok_or(ConfigError::Invalid("SYRNYKCAST_BASE_URL is required"))?;
        let port = get("SYRNYKCAST_MEDIA_PORT", "8189");
        let mut media = toml::Table::new();
        media.insert("udp_bind".into(), format!("0.0.0.0:{port}").into());
        if let Some(announce) = values
            .get("SYRNYKCAST_ANNOUNCE")
            .filter(|value| !value.is_empty())
        {
            media.insert("announce".into(), announce.clone().into());
        }
        if let Some(local) = values
            .get("SYRNYKCAST_ANNOUNCE_LOCAL")
            .filter(|value| !value.is_empty())
        {
            media.insert("announce_local".into(), local.clone().into());
        }
        let networks: Vec<toml::Value> = get("SYRNYKCAST_TRUSTED_PROXIES", "")
            .split(',')
            .map(str::trim)
            .filter(|network| !network.is_empty())
            .map(|network| network.to_owned().into())
            .collect();
        let mut table = toml::Table::new();
        if let Some(folder) = values
            .get("SYRNYKCAST_BACKUP_DIR")
            .filter(|value| !value.is_empty())
        {
            table.insert("backup_dir".into(), folder.clone().into());
        }
        if let Some(file) = values
            .get("SYRNYKCAST_MONOBANK_FILE")
            .filter(|value| !value.is_empty())
        {
            table.insert("monobank_file".into(), file.clone().into());
        }
        table.insert("base_url".into(), base_url.clone().into());
        table.insert("bind".into(), get("SYRNYKCAST_BIND", "0.0.0.0:8080").into());
        table.insert(
            "local_bind".into(),
            get("SYRNYKCAST_LOCAL_BIND", DEFAULT_CONTAINER_LOCAL_BIND).into(),
        );
        table.insert(
            "data_dir".into(),
            get("SYRNYKCAST_DATA_DIR", "/data").into(),
        );
        table.insert("trusted_proxy".into(), (!networks.is_empty()).into());
        table.insert("trusted_proxy_networks".into(), networks.into());
        table.insert("media".into(), media.into());
        Self::parse(
            &toml::to_string(&table)
                .map_err(|_| ConfigError::Invalid("invalid container settings"))?,
        )
    }

    /// Where the owner's local door listens. A site on localhost needs no second door.
    #[must_use]
    pub fn local_address(&self) -> Option<SocketAddr> {
        if self.is_local_development() {
            return None;
        }
        match self.local_bind.as_deref() {
            Some(LOCAL_DOOR_OFF) => None,
            Some(value) => value.parse().ok(),
            None => Some(SocketAddr::from((
                [127, 0, 0, 1],
                self.bind.port().checked_add(1)?,
            ))),
        }
    }

    /// Address the owner opens on this computer.
    #[must_use]
    pub fn local_url(&self) -> Option<String> {
        self.local_address()
            .map(|address| format!("http://localhost:{}", address.port()))
    }

    /// The site's public host for notes such as «більше на stream.example.ua» (В-699), without
    /// `www.`; none while the site is reachable only from this computer or the home network.
    #[must_use]
    pub fn public_host(&self) -> Option<String> {
        if self.is_local_development() || crate::netguard::check_public_url(&self.base_url).is_err()
        {
            return None;
        }
        self.base_url
            .host_str()
            .map(|host| syrnyk_core::relay::bare_host(host).to_owned())
    }

    /// Where the tunnel's connector (`cloudflared`) delivers visitors, when a tunnel is on.
    #[must_use]
    pub fn tunnel_address(&self) -> Option<SocketAddr> {
        if self.tunnel.provider == TunnelProvider::None || self.is_local_development() {
            return None;
        }
        self.tunnel.bind.or_else(|| {
            Some(SocketAddr::from((
                [127, 0, 0, 1],
                self.bind.port().checked_add(2)?,
            )))
        })
    }

    /// True when forwarded client addresses from this peer can be believed.
    #[must_use]
    pub fn trusts_proxy(&self, peer: IpAddr) -> bool {
        self.trusted_proxy
            && (peer.is_loopback()
                || self
                    .trusted_proxy_networks
                    .iter()
                    .any(|network| network.contains(&peer)))
    }

    /// Loads the configuration file.
    ///
    /// # Errors
    /// Fails when the file is missing or invalid.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text)
    }

    /// True when the site runs on the developer's own machine over plain HTTP.
    #[must_use]
    pub fn is_local_development(&self) -> bool {
        self.base_url.scheme() == "http"
            && matches!(
                self.base_url.host_str(),
                Some("localhost" | "127.0.0.1" | "[::1]")
            )
    }

    /// Origin string compared with the browser's `Origin` header.
    #[must_use]
    pub fn origin(&self) -> String {
        self.base_url.origin().ascii_serialization()
    }

    /// Builds an absolute link on this site.
    #[must_use]
    pub fn absolute(&self, path: &str) -> String {
        format!("{}{path}", self.origin())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_dns_is_off_by_default_and_never_beside_a_tunnel() {
        let plain = Config::parse("base_url = 'https://stream.example.ua'").unwrap();
        assert_eq!(plain.dyndns.provider, DyndnsProvider::None);
        let desec =
            Config::parse("base_url = 'https://stream.example.ua'\n[dyndns]\nprovider = 'desec'")
                .unwrap();
        assert_eq!(desec.dyndns.provider, DyndnsProvider::Desec);
        assert!(
            Config::parse(
                "base_url = 'https://stream.example.ua'\n[dyndns]\nprovider = 'cloudflare'\n[tunnel]\nprovider = 'cloudflare'",
            )
            .is_err()
        );
        assert!(
            Config::parse("base_url = 'https://stream.example.ua'\n[dyndns]\ntoken = 'x'").is_err(),
            "a token is never kept in the settings file"
        );
    }

    #[test]
    fn the_tunnel_door_is_off_by_default_and_stays_on_loopback() {
        let plain = Config::parse("base_url = 'https://stream.example.ua'").unwrap();
        assert_eq!(plain.tunnel_address(), None);
        let tunnel = Config::parse(
            "base_url = 'https://stream.example.ua'\nbind = '127.0.0.1:8080'\n[tunnel]\nprovider = 'cloudflare'",
        )
        .unwrap();
        assert_eq!(
            tunnel.tunnel_address(),
            Some("127.0.0.1:8082".parse().unwrap())
        );
        let custom = Config::parse(
            "base_url = 'https://stream.example.ua'\n[tunnel]\nprovider = 'cloudflare'\nbind = '127.0.0.1:9000'",
        )
        .unwrap();
        assert_eq!(
            custom.tunnel_address(),
            Some("127.0.0.1:9000".parse().unwrap())
        );
        assert!(
            Config::parse(
                "base_url = 'https://stream.example.ua'\n[tunnel]\nprovider = 'cloudflare'\nbind = '0.0.0.0:9000'",
            )
            .is_err()
        );
        let home =
            Config::parse("base_url = 'http://localhost:8080'\n[tunnel]\nprovider = 'cloudflare'")
                .unwrap();
        assert_eq!(home.tunnel_address(), None);
    }

    #[test]
    fn kept_clips_stay_in_the_data_folder_unless_another_disk_is_named() {
        let plain = Config::parse("base_url = 'https://stream.example.ua'").unwrap();
        assert_eq!(plain.clips_dir, None);
        let other = Config::parse(
            "base_url = 'https://stream.example.ua'\nclips_dir = '/srv/stream disk/clips'",
        )
        .unwrap();
        assert_eq!(
            other.clips_dir,
            Some(PathBuf::from("/srv/stream disk/clips"))
        );
    }

    #[test]
    fn the_monobank_file_needs_a_full_path_in_a_folder_of_its_own() {
        let with = |path: &str| {
            Config::parse(&format!(
                "base_url = 'https://stream.example.ua'\nmonobank_file = '{path}'"
            ))
        };
        assert_eq!(
            with("/var/lib/jar-reader/donations.json")
                .unwrap()
                .monobank_file,
            Some(PathBuf::from("/var/lib/jar-reader/donations.json"))
        );
        assert!(with("/home/user/jar/donations.json").is_ok());
        assert!(with("/srv/jar/donations.json").is_ok());
        for wrong in [
            "donations.json",
            "/donations.json",
            "/etc/donations.json",
            "/home/user/donations.json",
            "/root/donations.json",
            "/var/lib/donations.json",
            "/var/home/user/donations.json",
            "/mnt/disk/donations.json",
            "/srv/jar/../../etc/ssh/key",
            "/",
            "",
        ] {
            assert!(with(wrong).is_err(), "{wrong}");
        }
        let plain = Config::parse("base_url = 'https://stream.example.ua'").unwrap();
        assert_eq!(plain.monobank_file, None);
    }

    #[test]
    fn public_sites_must_use_https() {
        assert!(Config::parse("base_url = 'http://stream.example.ua'").is_err());
        assert!(Config::parse("base_url = 'https://stream.example.ua'").is_ok());
        assert!(Config::parse("base_url = 'http://localhost:8080'").is_ok());
        assert!(Config::parse("base_url = 'https://stream.example.ua/live'").is_err());
    }

    #[test]
    fn the_public_host_has_no_www_and_a_home_site_has_none() {
        let host = |url: &str| {
            Config::parse(&format!("base_url = '{url}'"))
                .unwrap()
                .public_host()
        };
        assert_eq!(
            host("https://www.stream.example.ua"),
            Some("stream.example.ua".into())
        );
        assert_eq!(
            host("https://stream.example.ua"),
            Some("stream.example.ua".into())
        );
        assert_eq!(host("http://localhost:8080"), None);
        assert_eq!(host("https://192.168.1.10"), None);
    }

    #[test]
    fn unknown_keys_are_reported_instead_of_ignored() {
        assert!(Config::parse("base_url = 'https://a.ua'\nbnid = '0.0.0.0:80'").is_err());
    }

    #[test]
    fn container_settings_come_from_the_environment() {
        let values: HashMap<String, String> = [
            ("SYRNYKCAST_BASE_URL", "https://stream.example.ua"),
            ("SYRNYKCAST_ANNOUNCE", "stream.example.ua:8189"),
            ("SYRNYKCAST_TRUSTED_PROXIES", "172.16.0.0/12"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
        let config = Config::from_values(&values).unwrap();
        assert_eq!(config.bind.port(), 8080);
        assert_eq!(config.data_dir, PathBuf::from("/data"));
        assert!(config.trusts_proxy("172.18.0.9".parse().unwrap()));
        assert!(!config.trusts_proxy("203.0.113.9".parse().unwrap()));
        assert!(Config::from_values(&HashMap::new()).is_err());
    }

    #[test]
    fn a_direct_container_port_does_not_trust_forwarded_addresses() {
        let values: HashMap<String, String> = [(
            "SYRNYKCAST_BASE_URL".to_owned(),
            "http://localhost:8080".to_owned(),
        )]
        .into_iter()
        .collect();
        assert!(
            !Config::from_values(&values)
                .unwrap()
                .trusts_proxy("127.0.0.1".parse().unwrap())
        );
    }

    #[test]
    fn default_bind_stays_private_behind_caddy() {
        let config = Config::parse("base_url = 'https://a.ua'").unwrap();
        assert!(config.bind.ip().is_loopback());
        assert_eq!(config.geo.blocked, ["RU", "IR"]);
    }
}
