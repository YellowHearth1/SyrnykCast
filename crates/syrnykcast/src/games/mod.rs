//! The current game: finding it, warning about it and keeping its summary fresh.
//!
//! The game catalog stays on its own site. The server asks it about one game at a time and keeps
//! only a short summary of the current one, so the warning under the player works at once. The full
//! page of the game is loaded by the viewer's browser straight from the catalog when someone opens
//! it, which costs this computer neither storage nor upload bandwidth.

pub mod card;
pub mod catalog;
pub mod html;
pub mod itch;

use crate::app::{App, AppError, ServerEvent};
use crate::netguard::{self, GuardError};
use crate::settings::is_content_hash;
use card::{
    GameCard, GameSource, MAX_DESCRIPTION_CHARS, MAX_TITLE_CHARS, Tone, card_link, limited,
};
use catalog::{
    API_PATH, Entry, FindRow, GamesFile, Meta, Rules, SearchHit, is_catalog_id, name_key,
};
use itch::ItchAddress;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};
use syrnyk_bridge::now_ms;
use thiserror::Error;
use url::Url;

/// How long the catalog's description and rules are used before asking again.
const CATALOG_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// How long a search file is reused while the streamer keeps typing.
const FIND_TTL: Duration = Duration::from_secs(60 * 60);
/// Search files kept in memory at once.
const MAX_FIND_FILES: usize = 16;
/// Pause after a failed request, so an outage does not turn into a stream of requests.
const CATALOG_RETRY: Duration = Duration::from_secs(60);
/// Age after which the summary of the current game is read again.
const REFRESH_AFTER_MS: i64 = 12 * 60 * 60 * 1000;
/// How often the current game is looked at.
const REFRESH_TICK: Duration = Duration::from_secs(60 * 60);
/// Size limit of one catalog file.
const MAX_PART_BYTES: usize = 4 * 1024 * 1024;
/// Size limit of a cover.
const MAX_COVER_BYTES: usize = 4 * 1024 * 1024;
/// Size limit of `data.json` on itch.io.
const MAX_ITCH_DATA_BYTES: usize = 256 * 1024;
/// Size limit of a game page on itch.io.
const MAX_ITCH_PAGE_BYTES: usize = 2 * 1024 * 1024;
/// Search answers returned at once.
const MAX_SEARCH_HITS: usize = 12;
/// Author names looked up for one game.
const MAX_CHECKED_AUTHORS: usize = 5;
/// Key of the stored game in the settings table.
const SETTING_KEY: &str = "current_game";
const JSON_TYPE: &str = "application/json";
/// Status of a game the streamer described personally.
const MANUAL_STATUS: &str = "Додано стримером";
/// Title of a game the catalog knows only by its Steam number.
const UNNAMED_STEAM_GAME: &str = "Гра зі Steam";

/// A game could not be set.
#[derive(Debug, Error)]
pub enum GameError {
    /// No catalog address is configured.
    #[error("Каталог ігор вимкнено в налаштуваннях.")]
    CatalogOff,
    /// The catalog cannot be read now.
    #[error("Каталог ігор зараз недоступний. Спробуйте трохи пізніше.")]
    CatalogUnavailable,
    /// The identifier is unknown.
    #[error("У каталозі немає такої гри.")]
    NotFound,
    /// The link cannot be used.
    #[error("Посилання на гру неправильне.")]
    BadLink,
    /// The page on itch.io cannot be read.
    #[error("Не вдалося прочитати сторінку гри на itch.io.")]
    ItchUnavailable,
    /// Neither a title nor a usable link was given.
    #[error("Вкажіть назву гри.")]
    TitleNeeded,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// What the streamer's form sends.
#[derive(Debug, Clone, Default)]
pub struct GameInput {
    /// Title or pasted link.
    pub title: String,
    /// Link.
    pub link: String,
    /// New description; `None` keeps the current one.
    pub description: Option<String>,
    /// New cover, content hash; `None` keeps the current one.
    pub cover: Option<String>,
    /// Game picked from the catalog's search results.
    pub catalog_id: Option<String>,
}

/// The input a card was built from, kept so the card can be rebuilt later.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameOrigin {
    /// Title or pasted link.
    pub title: String,
    /// Link.
    pub link: String,
    /// Own description.
    pub description: String,
    /// Uploaded cover, content hash.
    pub cover: Option<String>,
    /// Game picked from the catalog.
    pub catalog_id: Option<String>,
}

