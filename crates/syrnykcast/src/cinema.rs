//! «Кінозал» (requirements В-414, В-416…В-418, В-440, В-441): viewers
//! find a film or a full-length anime in open databases and order it for a stream; the streamer
//! plans, marks «Зараз дивимось» and «Переглянуто».
//!
//! Films come from Wikidata, anime from Kitsu: both answer without keys or registration.
//! Posters are fetched once by the server from addresses it builds itself (Kitsu's
//! media host, Wikimedia Commons) and served from the site's own picture store, because the site's
//! policy lets pages show only its own pictures. Wikidata has free posters for few films; the
//! others get a plain card.
//!
//! A film is paid with the month's film of a subscription tier that gives one, otherwise with the
//! channel's currency.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::people::Viewer;
use crate::wallet::{self, Change};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::NoticeKind;
use thiserror::Error;

/// Settings key of [`CinemaSettings`].
const KEY: &str = "cinema";
/// How the server introduces itself to Wikidata, which asks every client to say what it is.
const USER_AGENT: &str = concat!(
    "SyrnykCast/",
    env!("CARGO_PKG_VERSION"),
    " (self-hosted streaming software)"
);
/// Results from each database.
const SEARCH_LIMIT: usize = 8;
/// Longest description kept.
const MAX_DESCRIPTION_CHARS: usize = 220;
/// Kitsu's poster host; a poster address anywhere else is ignored.
const KITSU_MEDIA: [&str; 2] = ["https://media.kitsu.app/", "https://media.kitsu.io/"];
/// Wikidata classes of films: film, feature film, animated film, television film, anime film,
/// documentary film, animated feature film, short film, silent film.
const FILM_CLASSES: [&str; 9] = [
    "Q11424",
    "Q24869",
    "Q202866",
    "Q506240",
    "Q20650540",
    "Q93204",
    "Q17517379",
    "Q24862",
    "Q226730",
];

/// What the streamer sets for the «Кінозал».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CinemaSettings {
    /// Viewers may order films. Off on a new site.
    pub enabled: bool,
    /// Price of a film in the channel's currency for those without the month's film
    /// (300 by default).
    pub film_price: i64,
    /// Full-length anime may be ordered too.
    pub anime: bool,
    /// Most films one person may have waiting.
    pub max_per_person: u32,
}

impl Default for CinemaSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            film_price: 300,
            anime: true,
            max_per_person: 1,
        }
    }
}

/// A film or an anime as the databases describe it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Film {
    /// `wikidata` or `kitsu`.
    pub source: String,
    /// Id in that database.
    pub source_id: String,
    /// Title, in Ukrainian when the database has it.
    pub title: String,
    /// Original title, when it differs.
    pub original_title: String,
    /// Year of release, or 0.
    pub year: i32,
    /// Length in minutes, or 0.
    pub minutes: i64,
    /// Short description.
    pub description: String,
    /// `film` or `anime`.
    pub kind: String,
}

/// Why something did not go through; the text is for the person.
#[derive(Debug, Error)]
pub enum Refusal {
    /// The streamer has not opened the «Кінозал».
    #[error("«Кінозал» на цьому каналі зараз закритий.")]
    Closed,
    /// The person is banned or timed out.
    #[error("{0}")]
    Blocked(String),
    /// No such film.
    #[error("Такого фільму не знайшлося. Спробуйте пошукати ще раз.")]
    Unknown,
    /// Anime is switched off.
    #[error("Аніме цей канал зараз не замовляє.")]
    NoAnime,
    /// The person has as many films waiting as allowed.
    #[error("У вас уже є замовлений фільм. Дочекайтеся, поки його переглянуть.")]
    TooMany,
    /// Not enough currency.
    #[error("Не вистачає: фільм коштує {cost}, а в гаманці {balance}.")]
    NotEnoughMoney {
        /// Price.
        cost: String,
        /// What the wallet holds.
        balance: String,
    },
    /// The databases did not answer.
    #[error("Бази фільмів зараз не відповідають. Спробуйте за хвилину.")]
    Unreachable,
    /// Server failure.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for Refusal {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

/// The streamer's settings.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<CinemaSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Stores the streamer's settings.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_settings(
    app: &App,
    mut settings: CinemaSettings,
) -> Result<CinemaSettings, AppError> {
    settings.film_price = settings.film_price.clamp(0, 1_000_000);
    settings.max_per_person = settings.max_per_person.clamp(1, 10);
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::CinemaChanged);
    Ok(settings)
}

