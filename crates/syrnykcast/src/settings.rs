//! Settings the owner changes from the website.

use serde::{Deserialize, Serialize};
use syrnyk_core::Platform;
use syrnyk_core::chat_admission::ChatAdmission;
use syrnyk_core::filter::WordAction;
use syrnyk_core::follow_thanks::FollowThanks;
use syrnyk_core::look::{self, Layout, Palette};
use syrnyk_core::own_look::OwnLook;
use syrnyk_core::relay::RelaySettings;

/// Longest accepted custom CSS or HTML, in bytes.
pub const MAX_CUSTOM_BYTES: usize = 256 * 1024;

/// Catalog of games with Ukrainian translations, with warnings about games not worth buying.
const DEFAULT_GAME_CATALOG_URL: &str = "https://yellowhearth1.neocities.org/";
const DEFAULT_GAME_CATALOG_NAME: &str = "Жовтий Вогник";
/// Longest chat rules text.
const MAX_RULES_CHARS: usize = 4_000;
/// Most panels under the stream.
const MAX_PANELS: usize = 20;
/// Longest id of a panel.
const MAX_PANEL_ID: usize = 16;
/// Longest text of one panel.
const MAX_PANEL_CHARS: usize = 4_000;
/// Most links shown on the offline page.
const MAX_SOCIAL_LINKS: usize = 12;

/// A link to the streamer's page elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialLink {
    /// Name shown on the button.
    pub title: String,
    /// Address.
    pub url: String,
}

/// A block of text under the stream, like a channel panel on Twitch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPanel {
    /// What the panel's place on the free grid is kept under (В-575); stays when the panels move.
    #[serde(default)]
    pub id: String,
    /// Heading.
    pub title: String,
    /// Text with line breaks and the owner's few marks (bold, links, line sizes; В-572), which
    /// the page reads itself (`web/assets/panel-text.js`).
    pub text: String,
    /// Optional link.
    #[serde(default)]
    pub link_url: String,
    /// Link caption.
    #[serde(default)]
    pub link_title: String,
    /// Spans the whole width of the panels instead of one column (В-575).
    #[serde(default)]
    pub wide: bool,
    /// The panel's picture, by its content hash (В-572); it leads to the link when there is one.
    #[serde(default)]
    pub image: Option<String>,
    /// What the picture shows, for screen readers.
    #[serde(default)]
    pub image_alt: String,
}

/// Gives every panel an id of its own. Panels saved before there were ids get the same ones at every
/// start: they are numbered in their order.
fn name_panels(panels: &mut [ChannelPanel]) {
    let mut taken = std::collections::HashSet::new();
    for panel in panels.iter_mut() {
        let fits = (1..=MAX_PANEL_ID).contains(&panel.id.len())
            && panel
                .id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
        if !fits || !taken.insert(panel.id.clone()) {
            panel.id.clear();
        }
    }
    let mut free = (1..).map(|number| format!("p{number}"));
    for panel in panels.iter_mut().filter(|panel| panel.id.is_empty()) {
        if let Some(id) = free.find(|id| !taken.contains(id)) {
            panel.id = id;
        }
    }
}

/// What the bot does with messages detected as muscovite, per platform.
///
/// New installations delete such messages everywhere; each removal waits in
/// the «Видалено фільтром» queue, where a wrongly caught author can be given immunity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageFilter {
    /// Action on Twitch.
    pub twitch: WordAction,
    /// Action on YouTube.
    pub youtube: WordAction,
    /// Action on the site.
    pub syrnykcast: WordAction,
}

impl Default for LanguageFilter {
    fn default() -> Self {
        Self {
            twitch: WordAction::Delete,
            youtube: WordAction::Delete,
            syrnykcast: WordAction::Delete,
        }
    }
}

impl LanguageFilter {
    /// The configured action for a platform.
    #[must_use]
    pub const fn action_for(self, platform: Platform) -> WordAction {
        match platform {
            Platform::Twitch => self.twitch,
            Platform::YouTube => self.youtube,
            Platform::SyrnykCast => self.syrnykcast,
        }
    }
}