/// The current game with the input that produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredGame {
    /// Streamer's input.
    pub origin: GameOrigin,
    /// What viewers see.
    pub card: GameCard,
}

impl StoredGame {
    /// Link shown with the status. A game not to be bought gets none.
    #[must_use]
    pub fn public_link(&self) -> String {
        if self
            .card
            .alert
            .as_ref()
            .is_some_and(|alert| alert.kind.hides_stores())
        {
            return String::new();
        }
        card::safe_card_link(&self.origin.link).unwrap_or_default()
    }
}

/// What a form submission means for the current game.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Clear,
    Keep,
    Build(GameOrigin),
}

fn plan_change(input: GameInput, current: Option<&StoredGame>) -> Change {
    let title = input.title.trim().to_owned();
    let link = input.link.trim().to_owned();
    if title.is_empty() && link.is_empty() && input.catalog_id.is_none() {
        return Change::Clear;
    }
    let chosen = GameOrigin {
        title: title.clone(),
        link: link.clone(),
        description: input.description.clone().unwrap_or_default(),
        cover: input.cover.clone(),
        catalog_id: input.catalog_id.clone(),
    };
    let Some(current) = current else {
        return Change::Build(chosen);
    };
    if let Some(id) = &input.catalog_id {
        let same = current.card.source == GameSource::Catalog && current.card.key == *id;
        return if same {
            Change::Keep
        } else {
            Change::Build(chosen)
        };
    }
    // The studio sends back what it was shown, which is not a new choice.
    if title != current.card.title || link != current.public_link() {
        return Change::Build(chosen);
    }
    let description = input
        .description
        .unwrap_or_else(|| current.origin.description.clone());
    let cover = input.cover.or_else(|| current.origin.cover.clone());
    if description == current.origin.description && cover == current.origin.cover {
        return Change::Keep;
    }
    Change::Build(GameOrigin {
        description,
        cover,
        ..current.origin.clone()
    })
}

/// Small pieces of the catalog kept for a while. Nothing here is written to disk.
#[derive(Default)]
struct CatalogCache {
    address: String,
    meta: Option<(Instant, Arc<Meta>)>,
    rules: Option<(Instant, Arc<Rules>)>,
    find: HashMap<u32, (Instant, Arc<Vec<FindRow>>)>,
    failed_at: Option<Instant>,
}

/// Game data shared by the whole server.
#[derive(Default)]
pub struct GameState {
    current: RwLock<Option<Arc<StoredGame>>>,
    cache: tokio::sync::Mutex<CatalogCache>,
}