/// Where the «режим фільму» switch is kept, so a restart of the server does not drop it mid-film.
const FILM_MODE_KEY: &str = "cinema.film_mode";

/// The «режим фільму» switch (requirement В-586): a film is on that only SyrnykCast may show, even
/// when nobody ordered it here. RustTheater reads it from the board and blurs Twitch and YouTube.
///
/// # Errors
/// Fails when the database fails.
pub async fn film_mode(app: &App) -> Result<bool, AppError> {
    Ok(app.load_setting(FILM_MODE_KEY).await?.unwrap_or(false))
}

/// Turns the «режим фільму» on or off; the board changes at once for every page and RustTheater.
///
/// # Errors
/// Fails when the database fails.
pub async fn set_film_mode(app: &App, actor: &str, on: bool) -> Result<(), AppError> {
    app.save_setting(FILM_MODE_KEY, &on).await?;
    app.audit(actor, "cinema.film_mode", "", if on { "on" } else { "off" })
        .await?;
    app.publish(ServerEvent::CinemaChanged);
    Ok(())
}

fn short(text: &str, limit: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let mut out: String = text.trim().chars().take(limit).collect();
    if text.trim().chars().count() > limit {
        out.push('…');
    }
    out
}

fn year_of(date: &str) -> i32 {
    date.trim_start_matches('+')
        .get(..4)
        .and_then(|year| year.parse().ok())
        .unwrap_or(0)
}

/// Reads one Kitsu anime record.
fn kitsu_film(record: &Value) -> Option<Film> {
    let attributes = &record["attributes"];
    let title = attributes["titles"]["en"]
        .as_str()
        .filter(|title| !title.is_empty())
        .or_else(|| attributes["canonicalTitle"].as_str())?;
    let original = attributes["titles"]["ja_jp"].as_str().unwrap_or_default();
    Some(Film {
        source: "kitsu".into(),
        source_id: record["id"].as_str()?.to_owned(),
        title: short(title, 120),
        original_title: if original == title {
            String::new()
        } else {
            short(original, 120)
        },
        year: year_of(attributes["startDate"].as_str().unwrap_or_default()),
        minutes: attributes["episodeLength"].as_i64().unwrap_or(0),
        description: short(
            attributes["synopsis"].as_str().unwrap_or_default(),
            MAX_DESCRIPTION_CHARS,
        ),
        kind: "anime".into(),
    })
}

/// Reads Kitsu's search answer: full-length anime only.
fn kitsu_films(answer: &Value) -> Vec<Film> {
    answer["data"]
        .as_array()
        .map(|records| records.iter().filter_map(kitsu_film).collect())
        .unwrap_or_default()
}

fn claim<'a>(entity: &'a Value, property: &str) -> Option<&'a Value> {
    entity["claims"][property]
        .as_array()?
        .first()
        .map(|claim| &claim["mainsnak"]["datavalue"]["value"])
}

fn text_in(entity: &Value, field: &str) -> String {
    ["uk", "en"]
        .iter()
        .find_map(|language| entity[field][language]["value"].as_str())
        .unwrap_or_default()
        .to_owned()
}

/// Reads one Wikidata entity, if it is a film.
fn wikidata_film(id: &str, entity: &Value) -> Option<Film> {
    let is_film = entity["claims"]["P31"].as_array()?.iter().any(|claim| {
        claim["mainsnak"]["datavalue"]["value"]["id"]
            .as_str()
            .is_some_and(|class| FILM_CLASSES.contains(&class))
    });
    if !is_film {
        return None;
    }
    let title = text_in(entity, "labels");
    if title.is_empty() {
        return None;
    }
    let original = claim(entity, "P1476")
        .and_then(|value| value["text"].as_str())
        .unwrap_or_default();
    let minutes = claim(entity, "P2047")
        .filter(|value| {
            value["unit"]
                .as_str()
                .is_some_and(|unit| unit.ends_with("/Q7727"))
        })
        .and_then(|value| value["amount"].as_str())
        .and_then(|amount| amount.trim_start_matches('+').parse::<f64>().ok())
        .map_or(0, |minutes| minutes.round() as i64);
    Some(Film {
        source: "wikidata".into(),
        source_id: id.to_owned(),
        original_title: if original == title {
            String::new()
        } else {
            short(original, 120)
        },
        title: short(&title, 120),
        year: claim(entity, "P577")
            .and_then(|value| value["time"].as_str())
            .map_or(0, year_of),
        minutes,
        description: short(&text_in(entity, "descriptions"), MAX_DESCRIPTION_CHARS),
        kind: "film".into(),
    })
}