/// Most relays a site publishes to.
const MAX_RELAYS: usize = 8;

/// Taking part in the shared list of SyrnykCast streamers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectorySettings {
    /// The channel appears in the list.
    pub enabled: bool,
    /// Nostr relays the note goes to.
    pub relays: Vec<String>,
    /// The language the streamer speaks, for the list's filter (В-353); empty when not given.
    pub language: String,
    /// The channel's topics for the list's filter and search (В-353).
    pub topics: Vec<String>,
}

impl Default for DirectorySettings {
    fn default() -> Self {
        Self {
            // A new site joins the public list only when its owner ticks the box: the record is
            // public and other Nostr clients show it too.
            enabled: false,
            relays: syrnyk_client::directory::DEFAULT_RELAYS
                .iter()
                .map(|relay| (*relay).to_owned())
                .collect(),
            language: String::new(),
            topics: Vec::new(),
        }
    }
}

impl DirectorySettings {
    /// Keeps only well-formed WebSocket addresses; whether a host may be contacted is decided
    /// when publishing.
    fn sanitize(&mut self) {
        let mut seen = Vec::new();
        for relay in &self.relays {
            let relay = relay.trim().trim_end_matches('/').to_owned();
            let usable = url::Url::parse(&relay).is_ok_and(|url| {
                matches!(url.scheme(), "wss" | "ws")
                    && url.host().is_some()
                    && url.username().is_empty()
            });
            if usable && !seen.contains(&relay) && seen.len() < MAX_RELAYS {
                seen.push(relay);
            }
        }
        self.relays = seen;
        self.language = syrnyk_client::directory::clean_language(&self.language);
        self.topics =
            syrnyk_client::directory::clean_topics(self.topics.iter().map(String::as_str));
    }
}

/// How long a broadcast waits for OBS to reconnect unless the streamer changes it.
pub const DEFAULT_RECONNECT_MINUTES: u8 = 2;
/// The longest wait; a longer break is a new broadcast.
pub const MAX_RECONNECT_MINUTES: u8 = 15;
/// Longest chat message on a new site (В-700).
pub const DEFAULT_MESSAGE_CHARS: usize = 1_000;
/// The shortest limit a streamer may set: a sentence or two must always fit.
pub const MIN_MESSAGE_CHARS: usize = 200;
/// The longest limit a streamer may set; `chat_guard::MAX_BYTES` is sized for it.
pub const MAX_MESSAGE_CHARS: usize = 2_000;