impl GameState {
    /// The current game.
    #[must_use]
    pub fn current(&self) -> Option<Arc<StoredGame>> {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn replace(&self, game: Option<Arc<StoredGame>>) {
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = game;
    }
}

/// A link understood by the program.
#[derive(Debug, PartialEq, Eq)]
enum GameLinkKind {
    Catalog(String),
    Steam(u64),
    Itch(ItchAddress),
    Other,
}

fn classify_link(link: &Url, catalog_address: &str) -> GameLinkKind {
    if let Some(address) = ItchAddress::parse(link) {
        return GameLinkKind::Itch(address);
    }
    if link.host_str() == Some("store.steampowered.com") {
        let mut parts = link.path_segments().into_iter().flatten();
        if parts.next() == Some("app")
            && let Some(app) = parts.next().and_then(|value| value.parse().ok())
        {
            return GameLinkKind::Steam(app);
        }
    }
    let same_site = !catalog_address.is_empty()
        && Url::parse(catalog_address)
            .ok()
            .is_some_and(|base| base.host_str() == link.host_str());
    if same_site {
        let from_fragment = link.fragment().and_then(|part| part.strip_prefix("g-"));
        let segments: Vec<&str> = link.path_segments().into_iter().flatten().collect();
        let from_path = match segments.as_slice() {
            // The catalog may live below the root of its site.
            [.., "ua", "g", id] => Some(id.strip_suffix(".html").unwrap_or(id)),
            _ => None,
        };
        if let Some(id) = from_fragment.or(from_path).filter(|id| is_catalog_id(id)) {
            return GameLinkKind::Catalog(id.to_owned());
        }
    }
    GameLinkKind::Other
}

fn looks_like_link(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

/// Downloads through the guarded client. Tests that imitate the catalog locally skip the guard.
async fn download(app: &App, url: &Url, accept: &str, limit: usize) -> Result<Vec<u8>, GuardError> {
    if !app.endpoints.allow_local_instances {
        return app.guarded.fetch(url, accept, limit).await;
    }
    let response = app
        .http
        .get(url.clone())
        .header(reqwest::header::ACCEPT, accept)
        .send()
        .await
        .map_err(|_| GuardError::Network)?;
    netguard::read_limited(response, limit).await
}

fn catalog_address(app: &App) -> String {
    app.endpoints
        .game_catalog
        .clone()
        .unwrap_or_else(|| app.site().game_catalog_url.clone())
}

fn catalog_base(app: &App) -> Result<Url, GameError> {
    let address = catalog_address(app);
    if address.is_empty() {
        return Err(GameError::CatalogOff);
    }
    Url::parse(&address).map_err(|_| GameError::CatalogOff)
}

/// The origin allowed to appear in a frame on the viewer's page, when a catalog is configured.
#[must_use]
pub fn catalog_origin(app: &App) -> Option<String> {
    catalog_base(app)
        .ok()
        .map(|base| base.origin().ascii_serialization())
}

/// Address of the catalog's list of games.
#[must_use]
pub fn catalog_page(app: &App) -> Option<String> {
    catalog_base(app).ok()?.join("ua").ok().map(String::from)
}

async fn read_part<T: DeserializeOwned + Send + 'static>(
    app: &App,
    name: &str,
) -> Result<T, GameError> {
    let url = catalog_base(app)?
        .join(API_PATH)
        .and_then(|folder| folder.join(name))
        .map_err(|_| GameError::CatalogUnavailable)?;
    let bytes = download(app, &url, JSON_TYPE, MAX_PART_BYTES)
        .await
        .map_err(|error| {
            tracing::warn!(%error, file = name, "game catalog file was not read");
            GameError::CatalogUnavailable
        })?;
    tokio::task::spawn_blocking(move || serde_json::from_slice(&bytes))
        .await
        .map_err(|_| GameError::CatalogUnavailable)?
        .map_err(|error| {
            tracing::warn!(%error, file = name, "game catalog file is not readable");
            GameError::CatalogUnavailable
        })
}

/// Gives the cache of the configured catalog, emptied when the address has changed.
async fn catalog_cache(app: &App) -> Result<tokio::sync::MutexGuard<'_, CatalogCache>, GameError> {
    let address = catalog_base(app)?.to_string();
    let mut cache = app.games.cache.lock().await;
    if cache.address != address {
        *cache = CatalogCache {
            address,
            ..CatalogCache::default()
        };
    }
    Ok(cache)
}

fn is_fresh<T>(entry: Option<&(Instant, T)>, ttl: Duration) -> bool {
    entry.is_some_and(|(at, _)| at.elapsed() < ttl)
}