/// Reads Wikidata's entities in the order the search found them, keeping films only.
fn wikidata_films(order: &[String], entities: &Value) -> Vec<Film> {
    order
        .iter()
        .filter_map(|id| wikidata_film(id, &entities["entities"][id]))
        .collect()
}

async fn get_json(app: &App, url: &str, query: &[(&str, &str)]) -> Result<Value, Refusal> {
    let response = app
        .http
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(
            reqwest::header::ACCEPT,
            "application/json, application/vnd.api+json",
        )
        .query(query)
        .send()
        .await
        .map_err(|_| Refusal::Unreachable)?;
    if !response.status().is_success() {
        return Err(Refusal::Unreachable);
    }
    crate::netguard::read_json(response)
        .await
        .map_err(|_| Refusal::Unreachable)
}

const KITSU_FIELDS: &str = "canonicalTitle,titles,startDate,subtype,episodeLength,synopsis";

async fn search_kitsu(app: &App, query: &str) -> Result<Vec<Film>, Refusal> {
    let limit = SEARCH_LIMIT.to_string();
    let answer = get_json(
        app,
        &format!("{}/anime", app.endpoints.kitsu_api),
        &[
            ("filter[text]", query),
            ("filter[subtype]", "movie"),
            ("page[limit]", limit.as_str()),
            ("fields[anime]", KITSU_FIELDS),
        ],
    )
    .await?;
    Ok(kitsu_films(&answer))
}

async fn wikidata_entities(app: &App, ids: &str) -> Result<Value, Refusal> {
    get_json(
        app,
        &app.endpoints.wikidata_api,
        &[
            ("action", "wbgetentities"),
            ("ids", ids),
            ("props", "labels|descriptions|claims"),
            ("languages", "uk|en"),
            ("format", "json"),
        ],
    )
    .await
}

async fn search_wikidata(app: &App, query: &str) -> Result<Vec<Film>, Refusal> {
    let limit = (SEARCH_LIMIT * 2).to_string();
    let found = get_json(
        app,
        &app.endpoints.wikidata_api,
        &[
            ("action", "wbsearchentities"),
            ("search", query),
            ("language", "uk"),
            ("uselang", "uk"),
            ("type", "item"),
            ("limit", limit.as_str()),
            ("format", "json"),
        ],
    )
    .await?;
    let ids: Vec<String> = found["search"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let entities = wikidata_entities(app, &ids.join("|")).await?;
    let mut films = wikidata_films(&ids, &entities);
    films.truncate(SEARCH_LIMIT);
    Ok(films)
}

/// Finds films in Wikidata and full-length anime in Kitsu. A database that does not answer is left
/// out; only when both fail is it an error.
///
/// # Errors
/// Fails when the «Кінозал» is closed or neither database answers.
pub async fn search(app: &App, query: &str) -> Result<Vec<Film>, Refusal> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Err(Refusal::Closed);
    }
    let query: String = query.trim().chars().take(100).collect();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let (films, anime) = tokio::join!(search_wikidata(app, &query), async {
        if settings.anime {
            search_kitsu(app, &query).await
        } else {
            Ok(Vec::new())
        }
    });
    match (films, anime) {
        (Err(error), Err(_)) => Err(error),
        (films, anime) => {
            let found: Vec<Film> = films
                .unwrap_or_default()
                .into_iter()
                .chain(anime.unwrap_or_default())
                .collect();
            remember_shown(&found);
            Ok(found)
        }
    }
}

/// Most films remembered as shown in a search; then the memory starts afresh.
const SHOWN_LIMIT: usize = 5_000;

fn shown() -> &'static std::sync::Mutex<std::collections::HashSet<(String, String)>> {
    static SHOWN: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashSet<(String, String)>>,
    > = std::sync::OnceLock::new();
    SHOWN.get_or_init(Default::default)
}