/// Site-wide settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteSettings {
    /// The shared list of SyrnykCast streamers.
    pub directory: DirectorySettings,
    /// Name of the site, replaces «SyrnykCast» everywhere.
    pub site_name: String,
    /// Short line under the name.
    pub tagline: String,
    /// Name of the built-in bot.
    pub bot_name: String,
    /// Current stream title.
    pub stream_title: String,
    /// Current game or category.
    pub game_title: String,
    /// Where the game can be found.
    pub game_url: String,
    /// Site with the game catalog; empty switches the catalog off.
    pub game_catalog_url: String,
    /// Name of that catalog, shown as the source of the data.
    pub game_catalog_name: String,
    /// Channel picture, content hash.
    pub channel_avatar: Option<String>,
    /// Wide channel background, content hash.
    pub channel_banner: Option<String>,
    /// Blocks shown under the stream.
    pub panels: Vec<ChannelPanel>,
    /// Automatic moderation of message language.
    pub language_filter: LanguageFilter,
    /// Where people can find the streamer while the site is off.
    pub social_links: Vec<SocialLink>,
    /// Announced start of the next broadcast, Unix milliseconds.
    pub next_stream_at_ms: Option<i64>,
    /// The channel's goals and the fundraising goal shown as a strip above the chat (В-539).
    pub chat_goals: bool,
    /// Announcement text.
    pub next_stream_note: String,
    /// Minutes a broadcast waits for OBS after its connection broke; 0 ends it at once.
    pub reconnect_minutes: u8,
    /// During a broadcast anyone may see one picture of it, at most once a minute (`/frame.jpg`).
    pub live_frame: bool,
    /// Sites that may show the player in a frame (`/embed`): origins such as
    /// `https://example.ua`, or `*` for every site. Empty turns the page off.
    pub embed_sites: Vec<String>,
    /// Seconds between messages of one person; zero disables slow mode.
    pub slow_mode_seconds: u32,
    /// Chat rules people agree to before their first message. Empty means no agreement is asked.
    pub chat_rules: String,
    /// How a viewer gets into the chat: the rules, each rule point, a form or a test.
    pub chat_admission: ChatAdmission,
    /// Switches against a raid of trolls (В-772): sticker limit, text and emoji only, the
    /// newcomer threshold and «Захист від навали».
    pub chat_shield: syrnyk_core::chat_shield::ChatShield,
    /// Bans made on Twitch or YouTube also apply here.
    pub sync_platform_bans: bool,
    /// The bot removes forbidden words written directly on Twitch or YouTube.
    pub censor_platform_chat: bool,
    /// The bot has moderator rights on Twitch, which raises the sending limit.
    pub twitch_bot_is_moderator: bool,
    /// Longest message, in characters, that people may write in this site's chat (В-700).
    pub max_message_chars: usize,
    /// Only signed-in people see the stream on this site (owner's decision of 25 December 2026):
    /// its picture, the fallback through the site, rewinding, recordings and clips. Off by default.
    #[serde(default)]
    pub members_only_stream: bool,
    /// Days the chat is kept; 0 keeps it for good. `None` on a site written before this setting
    /// existed: nothing is removed there until the streamer chooses (`chat_keeping`).
    #[serde(default)]
    pub chat_keep_days: Option<u32>,
    /// Where chat is relayed.
    pub relay: RelaySettings,
    /// The bot's thanks for new followers on the other platforms (requirement В-692).
    pub follow_thanks: FollowThanks,
    /// The owner may also sign in through the public address. Needs the second factor.
    pub owner_remote_access: bool,
    /// Addresses the owner may use through the public address (Етап 9б). Empty allows any address
    /// once remote access is on. Changes only through its own endpoint on the server itself.
    #[serde(default)]
    pub owner_networks: Vec<ipnet::IpNet>,
    /// A completely free site (requirement В-588): no subscriptions, currency or payment buttons,
    /// and whatever a subscription or the currency used to give is free for everybody. The
    /// streamer's prices and tiers stay stored, so turning it off brings them back unchanged.
    pub free_site: bool,
    /// Built-in theme the look starts from.
    pub theme: String,
    /// Which default look this site has been brought up to ([`LOOK_DEFAULTS`]). Missing in sites
    /// written before В-780, so it reads as 0 there and [`SiteSettings::adopt_new_defaults`] runs
    /// once; every save writes the current number.
    #[serde(default)]
    pub look_defaults: u8,
    /// The streamer's own colours; `None` keeps those of the built-in theme.
    pub palette: Option<Palette>,
    /// Typeface, sizes and the position of the chat.
    pub layout: Layout,
    /// The streamer's own font files and the background behind the chat.
    pub own_look: OwnLook,
    /// Owner's CSS added after the theme.
    pub custom_css: String,
    /// Viewer designs the streamer offers on the site (В-173): a name and the code from a
    /// «#design=» link. Viewers see them in their «Вигляд» window and apply one after a look.
    #[serde(default)]
    pub design_gallery: Vec<GalleryDesign>,
    /// Sanitised HTML above the player.
    pub custom_header_html: String,
    /// Sanitised HTML at the end of the page.
    pub custom_footer_html: String,
}