/// The catalog's description. An older copy serves while the site is unreachable.
async fn catalog_meta(app: &App) -> Result<Arc<Meta>, GameError> {
    let mut cache = catalog_cache(app).await?;
    let resting = cache
        .failed_at
        .is_some_and(|at| at.elapsed() < CATALOG_RETRY);
    if !is_fresh(cache.meta.as_ref(), CATALOG_TTL) && !resting {
        match read_part::<Meta>(app, "meta.json").await {
            Ok(meta) if meta.is_supported() => {
                cache.meta = Some((Instant::now(), Arc::new(meta)));
                cache.failed_at = None;
            }
            Ok(_) | Err(_) => cache.failed_at = Some(Instant::now()),
        }
    }
    cache
        .meta
        .as_ref()
        .map(|(_, meta)| Arc::clone(meta))
        .ok_or(GameError::CatalogUnavailable)
}

async fn catalog_rules(app: &App) -> Result<Arc<Rules>, GameError> {
    let mut cache = catalog_cache(app).await?;
    let resting = cache
        .failed_at
        .is_some_and(|at| at.elapsed() < CATALOG_RETRY);
    if !is_fresh(cache.rules.as_ref(), CATALOG_TTL) && !resting {
        match read_part::<Rules>(app, "rules.json").await {
            Ok(rules) => cache.rules = Some((Instant::now(), Arc::new(rules))),
            Err(_) => cache.failed_at = Some(Instant::now()),
        }
    }
    cache
        .rules
        .as_ref()
        .map(|(_, rules)| Arc::clone(rules))
        .ok_or(GameError::CatalogUnavailable)
}

async fn find_rows(app: &App, shard: u32) -> Result<Arc<Vec<FindRow>>, GameError> {
    let mut cache = catalog_cache(app).await?;
    if let Some((at, rows)) = cache.find.get(&shard)
        && at.elapsed() < FIND_TTL
    {
        return Ok(Arc::clone(rows));
    }
    let rows: Vec<Vec<Value>> = read_part(app, &format!("find/{shard}.json")).await?;
    let rows = Arc::new(catalog::parse_find_rows(rows));
    if cache.find.len() >= MAX_FIND_FILES {
        cache.find.clear();
    }
    cache
        .find
        .insert(shard, (Instant::now(), Arc::clone(&rows)));
    Ok(rows)
}

/// Rows of the search file for a query or title, if it has a word long enough.
async fn rows_for(app: &App, key: &str) -> Result<Option<Arc<Vec<FindRow>>>, GameError> {
    let meta = catalog_meta(app).await?;
    match catalog::find_shard(key, &meta) {
        Some(shard) => find_rows(app, shard).await.map(Some),
        None => Ok(None),
    }
}

/// Finds games for the streamer.
///
/// # Errors
/// Fails when the catalog is off or unreachable.
pub async fn search(app: &App, query: &str) -> Result<Vec<SearchHit>, GameError> {
    let Some(rows) = rows_for(app, &name_key(query)).await? else {
        return Ok(Vec::new());
    };
    Ok(catalog::search_rows(&rows, query, MAX_SEARCH_HITS))
}

/// One game of the catalog, read from the small file that holds it.
async fn catalog_entry(app: &App, id: &str) -> Result<Option<Entry>, GameError> {
    let meta = catalog_meta(app).await?;
    let shard = catalog::shard_of(id, meta.parts.games);
    let mut games: GamesFile = read_part(app, &format!("g/{shard}.json")).await?;
    Ok(games.remove(id))
}

/// The summary of one catalog game.
async fn catalog_card(app: &App, id: &str, fallback: &str) -> Result<Option<GameCard>, GameError> {
    let base = catalog_base(app)?;
    let provider = app.site().game_catalog_name.clone();
    Ok(catalog_entry(app, id)
        .await?
        .map(|entry| entry.card(&base, &provider, fallback, now_ms())))
}