/// Films a search showed may have their posters fetched; any other id is refused, so nobody can
/// make the server fetch from Kitsu or Wikimedia for ids of their choosing.
fn remember_shown(films: &[Film]) {
    let mut shown = shown()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if shown.len() + films.len() > SHOWN_LIMIT {
        shown.clear();
    }
    shown.extend(
        films
            .iter()
            .map(|film| (film.source.clone(), film.source_id.clone())),
    );
}

fn was_shown(source: &str, id: &str) -> bool {
    shown()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&(source.to_owned(), id.to_owned()))
}

/// Looks one film up again by its id, so an order never trusts a title sent by the browser.
async fn lookup(app: &App, source: &str, id: &str) -> Result<(Film, Value), Refusal> {
    match source {
        "kitsu" if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            let answer = get_json(
                app,
                &format!("{}/anime/{id}", app.endpoints.kitsu_api),
                &[(
                    "fields[anime]",
                    "canonicalTitle,titles,startDate,subtype,episodeLength,synopsis,posterImage",
                )],
            )
            .await?;
            let film = kitsu_film(&answer["data"]).ok_or(Refusal::Unknown)?;
            Ok((film, answer["data"].clone()))
        }
        "wikidata"
            if id.len() > 1
                && id.starts_with('Q')
                && id[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            let entities = wikidata_entities(app, id).await?;
            let entity = entities["entities"][id].clone();
            let film = wikidata_film(id, &entity).ok_or(Refusal::Unknown)?;
            Ok((film, entity))
        }
        _ => Err(Refusal::Unknown),
    }
}

/// The address of the film's free poster, built by the server from the database's answer.
fn poster_address(app: &App, source: &str, raw: &Value) -> Option<String> {
    match source {
        "kitsu" => raw["attributes"]["posterImage"]["small"]
            .as_str()
            .filter(|url| KITSU_MEDIA.iter().any(|host| url.starts_with(host)))
            .map(str::to_owned),
        _ => {
            let file = claim(raw, "P3383")
                .or_else(|| claim(raw, "P18"))?
                .as_str()?;
            let mut url = reqwest::Url::parse(&app.endpoints.commons_file).ok()?;
            url.path_segments_mut().ok()?.push(file);
            url.query_pairs_mut().append_pair("width", "300");
            Some(url.into())
        }
    }
}

/// The film's poster in the site's picture store, fetched on first use; `None` when the database
/// has no free poster.
///
/// # Errors
/// Fails when the database fails.
pub async fn poster(app: &App, source: String, id: String) -> Result<Option<String>, AppError> {
    let key = (source.clone(), id.clone());
    let cached: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT hash FROM film_posters WHERE source = ?1 AND source_id = ?2",
                [&key.0, &key.1],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    if let Some(hash) = cached {
        return Ok(Some(hash).filter(|hash| !hash.is_empty()));
    }
    // Only films a search showed or someone ordered are fetched.
    let ordered_key = (source.clone(), id.clone());
    let ordered: bool = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM film_orders WHERE source = ?1 AND source_id = ?2)",
                [&ordered_key.0, &ordered_key.1],
                |row| row.get(0),
            )
        })
        .await?;
    if !ordered && !was_shown(&source, &id) {
        return Ok(None);
    }
    let hash = match lookup(app, &source, &id).await {
        Ok((_, raw)) => match poster_address(app, &source, &raw) {
            Some(address) => crate::avatars::import(app, &address)
                .await
                .unwrap_or_default(),
            None => String::new(),
        },
        // An unknown id is remembered as having no poster; a database that did not answer is not.
        Err(Refusal::Unknown) => String::new(),
        Err(_) => return Ok(None),
    };
    let stored = hash.clone();
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO film_posters (source, source_id, hash, fetched_at) VALUES (?1, ?2, ?3, ?4)",
                params![source, id, stored, now_ms()],
            )
            .map(|_| ())
        })
        .await?;
    Ok(Some(hash).filter(|hash| !hash.is_empty()))
}

/// An ordered film as the board, the panel and the viewer see it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Order {
    /// Order id.
    pub id: String,
    /// Who ordered it.
    pub person_name: String,
    /// `wikidata` or `kitsu`.
    pub source: String,
    /// Id in that database.
    pub source_id: String,
    /// Title.
    pub title: String,
    /// Year, or 0.
    pub year: i32,
    /// Minutes, or 0.
    pub minutes: i64,
    /// `film` or `anime`.
    pub kind: String,
    /// `wanted`, `watching` or `watched`.
    pub state: String,
    /// When it is planned, Unix milliseconds, or 0.
    pub planned_for: i64,
    /// Where the poster is served from.
    pub poster: String,
}