impl Default for SiteSettings {
    fn default() -> Self {
        Self {
            site_name: "SyrnykCast".into(),
            tagline: "Власні трансляції без посередників".into(),
            bot_name: "Бот".into(),
            stream_title: "Трансляція".into(),
            game_title: String::new(),
            game_url: String::new(),
            game_catalog_url: DEFAULT_GAME_CATALOG_URL.into(),
            directory: DirectorySettings::default(),
            game_catalog_name: DEFAULT_GAME_CATALOG_NAME.into(),
            channel_avatar: None,
            channel_banner: None,
            panels: Vec::new(),
            language_filter: LanguageFilter::default(),
            social_links: Vec::new(),
            next_stream_at_ms: None,
            chat_goals: false,
            next_stream_note: String::new(),
            reconnect_minutes: DEFAULT_RECONNECT_MINUTES,
            live_frame: true,
            embed_sites: Vec::new(),
            slow_mode_seconds: 0,
            chat_rules: String::new(),
            chat_admission: ChatAdmission::default(),
            chat_shield: syrnyk_core::chat_shield::ChatShield::default(),
            sync_platform_bans: true,
            censor_platform_chat: true,
            twitch_bot_is_moderator: false,
            max_message_chars: DEFAULT_MESSAGE_CHARS,
            chat_keep_days: Some(1),
            members_only_stream: false,
            relay: RelaySettings::default(),
            follow_thanks: FollowThanks::default(),
            owner_remote_access: false,
            owner_networks: Vec::new(),
            free_site: false,
            theme: look::DEFAULT_PRESET.into(),
            look_defaults: LOOK_DEFAULTS,
            palette: None,
            layout: Layout::default(),
            own_look: OwnLook::default(),
            custom_css: String::new(),
            design_gallery: Vec::new(),
            custom_header_html: String::new(),
            custom_footer_html: String::new(),
        }
    }
}

/// The current default look, counted up when the default theme changes: 1 is the theme of
/// BuffyHunter21's badges (В-780).
pub const LOOK_DEFAULTS: u8 = 1;

impl SiteSettings {
    /// Brings settings stored by an older version to the current default look, once. A site whose
    /// stored theme is the old default and has no colours of its own never had a look chosen for
    /// it (the first-steps card said so too), so it takes the new default; any other choice is
    /// kept. Called when the settings are read from the database, before [`Self::sanitize`].
    pub fn adopt_new_defaults(&mut self) {
        if self.look_defaults < LOOK_DEFAULTS
            && self.palette.is_none()
            && self.theme == look::PREVIOUS_DEFAULT_PRESET
        {
            self.theme = look::DEFAULT_PRESET.into();
        }
        self.look_defaults = LOOK_DEFAULTS;
    }

    /// Short fingerprint of the chat rules; when the text changes, people agree again. The
    /// admission epoch is part of it once the streamer asked everyone to pass again; epoch 0
    /// keeps the fingerprints of sites made before that existed.
    #[must_use]
    pub fn rules_version(&self) -> String {
        let text = self.chat_rules.trim();
        if text.is_empty() {
            return String::new();
        }
        let hashed = match self.chat_admission.epoch {
            0 => crate::crypto::sha256_hex(text.as_bytes()),
            epoch => crate::crypto::sha256_hex(format!("{epoch}\n{text}").as_bytes()),
        };
        hashed[..16].to_owned()
    }

    /// The colours visitors see when they keep the streamer's look.
    #[must_use]
    pub fn resolved_palette(&self) -> Palette {
        self.palette.unwrap_or_else(|| {
            look::find_preset(&self.theme)
                .unwrap_or_else(|| look::default_preset())
                .palette
        })
    }