/// True when any of the names is on the catalog's list of hostile companies.
async fn is_listed_company(app: &App, names: &[String]) -> Result<bool, GameError> {
    let meta = catalog_meta(app).await?;
    for name in names.iter().take(MAX_CHECKED_AUTHORS) {
        let shard = catalog::shard_of(name, meta.parts.names);
        let listed: Vec<String> = read_part(app, &format!("names/{shard}.json")).await?;
        if listed.contains(name) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Stores a cover locally, because the page may load pictures only from this server.
async fn import_cover(app: &App, url: &Url) -> Option<String> {
    let bytes = download(app, url, "image/*", MAX_COVER_BYTES)
        .await
        .map_err(|error| tracing::warn!(%error, "game cover download failed"))
        .ok()?;
    crate::http::store_game_cover(app, bytes)
        .await
        .map_err(|_| tracing::warn!("game cover was refused"))
        .ok()
}

/// The cover this game already has, so the same picture is not downloaded again.
fn known_cover(previous: Option<&GameCard>, key: &str) -> Option<String> {
    previous
        .filter(|card| card.key == key)
        .and_then(|card| card.cover.clone())
}

async fn itch_card(
    app: &App,
    address: &ItchAddress,
    previous: Option<&GameCard>,
) -> Result<(GameCard, Vec<String>), GameError> {
    let data_url = address.data().ok_or(GameError::BadLink)?;
    let data = download(app, &data_url, JSON_TYPE, MAX_ITCH_DATA_BYTES)
        .await
        .map_err(|_| GameError::ItchUnavailable)?;
    // The description is optional: a card without it is still useful.
    let mut page = None;
    if let Some(url) = address.page() {
        match download(app, &url, "text/html", MAX_ITCH_PAGE_BYTES).await {
            Ok(bytes) => page = Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) => tracing::warn!(%error, "itch.io page was not read"),
        }
    }
    let game = itch::read_game(address, &data, page.as_deref(), now_ms())
        .map_err(|_| GameError::ItchUnavailable)?;
    let mut card = game.card;
    card.cover = known_cover(previous, &card.key);
    if card.cover.is_none()
        && let Some(url) = &game.cover
    {
        card.cover = import_cover(app, url).await;
    }
    Ok((card, game.authors))
}

/// Checks a game the catalog does not list by the catalog's rules. Returns false when the catalog
/// could not be asked, so the card can say so.
async fn apply_rules(
    app: &App,
    card: &mut GameCard,
    steam: Option<u64>,
    authors: &[String],
) -> Result<bool, GameError> {
    let rules = match catalog_rules(app).await {
        Ok(rules) => rules,
        Err(GameError::CatalogOff) => return Ok(true),
        Err(GameError::CatalogUnavailable) => return Ok(false),
        Err(error) => return Err(error),
    };
    let provider = app.site().game_catalog_name.clone();
    if let Some(alert) = rules.verdict(&card.title, steam, authors, &provider) {
        card.set_alert(alert);
        return Ok(true);
    }
    match is_listed_company(app, &rules.names_to_check(authors)).await {
        Ok(true) => card.set_alert(catalog::same_name_alert()),
        Ok(false) => {}
        Err(GameError::CatalogUnavailable) => return Ok(false),
        Err(error) => return Err(error),
    }
    Ok(true)
}

fn manual_card(title: &str, origin: &GameOrigin, link: Option<&Url>) -> GameCard {
    let key = format!("manual:{}", name_key(title));
    let mut card = GameCard::new(key, GameSource::Manual, title, now_ms());
    MANUAL_STATUS.clone_into(&mut card.status);
    card.tone = Tone::Neutral;
    card.description = limited(&origin.description, MAX_DESCRIPTION_CHARS);
    card.cover = origin.cover.clone().filter(|hash| is_content_hash(hash));
    if let Some(link) = link.and_then(|url| card_link("Сторінка гри", url.as_str())) {
        card.page_url.clone_from(&link.url);
        card.stores.push(link);
    }
    card
}

/// A catalog failure that a typed title can survive; anything else stops the change.
fn survive_catalog(error: GameError, catalog_down: &mut bool) -> Result<(), GameError> {
    match error {
        GameError::CatalogOff => Ok(()),
        GameError::CatalogUnavailable => {
            *catalog_down = true;
            Ok(())
        }
        other => Err(other),
    }
}

/// Finds the catalog game with exactly this title.
async fn game_titled(app: &App, title: &str) -> Result<Option<String>, GameError> {
    let key = name_key(title);
    let Some(rows) = rows_for(app, &key).await? else {
        return Ok(None);
    };
    Ok(catalog::exact_title(&rows, &key).map(str::to_owned))
}

/// Turns the streamer's input into a card.
///
/// # Errors
/// Fails with a message for the streamer when the input cannot be used.
pub async fn resolve(
    app: &App,
    origin: &GameOrigin,
    previous: Option<&GameCard>,
) -> Result<GameCard, GameError> {
    let entered = origin.title.trim();
    let (title, link_text) = if origin.link.trim().is_empty() && looks_like_link(entered) {
        (String::new(), entered)
    } else {
        (limited(entered, MAX_TITLE_CHARS), origin.link.trim())
    };
    let link = if link_text.is_empty() {
        None
    } else {
        Some(Url::parse(link_text).map_err(|_| GameError::BadLink)?)
    };
    let kind = link.as_ref().map_or(GameLinkKind::Other, |url| {
        classify_link(url, &catalog_address(app))
    });
    let shown_title = if title.is_empty() {
        UNNAMED_STEAM_GAME
    } else {
        &title
    };
    if let Some(id) = &origin.catalog_id {
        return catalog_card(app, id, shown_title)
            .await?
            .ok_or(GameError::NotFound);
    }
    let mut catalog_down = false;
    let linked_id = match &kind {
        GameLinkKind::Catalog(id) => Some(id.clone()),
        GameLinkKind::Steam(app_id) => Some(format!("s{app_id}")),
        GameLinkKind::Itch(_) | GameLinkKind::Other => None,
    };
    if let Some(id) = &linked_id {
        match catalog_card(app, id, shown_title).await {
            Ok(Some(card)) => return Ok(card),
            Ok(None) => {}
            Err(error) => survive_catalog(error, &mut catalog_down)?,
        }
    }
    if let GameLinkKind::Itch(address) = &kind {
        let (mut card, authors) = itch_card(app, address, previous).await?;
        card.unchecked = !apply_rules(app, &mut card, None, &authors).await?;
        return Ok(card);
    }
    if !title.is_empty() {
        match game_titled(app, &title).await {
            Ok(Some(id)) => match catalog_card(app, &id, &title).await {
                Ok(Some(card)) => return Ok(card),
                Ok(None) => {}
                Err(error) => survive_catalog(error, &mut catalog_down)?,
            },
            Ok(None) => {}
            Err(error) => survive_catalog(error, &mut catalog_down)?,
        }
    }
    if title.is_empty() {
        return Err(match (&kind, catalog_down) {
            (GameLinkKind::Catalog(_), true) => GameError::CatalogUnavailable,
            (GameLinkKind::Catalog(_), false) if catalog_base(app).is_ok() => GameError::NotFound,
            (GameLinkKind::Catalog(_), false) => GameError::CatalogOff,
            _ => GameError::TitleNeeded,
        });
    }
    let steam = match kind {
        GameLinkKind::Steam(app_id) => Some(app_id),
        _ => None,
    };
    let mut card = manual_card(&title, origin, link.as_ref());
    let checked = apply_rules(app, &mut card, steam, &[]).await?;
    card.unchecked = catalog_down || !checked;
    Ok(card)
}

async fn store_current(app: &App, game: Option<Arc<StoredGame>>) -> Result<(), AppError> {
    app.save_setting(SETTING_KEY, &game.as_deref()).await?;
    app.games.replace(game);
    Ok(())
}

/// Applies the streamer's input and returns the game now shown.
///
/// # Errors
/// Fails with a message for the streamer, leaving the current game in place.
pub async fn change(app: &App, input: GameInput) -> Result<Option<Arc<StoredGame>>, GameError> {
    let current = app.games.current();
    let origin = match plan_change(input, current.as_deref()) {
        Change::Clear => {
            store_current(app, None).await?;
            return Ok(None);
        }
        Change::Keep => return Ok(current),
        Change::Build(origin) => origin,
    };
    let previous = current.as_ref().map(|game| &game.card);
    let card = resolve(app, &origin, previous).await?;
    let game = Arc::new(StoredGame { origin, card });
    store_current(app, Some(Arc::clone(&game))).await?;
    Ok(Some(game))
}

/// Title and link the public status shows for a game.
#[must_use]
pub fn public_fields(game: Option<&StoredGame>) -> (String, String) {
    game.map_or_else(Default::default, |game| {
        (game.card.title.clone(), game.public_link())
    })
}

/// Loads the stored game when the server starts. A card from an older version is simply rebuilt.
///
/// # Errors
/// Fails on database errors.
pub async fn load_stored(app: &App) -> Result<(), AppError> {
    let stored = match app.load_setting::<Option<StoredGame>>(SETTING_KEY).await {
        Ok(stored) => stored.flatten(),
        Err(AppError::Data(error)) => {
            tracing::warn!(%error, "the stored game card is not readable");
            None
        }
        Err(error) => return Err(error),
    };
    app.games.replace(stored.map(Arc::new));
    Ok(())
}

async fn publish_game(app: &App, game: &StoredGame) -> Result<(), AppError> {
    let (title, link) = public_fields(Some(game));
    let mut settings = (*app.site()).clone();
    settings.game_title = title;
    settings.game_url = link;
    settings.sanitize();
    app.save_setting("site", &settings).await?;
    *app.settings.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(settings);
    crate::chapters::note_game(app, false).await;
    app.publish(ServerEvent::Status {
        status: crate::lifecycle::public_status(app),
    });
    Ok(())
}

fn same_content(left: &GameCard, right: &GameCard) -> bool {
    let mut right = right.clone();
    right.updated_at_ms = left.updated_at_ms;
    *left == right
}

async fn refresh_once(app: &App) -> Result<(), GameError> {
    let Some(current) = app.games.current() else {
        // A title saved before cards existed gets one on the first run.
        let site = app.site();
        if site.game_title.is_empty() {
            return Ok(());
        }
        let input = GameInput {
            title: site.game_title.clone(),
            link: site.game_url.clone(),
            ..GameInput::default()
        };
        if let Some(game) = change(app, input).await? {
            publish_game(app, &game).await?;
        }
        return Ok(());
    };
    let age = now_ms().saturating_sub(current.card.updated_at_ms);
    if !current.card.unchecked && age < REFRESH_AFTER_MS {
        return Ok(());
    }
    let card = resolve(app, &current.origin, Some(&current.card)).await?;
    let changed = !same_content(&card, &current.card);
    let game = Arc::new(StoredGame {
        origin: current.origin.clone(),
        card,
    });
    store_current(app, Some(Arc::clone(&game))).await?;
    if changed {
        publish_game(app, &game).await?;
    }
    Ok(())
}

/// Keeps the card of the current game up to date, so a new warning reaches viewers by itself.
pub async fn run_refresh(app: Arc<App>) {
    let mut tick = tokio::time::interval(REFRESH_TICK);
    loop {
        tick.tick().await;
        if let Err(error) = refresh_once(&app).await {
            tracing::warn!(%error, "game card was not refreshed");
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::card::{AlertKind, GameAlert};
    use super::*;

    const BASE: &str = "https://catalog.example/";

    fn kind(link: &str) -> GameLinkKind {
        classify_link(&Url::parse(link).unwrap(), BASE)
    }

    fn stored(title: &str, link: &str) -> StoredGame {
        StoredGame {
            origin: GameOrigin {
                title: title.to_lowercase(),
                link: link.into(),
                description: "Опис".into(),
                ..GameOrigin::default()
            },
            card: GameCard::new("manual:x".into(), GameSource::Manual, title, 1),
        }
    }

    #[test]
    fn catalog_links_are_recognised_in_every_form() {
        for link in [
            "https://catalog.example/ua/g/s275850",
            "https://catalog.example/ua/g/s275850.html",
            "https://catalog.example/ua#g-s275850",
            "https://catalog.example/streams#g-s275850",
        ] {
            assert_eq!(
                kind(link),
                GameLinkKind::Catalog("s275850".into()),
                "{link}"
            );
        }
    }

    #[test]
    fn other_links_are_told_apart() {
        assert_eq!(
            kind("https://store.steampowered.com/app/6900/Hitman/"),
            GameLinkKind::Steam(6900)
        );
        assert!(matches!(
            kind("https://olena.itch.io/zoria"),
            GameLinkKind::Itch(_)
        ));
        assert_eq!(kind("https://other.example/ua/g/s1"), GameLinkKind::Other);
        assert_eq!(
            kind("https://catalog.example/ua/g/BAD%2fID"),
            GameLinkKind::Other
        );
    }

    #[test]
    fn no_catalog_means_no_catalog_links() {
        let link = Url::parse("https://catalog.example/ua/g/s1").unwrap();
        assert_eq!(classify_link(&link, ""), GameLinkKind::Other);
    }

    #[test]
    fn a_game_not_to_buy_has_no_public_link() {
        let mut game = stored("Гра", "https://store.steampowered.com/app/1/");
        assert_eq!(game.public_link(), "https://store.steampowered.com/app/1/");
        game.card.set_alert(GameAlert {
            kind: AlertKind::NotRecommended,
            label: "Не раджу".into(),
            text: "Чому".into(),
            source: String::new(),
            source_url: String::new(),
        });
        assert_eq!(game.public_link(), "");
        assert_eq!(public_fields(Some(&game)).0, "Гра");
        assert_eq!(public_fields(None), (String::new(), String::new()));
    }

    #[test]
    fn manual_cards_refuse_foreign_cover_values() {
        let origin = GameOrigin {
            cover: Some("../../etc/passwd".into()),
            description: "Мій опис".into(),
            ..GameOrigin::default()
        };
        let card = manual_card("Моя гра", &origin, None);
        assert_eq!(card.cover, None);
        assert_eq!(card.source, GameSource::Manual);
        assert_eq!(card.status, MANUAL_STATUS);
        assert_eq!(card.key, "manual:моя гра");
        assert_eq!(card.description, "Мій опис");
    }

    #[test]
    fn the_form_sent_back_unchanged_keeps_the_game() {
        let game = stored("Гра", "https://example.org/a");
        let same = GameInput {
            title: " Гра ".into(),
            link: "https://example.org/a".into(),
            ..GameInput::default()
        };
        assert_eq!(plan_change(same, Some(&game)), Change::Keep);
    }

    #[test]
    fn a_new_description_rebuilds_the_same_game() {
        let game = stored("Гра", "https://example.org/a");
        let input = GameInput {
            title: "Гра".into(),
            link: "https://example.org/a".into(),
            description: Some("Новий опис".into()),
            ..GameInput::default()
        };
        let Change::Build(origin) = plan_change(input, Some(&game)) else {
            panic!("the game must be rebuilt");
        };
        assert_eq!(origin.title, game.origin.title);
        assert_eq!(origin.description, "Новий опис");
    }

    #[test]
    fn empty_input_clears_and_new_titles_start_over() {
        let game = stored("Гра", "");
        assert_eq!(
            plan_change(GameInput::default(), Some(&game)),
            Change::Clear
        );
        let other = GameInput {
            title: "Інша гра".into(),
            ..GameInput::default()
        };
        let Change::Build(origin) = plan_change(other, Some(&game)) else {
            panic!("a new title is a new game");
        };
        assert_eq!(origin.description, "", "the old description must not stick");
    }

    #[test]
    fn choosing_the_current_catalog_game_changes_nothing() {
        let mut game = stored("Гра", "");
        game.card.source = GameSource::Catalog;
        game.card.key = "s1".into();
        let pick = |id: &str| GameInput {
            catalog_id: Some(id.into()),
            ..GameInput::default()
        };
        assert_eq!(plan_change(pick("s1"), Some(&game)), Change::Keep);
        assert!(matches!(
            plan_change(pick("s2"), Some(&game)),
            Change::Build(_)
        ));
    }
}