const ORDER_COLUMNS: &str =
    "id, person_name, source, source_id, title, year, minutes, kind, state, planned_for";

fn order_from(row: &Row<'_>) -> rusqlite::Result<Order> {
    let source: String = row.get(2)?;
    let source_id: String = row.get(3)?;
    Ok(Order {
        id: row.get(0)?,
        person_name: row.get(1)?,
        poster: format!("/api/v1/cinema/poster/{source}/{source_id}"),
        source,
        source_id,
        title: row.get(4)?,
        year: row.get(5)?,
        minutes: row.get(6)?,
        kind: row.get(7)?,
        state: row.get(8)?,
        planned_for: row.get(9)?,
    })
}

/// What everybody sees under the stream: what is on now, what is planned, what was watched lately.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Board {
    /// Orders are open.
    pub enabled: bool,
    /// Films cost nothing: the whole site is free (requirement В-588).
    pub free: bool,
    /// The streamer turned on «режим фільму»: Twitch and YouTube must not see the picture, even
    /// without an order here (requirement В-586).
    pub film_mode: bool,
    /// Price of a film in the channel's currency, as people read it; empty on a free site.
    pub price: String,
    /// The film on now.
    pub now: Option<Order>,
    /// Films waiting, planned ones first.
    pub planned: Vec<Order>,
    /// The latest watched films.
    pub watched: Vec<Order>,
}

/// The «Кінозал» board.
///
/// # Errors
/// Fails when the database fails.
pub async fn board(app: &App) -> Result<Board, AppError> {
    let settings = settings(app).await?;
    let currency = wallet::settings(app).await?;
    let (now, planned, watched) = app
        .db
        .run(|db| {
            let now = db
                .query_row(
                    &format!("SELECT {ORDER_COLUMNS} FROM film_orders WHERE state = 'watching' ORDER BY updated_at DESC LIMIT 1"),
                    [],
                    order_from,
                )
                .optional()?;
            let list = |sql: &str| -> rusqlite::Result<Vec<Order>> {
                let mut statement = db.prepare(sql)?;
                statement.query_map([], order_from)?.collect()
            };
            let planned = list(&format!(
                "SELECT {ORDER_COLUMNS} FROM film_orders WHERE state = 'wanted'
                 ORDER BY planned_for = 0, planned_for, created_at LIMIT 30"
            ))?;
            let watched = list(&format!(
                "SELECT {ORDER_COLUMNS} FROM film_orders WHERE state = 'watched' ORDER BY updated_at DESC LIMIT 5"
            ))?;
            Ok::<_, rusqlite::Error>((now, planned, watched))
        })
        .await?;
    let free = app.site().free_site;
    Ok(Board {
        enabled: settings.enabled,
        free,
        film_mode: film_mode(app).await?,
        price: if free {
            String::new()
        } else {
            currency.amount(settings.film_price)
        },
        now,
        planned,
        watched,
    })
}