    /// Cleans owner input before it is stored.
    pub fn sanitize(&mut self) {
        self.site_name = short(&self.site_name, 60, "SyrnykCast");
        self.bot_name = short(&self.bot_name, 32, "Бот");
        self.tagline = short(&self.tagline, 160, "");
        self.stream_title = short(&self.stream_title, 140, "Трансляція");
        self.game_title = short(&self.game_title, 120, "");
        self.game_url = safe_link(&self.game_url);
        self.game_catalog_url = catalog_address(&self.game_catalog_url);
        self.directory.sanitize();
        self.own_look.sanitize();
        self.game_catalog_name = short(&self.game_catalog_name, 60, DEFAULT_GAME_CATALOG_NAME);
        self.next_stream_note = short(&self.next_stream_note, 280, "");
        self.channel_avatar = self
            .channel_avatar
            .take()
            .filter(|hash| is_content_hash(hash));
        self.channel_banner = self
            .channel_banner
            .take()
            .filter(|hash| is_content_hash(hash));
        self.panels = self
            .panels
            .iter()
            .take(MAX_PANELS)
            .map(|panel| ChannelPanel {
                id: panel.id.clone(),
                title: short(&panel.title, 80, "Про канал"),
                text: panel
                    .text
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(MAX_PANEL_CHARS)
                    .collect(),
                link_url: safe_link(&panel.link_url),
                link_title: short(&panel.link_title, 60, "Перейти"),
                wide: panel.wide,
                image: panel.image.clone().filter(|hash| is_content_hash(hash)),
                image_alt: short(&panel.image_alt, 160, ""),
            })
            .collect();
        name_panels(&mut self.panels);
        self.social_links = self
            .social_links
            .iter()
            .filter_map(|link| {
                let url = safe_link(&link.url);
                (!url.is_empty()).then(|| SocialLink {
                    title: short(&link.title, 40, "Посилання"),
                    url,
                })
            })
            .take(MAX_SOCIAL_LINKS)
            .collect();
        self.reconnect_minutes = self.reconnect_minutes.min(MAX_RECONNECT_MINUTES);
        self.slow_mode_seconds = self.slow_mode_seconds.min(3_600);
        self.chat_shield.sanitize();
        self.max_message_chars = self
            .max_message_chars
            .clamp(MIN_MESSAGE_CHARS, MAX_MESSAGE_CHARS);
        self.chat_keep_days = self
            .chat_keep_days
            .map(|days| days.min(crate::chat_keeping::MAX_DAYS));
        let ceiling = syrnyk_core::relay::MAX_RELAY_DELAY_S;
        self.relay.twitch_delay_s = self.relay.twitch_delay_s.min(ceiling);
        self.relay.youtube_delay_s = self.relay.youtube_delay_s.min(ceiling);
        self.follow_thanks.sanitize();
        self.chat_rules = self
            .chat_rules
            .trim()
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .take(MAX_RULES_CHARS)
            .collect();
        self.chat_admission.sanitize();
        if look::find_preset(&self.theme).is_none() {
            self.theme = look::DEFAULT_PRESET.into();
        }
        // Whatever is saved now was chosen with the current defaults in front of the streamer.
        self.look_defaults = LOOK_DEFAULTS;
        self.layout.clamp();
        self.custom_css = limited(&self.custom_css);
        self.design_gallery = clean_gallery(&self.design_gallery);
        self.embed_sites = clean_embed_sites(&self.embed_sites);
        self.custom_header_html = ammonia::clean(&limited(&self.custom_header_html));
        self.custom_footer_html = ammonia::clean(&limited(&self.custom_footer_html));
    }
}

/// Most sites the player may be shown on.
pub const MAX_EMBED_SITES: usize = 20;
/// Most designs in the streamer's gallery.
pub const MAX_GALLERY_DESIGNS: usize = 24;
/// Longest design code; a longer link is cut by messengers anyway.
pub const MAX_DESIGN_CODE: usize = 12_000;

/// One design in the streamer's gallery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryDesign {
    /// What viewers see on the button.
    pub name: String,
    /// The base64url code after «#design=»; the page reads and checks it as it does a link.
    pub code: String,
}

/// The sites as the browser compares them. They go into a header, so only what the URL parser wrote
/// itself is kept, never the text as typed.
fn clean_embed_sites(sites: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for site in sites.iter().map(|site| site.trim()) {
        if site == "*" {
            return vec!["*".into()];
        }
        let origin = url::Url::parse(site)
            .ok()
            .filter(|url| url.scheme() == "https" && url.host_str().is_some())
            .map(|url| url.origin().ascii_serialization());
        if let Some(origin) = origin
            && !kept.contains(&origin)
            && kept.len() < MAX_EMBED_SITES
        {
            kept.push(origin);
        }
    }
    kept
}

/// Keeps named designs whose code looks like a design link, without repeats. A whole pasted link
/// is cut down to its code.
fn clean_gallery(designs: &[GalleryDesign]) -> Vec<GalleryDesign> {
    let mut kept: Vec<GalleryDesign> = Vec::new();
    for design in designs.iter().filter_map(GalleryDesign::cleaned) {
        if !kept.iter().any(|other| other.code == design.code) && kept.len() < MAX_GALLERY_DESIGNS {
            kept.push(design);
        }
    }
    kept
}