/// Orders a film for the person: with the month's film of their tier, or with the channel's
/// currency.
///
/// # Errors
/// Fails when the «Кінозал» is closed, the film is unknown, the person has a film waiting, or the
/// wallet holds too little.
pub async fn order(app: &App, viewer: &Viewer, source: &str, id: &str) -> Result<Order, Refusal> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Err(Refusal::Closed);
    }
    if let Some(reason) = crate::moderation::block_reason(app, &viewer.id).await? {
        return Err(Refusal::Blocked(reason));
    }
    let (film, _) = lookup(app, source, id).await?;
    if film.kind == "anime" && !settings.anime {
        return Err(Refusal::NoAnime);
    }
    let currency = wallet::settings(app).await?;
    let subscriptions = crate::subscriptions::settings(app).await?;
    let now = now_ms();
    let order_id = format!("film-{}", random_id().map_err(AppError::from)?);
    let person_id = viewer.id.clone();
    let person_name = viewer.display_name.clone();
    let stored = film.clone();
    let price = settings.film_price;
    // A free site takes neither a subscription's film nor money (requirement В-588).
    let free_site = app.site().free_site;
    let max = i64::from(settings.max_per_person);
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let waiting: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM film_orders WHERE person_id = ?1 AND state IN ('wanted', 'watching')",
                [&person_id],
                |row| row.get(0),
            )?;
            if waiting >= max {
                return Ok(Err(None));
            }
            crate::subscriptions::refresh_allowance(&transaction, &subscriptions, &person_id, now)?;
            let films_left: i64 = transaction
                .query_row(
                    "SELECT films FROM subscriptions WHERE person_id = ?1 AND expires_at > ?2",
                    params![person_id, now],
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or(0);
            let (paid_with, cost) = if free_site {
                ("free", 0)
            } else if films_left > 0 {
                transaction.execute(
                    "UPDATE subscriptions SET films = films - 1, updated_at = ?2 WHERE person_id = ?1",
                    params![person_id, now],
                )?;
                ("subscription", 0)
            } else {
                let change = Change {
                    person_id: &person_id,
                    amount: -price,
                    kind: "film",
                    reference: "",
                    detail: json!({ "title": stored.title }),
                };
                if let Err(balance) = wallet::apply(&transaction, &change, now)? {
                    return Ok(Err(Some(balance)));
                }
                ("wallet", price)
            };
            transaction.execute(
                "INSERT INTO film_orders (id, person_id, person_name, source, source_id, title, year, minutes, kind,
                 paid_with, cost, state, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'wanted', ?12, ?12)",
                params![
                    order_id, person_id, person_name, stored.source, stored.source_id, stored.title,
                    stored.year, stored.minutes, stored.kind, paid_with, cost, now
                ],
            )?;
            let order = transaction.query_row(
                &format!("SELECT {ORDER_COLUMNS} FROM film_orders WHERE id = ?1"),
                [&order_id],
                order_from,
            )?;
            transaction.commit()?;
            Ok(Ok(order))
        })
        .await?;
    let order = outcome.map_err(|balance| match balance {
        None => Refusal::TooMany,
        Some(balance) => Refusal::NotEnoughMoney {
            cost: currency.amount(price),
            balance: currency.amount(balance),
        },
    })?;
    app.publish(ServerEvent::CinemaChanged);
    let year = if film.year > 0 {
        format!(" ({})", film.year)
    } else {
        String::new()
    };
    let text = format!(
        "{} замовляє в «Кінозал»: {}{year}",
        viewer.display_name, film.title
    );
    crate::chat::publish_site_notice(app, &app.site().bot_name, &text, NoticeKind::Other).await?;
    Ok(order)
}

/// What the streamer does with an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// Plan it for a moment, Unix milliseconds; 0 means «на наступному етері».
    Plan {
        /// When.
        at: i64,
    },
    /// «Зараз дивимось»: the film on now; another one on now counts as watched.
    Watching,
    /// «Переглянуто».
    Watched,
    /// Remove it and give back what was paid.
    Remove,
}