impl GalleryDesign {
    /// The design with a trimmed name and a bare code, or `None` when either is unusable.
    #[must_use]
    pub fn cleaned(&self) -> Option<Self> {
        let code = self
            .code
            .trim()
            .rsplit_once("#design=")
            .map_or(self.code.trim(), |(_, code)| code)
            .trim_end_matches('=');
        let usable = !code.is_empty()
            && code.len() <= MAX_DESIGN_CODE
            && code
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        let name = short(&self.name, 60, "");
        (usable && !name.is_empty()).then(|| Self {
            name,
            code: code.to_owned(),
        })
    }
}

/// True for a lowercase SHA-256 in hexadecimal.
#[must_use]
pub fn is_content_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn short(value: &str, limit: usize, fallback: &str) -> String {
    let cleaned: String = value
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

fn limited(value: &str) -> String {
    let mut end = value.len().min(MAX_CUSTOM_BYTES);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_owned()
}

/// Normalises the catalog address: public HTTPS, ending in a slash. Anything else turns it off.
fn catalog_address(value: &str) -> String {
    let Ok(mut url) = url::Url::parse(value.trim()) else {
        return String::new();
    };
    if crate::netguard::check_public_url(&url).is_err() {
        return String::new();
    }
    url.set_query(None);
    url.set_fragment(None);
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    url.into()
}

/// Keeps only absolute http(s) links.
#[must_use]
pub fn safe_link(value: &str) -> String {
    url::Url::parse(value.trim())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .map(String::from)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_site_stays_out_of_the_public_list_until_its_owner_joins() {
        assert!(!SiteSettings::default().directory.enabled);
    }

    #[test]
    fn the_player_is_shown_only_on_whole_https_sites() {
        let sites = |typed: &[&str]| {
            clean_embed_sites(&typed.iter().map(|&site| site.into()).collect::<Vec<_>>())
        };
        assert_eq!(
            sites(&[
                " https://Example.ua/blog?a=1 ",
                "https://example.ua",
                "https://example.ua:8443",
                "http://example.ua",
                "example.ua",
                "https://example.ua; script-src *",
                "javascript:alert(1)",
                "",
            ]),
            ["https://example.ua", "https://example.ua:8443"]
        );
        assert_eq!(sites(&["https://example.ua", "*"]), ["*"]);
        assert_eq!(sites(&[]), Vec::<String>::new());
        let many: Vec<String> = (0..50).map(|n| format!("https://{n}.example.ua")).collect();
        assert_eq!(clean_embed_sites(&many).len(), MAX_EMBED_SITES);
    }

    #[test]
    fn the_design_gallery_keeps_only_named_design_codes() {
        let design = |name: &str, code: &str| GalleryDesign {
            name: name.into(),
            code: code.into(),
        };
        let kept = clean_gallery(&[
            design(" Нічна ", "https://stream.example.ua/#design=eyJhIjoxfQ"),
            design("Повтор", "eyJhIjoxfQ=="),
            design("", "eyJiIjoyfQ"),
            design("Скрипт", "<script>"),
            design("Порожній", " "),
        ]);
        assert_eq!(kept, [design("Нічна", "eyJhIjoxfQ")]);
        let many: Vec<_> = (0..40).map(|n| design("Д", &format!("code{n}"))).collect();
        assert_eq!(clean_gallery(&many).len(), MAX_GALLERY_DESIGNS);
    }

    #[test]
    fn scripts_are_removed_from_custom_html() {
        let mut settings = SiteSettings {
            custom_header_html: "<b onclick=alert(1)>ok</b><script>alert(1)</script>".into(),
            ..SiteSettings::default()
        };
        settings.sanitize();
        assert!(!settings.custom_header_html.contains("script"));
        assert!(!settings.custom_header_html.contains("onclick"));
        assert!(settings.custom_header_html.contains("<b>ok</b>"));
    }

    #[test]
    fn the_catalog_address_must_be_public_https() {
        for (entered, kept) in [
            ("https://games.example.ua", "https://games.example.ua/"),
            (
                " https://games.example.ua/ua?x=1#y ",
                "https://games.example.ua/ua/",
            ),
            ("http://games.example.ua/", ""),
            ("https://127.0.0.1/", ""),
            ("", ""),
        ] {
            assert_eq!(catalog_address(entered), kept, "{entered}");
        }
    }

    #[test]
    fn only_web_links_are_kept() {
        assert_eq!(safe_link("javascript:alert(1)"), "");
        assert_eq!(
            safe_link("https://store.steampowered.com/app/6900/"),
            "https://store.steampowered.com/app/6900/"
        );
    }

    #[test]
    fn empty_names_fall_back_to_defaults() {
        let mut settings = SiteSettings {
            bot_name: "  ".into(),
            theme: "../../x".into(),
            ..SiteSettings::default()
        };
        settings.sanitize();
        assert_eq!(settings.bot_name, "Бот");
        assert_eq!(settings.theme, look::DEFAULT_PRESET);
    }

    #[test]
    fn a_site_that_never_chose_a_look_takes_the_new_default_once() {
        // Written before В-780: no look_defaults, the old default theme, no own colours.
        let mut never_chose: SiteSettings =
            serde_json::from_str(r#"{"site_name":"Канал","theme":"siryi"}"#).unwrap();
        assert_eq!(never_chose.look_defaults, 0);
        never_chose.adopt_new_defaults();
        never_chose.sanitize();
        assert_eq!(never_chose.theme, look::DEFAULT_PRESET);
        assert_eq!(never_chose.look_defaults, LOOK_DEFAULTS);

        // Another theme, or the old default with own colours, was a choice: kept.
        for stored in [
            r#"{"theme":"syrnyk"}"#,
            r##"{"theme":"siryi","palette":{"light":false,"bg":"#101010","panel":"#181818","raised":"#222222","line":"#333333","text":"#ffffff","muted":"#bbbbbb","accent":"#ffcc00","danger":"#ff7777","ok":"#66dd99","live":"#cc0000"}}"##,
        ] {
            let mut chose: SiteSettings = serde_json::from_str(stored).unwrap();
            let before = chose.theme.clone();
            chose.adopt_new_defaults();
            assert_eq!(chose.theme, before, "{stored}");
        }

        // Saved after В-780: «Сіра» picked on purpose stays «Сіра» on the next start.
        let mut picked = SiteSettings {
            theme: look::PREVIOUS_DEFAULT_PRESET.into(),
            ..SiteSettings::default()
        };
        picked.sanitize();
        let mut read_back: SiteSettings =
            serde_json::from_str(&serde_json::to_string(&picked).unwrap()).unwrap();
        read_back.adopt_new_defaults();
        assert_eq!(read_back.theme, look::PREVIOUS_DEFAULT_PRESET);
    }

    #[test]
    fn every_panel_gets_an_id_of_its_own_and_keeps_it() {
        let panel = |id: &str| ChannelPanel {
            id: id.into(),
            title: String::new(),
            text: String::new(),
            link_url: String::new(),
            link_title: String::new(),
            wide: false,
            image: None,
            image_alt: String::new(),
        };
        let ids = |panels: &[ChannelPanel]| {
            panels
                .iter()
                .map(|panel| panel.id.clone())
                .collect::<Vec<_>>()
        };
        let mut old = SiteSettings {
            panels: vec![panel(""), panel(""), panel("")],
            ..SiteSettings::default()
        };
        old.sanitize();
        assert_eq!(ids(&old.panels), ["p1", "p2", "p3"]);
        old.panels.swap(0, 2);
        old.sanitize();
        assert_eq!(ids(&old.panels), ["p3", "p2", "p1"], "the order may change");
        let mut odd = vec![
            panel("p1"),
            panel("p1"),
            panel("<b>"),
            panel(&"a".repeat(17)),
        ];
        name_panels(&mut odd);
        assert_eq!(ids(&odd), ["p1", "p2", "p3", "p4"]);
    }
}