/// Carries out the streamer's action. Returns whether such an order exists.
///
/// # Errors
/// Fails when the database fails.
pub async fn manage(app: &App, id: String, action: Action) -> Result<bool, AppError> {
    let now = now_ms();
    let found = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let row: Option<(Order, Option<String>, String, i64)> = transaction
                .query_row(
                    &format!(
                        "SELECT {ORDER_COLUMNS}, person_id, paid_with, cost FROM film_orders
                         WHERE id = ?1 AND state IN ('wanted', 'watching')"
                    ),
                    [&id],
                    |row| Ok((order_from(row)?, row.get(10)?, row.get(11)?, row.get(12)?)),
                )
                .optional()?;
            let Some((order, person_id, paid_with, cost)) = row else {
                return Ok(None);
            };
            match action {
                Action::Plan { at } => {
                    transaction.execute(
                        "UPDATE film_orders SET planned_for = ?2, updated_at = ?3 WHERE id = ?1",
                        params![id, at.max(0), now],
                    )?;
                }
                Action::Watching => {
                    transaction.execute(
                        "UPDATE film_orders SET state = 'watched', updated_at = ?1 WHERE state = 'watching'",
                        [now],
                    )?;
                    transaction.execute(
                        "UPDATE film_orders SET state = 'watching', updated_at = ?2 WHERE id = ?1",
                        params![id, now],
                    )?;
                }
                Action::Watched => {
                    transaction.execute(
                        "UPDATE film_orders SET state = 'watched', updated_at = ?2 WHERE id = ?1",
                        params![id, now],
                    )?;
                }
                Action::Remove => {
                    if let Some(person_id) = &person_id {
                        if paid_with == "subscription" {
                            transaction.execute(
                                "UPDATE subscriptions SET films = films + 1, updated_at = ?2 WHERE person_id = ?1",
                                params![person_id, now],
                            )?;
                        } else if paid_with == "wallet" && cost > 0 {
                            let change = Change {
                                person_id,
                                amount: cost,
                                kind: "film",
                                reference: "",
                                detail: json!({ "title": order.title, "returned": true }),
                            };
                            // Giving back never lacks money.
                            let _ = wallet::apply(&transaction, &change, now)?;
                        }
                    }
                    transaction.execute(
                        "UPDATE film_orders SET state = 'removed', updated_at = ?2 WHERE id = ?1",
                        params![id, now],
                    )?;
                }
            }
            transaction.commit()?;
            Ok(Some(order))
        })
        .await?;
    let Some(order) = found else {
        return Ok(false);
    };
    app.publish(ServerEvent::CinemaChanged);
    if action == Action::Watching {
        let year = if order.year > 0 {
            format!(" ({})", order.year)
        } else {
            String::new()
        };
        let text = format!(
            "Зараз дивимось: {}{year} — замовлення {}",
            order.title, order.person_name
        );
        crate::chat::publish_site_notice(app, &app.site().bot_name, &text, NoticeKind::Other)
            .await?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kitsu_movies_read_with_their_titles_year_and_length() {
        let answer = json!({"data": [{"id": "176", "attributes": {
            "canonicalTitle": "Spirited Away", "titles": {"en": "Spirited Away", "ja_jp": "千と千尋の神隠し"},
            "startDate": "2001-07-20", "subtype": "movie", "episodeLength": 125, "synopsis": "A girl…"}}]});
        let films = kitsu_films(&answer);
        assert_eq!(films.len(), 1);
        assert_eq!(films[0].title, "Spirited Away");
        assert_eq!(films[0].original_title, "千と千尋の神隠し");
        assert_eq!((films[0].year, films[0].minutes), (2001, 125));
        assert_eq!(films[0].kind, "anime");
    }

    #[test]
    fn only_films_come_from_wikidata() {
        let entities = json!({"entities": {
            "Q1409627": {"labels": {"uk": {"value": "Тіні забутих предків"}},
                "descriptions": {"uk": {"value": "фільм 1965 року режисера Сергія Параджанова"}},
                "claims": {
                    "P31": [{"mainsnak": {"datavalue": {"value": {"id": "Q11424"}}}}],
                    "P577": [{"mainsnak": {"datavalue": {"value": {"time": "+1965-09-04T00:00:00Z"}}}}],
                    "P2047": [{"mainsnak": {"datavalue": {"value": {"amount": "+97", "unit": "http://www.wikidata.org/entity/Q7727"}}}}]
                }},
            "Q12163224": {"labels": {"uk": {"value": "Тіні забутих предків"}},
                "claims": {"P31": [{"mainsnak": {"datavalue": {"value": {"id": "Q7725634"}}}}]}}
        }});
        let films = wikidata_films(&["Q1409627".into(), "Q12163224".into()], &entities);
        assert_eq!(films.len(), 1, "the novella is not a film");
        assert_eq!(films[0].title, "Тіні забутих предків");
        assert_eq!((films[0].year, films[0].minutes), (1965, 97));
        assert!(films[0].description.contains("Параджанова"));
    }

    #[test]
    fn only_films_a_search_showed_count_as_shown() {
        let film = Film {
            source: "kitsu".into(),
            source_id: "999176".into(),
            title: "x".into(),
            original_title: String::new(),
            year: 0,
            minutes: 0,
            description: String::new(),
            kind: "anime".into(),
        };
        assert!(!was_shown("kitsu", "999176"));
        remember_shown(std::slice::from_ref(&film));
        assert!(was_shown("kitsu", "999176"));
        assert!(!was_shown("wikidata", "999176"));
    }

    #[test]
    fn long_descriptions_are_cut_and_years_read_from_dates() {
        assert_eq!(short(&"а".repeat(300), 10).chars().count(), 11);
        assert_eq!(year_of("+1965-09-04T00:00:00Z"), 1965);
        assert_eq!(year_of("2001-07-20"), 2001);
        assert_eq!(year_of(""), 0);
    }
}
