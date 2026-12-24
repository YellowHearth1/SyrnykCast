//! SyrnykCast for the desktop and Android: the channels a person follows, whether they are on air,
//! and a notification when a stream starts.
//!
//! The app asks each channel's own site, `/api/v1/status`, once a minute. Nothing goes to any
//! other server, and nobody learns which channels a person follows except those channels.

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_client::directory::{self, Event, Listing};
use syrnyk_client::hidden::{Hidden, Kind};
use syrnyk_client::user_agent::{AppSettings, PRESETS};
use syrnyk_client::{
    Channel, ChannelInfo, Library, LibraryError, LiveWatch, Source, StreamState, parse_address,
    parse_channel, parse_status,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

/// How often streams are checked. A channel site answers this in a few milliseconds.
const POLL_INTERVAL: Duration = Duration::from_secs(60);
/// A slow site must not hold up the others.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Status and channel answers are a few hundred bytes.
const MAX_ANSWER_BYTES: usize = 64 * 1024;
const LIBRARY_FILE: &str = "channels.json";
const SETTINGS_FILE: &str = "settings.json";
const STATUS_EVENT: &str = "channels";
const USER_AGENT: &str = concat!("SyrnykCast-App/", env!("CARGO_PKG_VERSION"));
/// Names and pictures change rarely; they are refreshed every this many checks.
const INFO_EVERY_CHECKS: u32 = 10;
/// The window that shows the list, and on a phone also the channel pages.
const MAIN_WINDOW: &str = "main";

struct Shared {
    library: Mutex<Library>,
    /// False when the saved list came from a newer app; it is then never overwritten.
    writable: bool,
    statuses: Mutex<HashMap<String, StreamState>>,
    watch: Mutex<LiveWatch>,
    /// Channel whose page the main window shows, if any.
    current: Mutex<Option<String>>,
    /// The list's own address, to come back to it.
    home: Mutex<Option<tauri::Url>>,
    /// The shared streamer list and when it was read.
    directory: tokio::sync::Mutex<Option<(std::time::Instant, Vec<Listing>)>>,
    file: PathBuf,
    http: reqwest::Client,
    /// The app's own settings and where they are kept.
    settings: Mutex<AppSettings>,
    settings_file: PathBuf,
    /// The system speaks muscovite in some form, so the app is refused (В-648…В-650, `guardRegion`
    /// in app.js): no pages open and no streams are watched. Once set, it stays set until restart.
    region_closed: std::sync::atomic::AtomicBool,
}

/// Why nothing opens for a muscovite system interface (В-648…В-650).
const REGION_CLOSED: &str = "Застосунок не працює з московським інтерфейсом. \
     The app does not work with a muscovite interface.";

fn region_closed(state: &Shared) -> bool {
    state
        .region_closed
        .load(std::sync::atomic::Ordering::Relaxed)
}

/// The system's interface language on Linux, from the locale variables as gettext reads them
/// (`LANGUAGE`, then `LC_ALL`, `LC_MESSAGES`, `LANG`), as a tag like `uk-UA`. WebKitGTK reports
/// «en-US» to pages whatever the system speaks. Empty elsewhere: Android's webview knows already.
#[tauri::command]
fn system_locale() -> String {
    if !cfg!(target_os = "linux") {
        return String::new();
    }
    let from = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    // A muscovite language anywhere in the system's settings wins, so the window refuses (В-648).
    let russian = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(from)
        .flat_map(|list| list.split(':').map(str::to_owned).collect::<Vec<_>>())
        .find(|tag| is_russian_tag(tag));
    let raw = russian
        .or_else(|| from("LANGUAGE").and_then(|list| list.split(':').next().map(str::to_owned)))
        .or_else(|| ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(from))
        .unwrap_or_default();
    let tag = raw
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    if matches!(tag.as_str(), "C" | "POSIX") {
        return String::new();
    }
    tag
}

/// Whether one language tag is muscovite (`ru`, `ru-RU`, `ru_RU.UTF-8`); Belarusian (`be-BY`) and
/// every other language pass. The same rule as `syrnyk_core::interface_language::is_russian_tag`.
fn is_russian_tag(tag: &str) -> bool {
    tag.trim()
        .split(['-', '_', '.', '@'])
        .next()
        .is_some_and(|primary| primary.eq_ignore_ascii_case("ru"))
}

/// Called by the window before anything else when the system speaks muscovite (Android's webview
/// knows its languages; on Linux `system_locale` tells). It only closes: nothing reopens the app.
#[tauri::command]
fn set_region_closed(state: State<'_, Shared>, closed: bool) {
    if closed {
        state
            .region_closed
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A channel as the list window shows it.
#[derive(Debug, Clone, Serialize)]
struct ChannelView {
    base: String,
    source: Source,
    name: String,
    avatar: Option<String>,
    banner: Option<String>,
    notify: bool,
    state: Option<StreamState>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn views(shared: &Shared) -> Vec<ChannelView> {
    let statuses = lock(&shared.statuses);
    lock(&shared.library)
        .channels
        .iter()
        .map(|channel| ChannelView {
            base: channel.base.clone(),
            source: channel.source(),
            name: channel.name.clone(),
            avatar: channel.avatar_url(),
            banner: channel.banner_url(),
            notify: channel.notify,
            state: statuses.get(&channel.base).cloned(),
        })
        .collect()
}

fn load(file: &Path) -> (Library, bool) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return (Library::default(), true);
    };
    match Library::from_json(&text) {
        Ok(library) => (library, true),
        Err(LibraryError::TooNew) => (Library::default(), false),
        Err(_) => {
            // Kept aside rather than lost, in case someone wants to repair it.
            let _ = std::fs::rename(file, file.with_extension("json.damaged"));
            (Library::default(), true)
        }
    }
}

fn save(shared: &Shared) -> Result<(), String> {
    if !shared.writable {
        return Err(
            "Список каналів збережено новішою версією застосунку. Оновіть застосунок.".into(),
        );
    }
    let text = lock(&shared.library).to_json();
    let failed = |_| "Не вдалося зберегти список каналів.".to_owned();
    if let Some(folder) = shared.file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    // Written beside the list and moved over it, so a crash never leaves half a file.
    let temporary = shared.file.with_extension("json.new");
    std::fs::write(&temporary, text).map_err(failed)?;
    std::fs::rename(&temporary, &shared.file).map_err(failed)
}

async fn fetch(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut response = http
        .get(url)
        .send()
        .await
        .map_err(|_| "немає зв'язку".to_owned())?;
    if !response.status().is_success() {
        return Err(format!(
            "сайт відповів кодом {}",
            response.status().as_u16()
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "зв'язок обірвався".to_owned())?
    {
        if body.len() + chunk.len() > MAX_ANSWER_BYTES {
            return Err("відповідь завелика".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn notify_start(app: &AppHandle, name: &str, state: &StreamState) {
    let body = [state.title.as_str(), state.game.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let shown = app
        .notification()
        .builder()
        .title(format!("{name}: етер почався"))
        .body(body)
        .show();
    if let Err(error) = shown {
        eprintln!("notification failed: {error}");
    }
}

async fn check_channel(app: &AppHandle, shared: &Shared, base: &str) {
    let Ok(body) = fetch(&shared.http, &format!("{base}/api/v1/status")).await else {
        lock(&shared.statuses).remove(base);
        return;
    };
    let state = parse_status(&body);
    let started = lock(&shared.watch).started(base, state.live);
    let channel = lock(&shared.library).get(base).cloned();
    // A site that tells the phone itself through UnifiedPush needs no second notice from here.
    if started
        && let Some(channel) = channel.filter(|channel| channel.notify)
        && !push::site_notifies(app, base)
    {
        notify_start(app, &channel.name, &state);
    }
    lock(&shared.statuses).insert(base.to_owned(), state);
}

/// Takes the channel's current name and pictures from its site.
async fn refresh_info(shared: &Shared, base: &str) {
    let Ok(body) = fetch(&shared.http, &format!("{base}/api/v1/channel")).await else {
        return;
    };
    let Some(info) = parse_channel(&body) else {
        return;
    };
    let changed = lock(&shared.library).update_info(base, info);
    if changed && let Err(error) = save(shared) {
        eprintln!("{error}");
    }
}

async fn check_all(app: &AppHandle, with_info: bool) {
    let shared = app.state::<Shared>();
    if region_closed(&shared) {
        return;
    }
    let bases: Vec<String> = lock(&shared.library)
        .channels
        .iter()
        .filter(|channel| channel.source() == Source::SyrnykCast)
        .map(|channel| channel.base.clone())
        .collect();
    for base in bases {
        if with_info {
            refresh_info(&shared, &base).await;
        }
        check_channel(app, &shared, &base).await;
    }
    // The list window may be closed on desktop; then nobody needs the update.
    let _ = app.emit_to(MAIN_WINDOW, STATUS_EVENT, views(&shared));
    #[cfg(desktop)]
    menu::refresh(app);
}

#[tauri::command]
fn channels(state: State<'_, Shared>) -> Vec<ChannelView> {
    views(&state)
}

/// A ready User-Agent string as the settings show it.
#[derive(Serialize)]
struct PresetView {
    id: &'static str,
    title: &'static str,
    text: &'static str,
}

/// The app's settings for its window.
#[derive(Serialize)]
struct SettingsView {
    user_agent: String,
    custom_user_agent: String,
    presets: Vec<PresetView>,
    /// Whether open pages change at once; elsewhere new pages and the next start use it.
    applies_now: bool,
    /// What the shared list of streamers never shows (В-320).
    hidden: Hidden,
}

fn settings_view(state: &Shared) -> SettingsView {
    let settings = lock(&state.settings).clone();
    SettingsView {
        user_agent: settings.user_agent,
        custom_user_agent: settings.custom_user_agent,
        presets: PRESETS
            .iter()
            .map(|&(id, title, text)| PresetView { id, title, text })
            .collect(),
        applies_now: cfg!(target_os = "linux"),
        hidden: settings.hidden,
    }
}

/// Writes the app's settings beside the channel list.
fn save_settings(state: &Shared, settings: &AppSettings) -> Result<(), String> {
    let failed = |_| "Не вдалося зберегти налаштування.".to_owned();
    if let Some(folder) = state.settings_file.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    std::fs::write(&state.settings_file, settings.to_json()).map_err(failed)
}

/// Hides a channel, game or topic in the shared list of streamers, or shows it again (В-320).
#[tauri::command]
fn set_hidden(
    state: State<'_, Shared>,
    kind: Kind,
    value: String,
    hide: bool,
) -> Result<SettingsView, String> {
    {
        let mut settings = lock(&state.settings);
        settings
            .hidden
            .set(kind, &value, hide)
            .map_err(|error| error.to_string())?;
        save_settings(&state, &settings)?;
    }
    Ok(settings_view(&state))
}

#[tauri::command]
fn app_settings(state: State<'_, Shared>) -> SettingsView {
    settings_view(&state)
}

/// Chooses how the app's pages introduce themselves to sites, as the UserAgent-Switcher
/// extension does in a browser.
#[tauri::command]
fn set_user_agent(
    app: AppHandle,
    state: State<'_, Shared>,
    id: String,
    custom: String,
) -> Result<SettingsView, String> {
    let text = {
        let mut settings = lock(&state.settings);
        settings
            .choose_user_agent(&id, &custom)
            .map_err(|error| error.to_string())?;
        save_settings(&state, &settings)?;
        settings.user_agent_string()
    };
    for window in app.webview_windows().values() {
        apply_user_agent(window, text.clone());
        // A site reads the string when its page loads, so open channel pages load again; the
        // app's own list needs nothing.
        let remote = window
            .url()
            .is_ok_and(|url| url.scheme() == "https" || url.scheme() == "http")
            && !window
                .url()
                .is_ok_and(|url| url.host_str() == Some("tauri.localhost"));
        if remote && let Err(error) = window.reload() {
            eprintln!("could not reload a page: {error}");
        }
    }
    Ok(settings_view(&state))
}

/// Gives an open page the chosen string; none returns the engine's own.
#[cfg(target_os = "linux")]
fn apply_user_agent(window: &tauri::WebviewWindow, text: Option<String>) {
    let applied = window.with_webview(move |webview| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        let view = webview.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_user_agent(text.as_deref());
        }
    });
    if let Err(error) = applied {
        eprintln!("could not change the User-Agent: {error}");
    }
}

/// Other systems take the string for pages opened from now on and at the next start.
#[cfg(not(target_os = "linux"))]
fn apply_user_agent(_window: &tauri::WebviewWindow, _text: Option<String>) {}

#[tauri::command]
async fn add_channel(
    app: AppHandle,
    state: State<'_, Shared>,
    address: String,
) -> Result<Vec<ChannelView>, String> {
    let base = parse_address(&address).map_err(|error| error.to_string())?;
    if let Some(reason) = syrnyk_client::blocked_reason(&base) {
        return Err(reason);
    }
    if is_platform(&base) {
        // Twitch and YouTube pages are shown as they are, with their own ads and rules.
        let info = ChannelInfo {
            name: Channel::platform_name(&base),
            ..ChannelInfo::default()
        };
        lock(&state.library)
            .add(base, info)
            .map_err(|error| error.to_string())?;
        save(&state)?;
        return Ok(views(&state));
    }
    let body = fetch(&state.http, &format!("{base}/api/v1/channel"))
        .await
        .map_err(|reason| format!("Не вдалося відкрити цей сайт: {reason}."))?;
    let info = parse_channel(&body).ok_or_else(|| "Це не схоже на сайт SyrnykCast.".to_owned())?;
    lock(&state.library)
        .add(base.clone(), info)
        .map_err(|error| error.to_string())?;
    save(&state)?;
    check_channel(&app, &state, &base).await;
    Ok(views(&state))
}

#[tauri::command]
fn remove_channel(
    app: AppHandle,
    state: State<'_, Shared>,
    base: String,
) -> Result<Vec<ChannelView>, String> {
    if lock(&state.library).remove(&base) {
        lock(&state.watch).forget(&base);
        lock(&state.statuses).remove(&base);
        save(&state)?;
        push::notify_changed(&app, &state.http, &base, false);
    }
    Ok(views(&state))
}

#[tauri::command]
fn set_notify(
    app: AppHandle,
    state: State<'_, Shared>,
    base: String,
    notify: bool,
) -> Result<Vec<ChannelView>, String> {
    if notify {
        // Android 13 and later ask the person once; elsewhere this answers at once.
        let _ = app.notification().request_permission();
    }
    lock(&state.library).set_notify(&base, notify);
    save(&state)?;
    let own_site = lock(&state.library)
        .get(&base)
        .is_some_and(|channel| channel.source() == Source::SyrnykCast);
    if own_site && !region_closed(&state) {
        push::notify_changed(&app, &state.http, &base, notify);
    }
    Ok(views(&state))
}

/// The address of a followed channel's page. Only followed channels are ever opened, never an
/// address the window passes in.
fn page_of(state: &Shared, base: &str, page: &str) -> Result<(String, tauri::Url), String> {
    if region_closed(state) {
        return Err(REGION_CLOSED.to_owned());
    }
    let channel = lock(&state.library)
        .get(base)
        .cloned()
        .ok_or_else(|| "Такого каналу немає у списку.".to_owned())?;
    let page = if page == MINI { "watch" } else { page };
    let url = channel
        .page(page)
        .parse()
        .map_err(|_| "Хибна адреса каналу.".to_owned())?;
    Ok((channel.name, url))
}

/// Opens a channel page in a window of its own, such as the chat on a second monitor.
#[tauri::command]
fn open_window(
    app: AppHandle,
    state: State<'_, Shared>,
    base: String,
    page: String,
) -> Result<(), String> {
    let (name, url) = page_of(&state, &base, &page)?;
    open_window_for(&app, &name, &url, &page)
}

#[cfg(desktop)]
fn open_window_for(
    app: &AppHandle,
    name: &str,
    url: &tauri::Url,
    page: &str,
) -> Result<(), String> {
    let label = window_label(url.as_str());
    if let Some(window) = app.get_webview_window(&label) {
        return window.set_focus().map_err(|error| error.to_string());
    }
    let (title, width, height) = match page {
        "chat" => (format!("{name}: чат"), 420.0, 760.0),
        MINI => (format!("{name} · міні"), 480.0, 300.0),
        _ => (name.to_owned(), 1280.0, 760.0),
    };
    let mut builder = follow_links(
        tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::External(url.clone())),
        app,
        &label,
    );
    if let Some(text) = lock(&app.state::<Shared>().settings).user_agent_string() {
        builder = builder.user_agent(&text);
    }
    builder
        .title(title)
        .inner_size(width, height)
        // The small window stays above others, like a picture in picture.
        .always_on_top(page == MINI)
        .build()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// A phone has one window, so the page simply replaces the list.
#[cfg(mobile)]
fn open_window_for(
    app: &AppHandle,
    _name: &str,
    url: &tauri::Url,
    _page: &str,
) -> Result<(), String> {
    navigate_main(app, url)
}

fn is_platform(base: &str) -> bool {
    let probe = Channel {
        base: base.to_owned(),
        name: String::new(),
        avatar: None,
        banner: None,
        notify: false,
    };
    probe.source() != Source::SyrnykCast
}

/// Page name of the small always-on-top window.
const MINI: &str = "mini";

/// How long a read of the shared list stays fresh.
const DIRECTORY_FRESH: std::time::Duration = std::time::Duration::from_secs(300);
/// Time one relay gets to send its stored notes.
const RELAY_WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// Most streamers shown; each is confirmed with its own site.
const MAX_LISTED: usize = 200;

/// Every SyrnykCast note one relay keeps.
async fn read_relay(relay: &str, since: i64) -> Vec<Event> {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    let mut found = Vec::new();
    let deadline = tokio::time::Instant::now() + RELAY_WAIT;
    let Ok(Ok((mut socket, _))) =
        tokio::time::timeout_at(deadline, tokio_tungstenite::connect_async(relay)).await
    else {
        return found;
    };
    let request = directory::request("list", since).to_string();
    if socket.send(Message::Text(request.into())).await.is_err() {
        return found;
    }
    while let Ok(Some(Ok(frame))) = tokio::time::timeout_at(deadline, socket.next()).await {
        let Message::Text(text) = frame else { continue };
        let Ok(serde_json::Value::Array(parts)) = serde_json::from_str(text.as_str()) else {
            continue;
        };
        match parts.first().and_then(serde_json::Value::as_str) {
            Some("EVENT") => {
                if let Some(Ok(event)) = parts.get(2).cloned().map(serde_json::from_value::<Event>)
                {
                    found.push(event);
                }
            }
            Some("EOSE" | "CLOSED") => break,
            _ => {}
        }
    }
    // The relay forgets the subscription when the connection closes.
    let _ = socket.close(None).await;
    found
}

/// True when the site itself names this key: nobody can list a channel that is not theirs.
async fn confirmed(http: &reqwest::Client, listing: &Listing) -> bool {
    let Ok(body) = fetch(http, &format!("{}/api/v1/directory", listing.site)).await else {
        return false;
    };
    serde_json::from_slice::<serde_json::Value>(&body)
        .is_ok_and(|value| value["enabled"] == true && value["pubkey"] == listing.pubkey.as_str())
}

/// Reads the shared list of SyrnykCast streamers from the relays.
async fn read_directory(http: &reqwest::Client) -> Vec<Listing> {
    let now = unix_now();
    let since = now - directory::FORGET_AFTER_SECONDS;
    let batches = futures_util::future::join_all(
        directory::DEFAULT_RELAYS
            .iter()
            .map(|relay| read_relay(relay, since)),
    )
    .await;
    let listings = batches
        .into_iter()
        .flatten()
        .filter(directory::verify)
        .filter_map(|event| directory::listing_from(&event, now));
    let mut merged = directory::merge(listings);
    merged.truncate(MAX_LISTED);
    let checks =
        futures_util::future::join_all(merged.iter().map(|listing| confirmed(http, listing))).await;
    merged
        .into_iter()
        .zip(checks)
        .filter_map(|(listing, ok)| ok.then_some(listing))
        .collect()
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// A streamer from the shared list as the window shows it.
#[derive(Debug, Clone, Serialize)]
struct DirectoryView {
    #[serde(flatten)]
    listing: Listing,
    followed: bool,
    new: bool,
    /// The person hid its channel, game or a topic (В-320).
    hidden: bool,
}

/// Everyone who streams with SyrnykCast, live first; newcomers are marked so the list can
/// promote them.
#[tauri::command]
async fn directory(state: State<'_, Shared>, refresh: bool) -> Result<Vec<DirectoryView>, String> {
    let mut cache = state.directory.lock().await;
    let stale = cache
        .as_ref()
        .is_none_or(|(read, _)| refresh || read.elapsed() > DIRECTORY_FRESH);
    if stale {
        *cache = Some((std::time::Instant::now(), read_directory(&state.http).await));
    }
    let now = unix_now();
    let library = lock(&state.library).clone();
    let hidden = lock(&state.settings).hidden.clone();
    Ok(cache
        .as_ref()
        .map(|(_, list)| list.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|listing| DirectoryView {
            followed: library.get(&listing.site).is_some(),
            new: directory::is_new(&listing, now),
            hidden: hidden.hides(&listing),
            listing,
        })
        .collect())
}

/// Shows a channel page in the main window. The menu leads back to the list on a computer; on a
/// phone the Back gesture does.
#[tauri::command]
fn show_page(app: AppHandle, base: String, page: String) -> Result<(), String> {
    go_to(&app, &base, &page)
}

/// Opens a followed channel's page in the main window.
fn go_to(app: &AppHandle, base: &str, page: &str) -> Result<(), String> {
    let state = app.state::<Shared>();
    let (_, url) = page_of(&state, base, page)?;
    *lock(&state.current) = Some(base.to_owned());
    navigate_main(app, &url)?;
    #[cfg(desktop)]
    menu::refresh(app);
    Ok(())
}

fn navigate_main(app: &AppHandle, url: &tauri::Url) -> Result<(), String> {
    let window = app
        .get_webview_window(MAIN_WINDOW)
        .ok_or_else(|| "Вікно застосунку не знайдено.".to_owned())?;
    let state = app.state::<Shared>();
    if lock(&state.home).is_none()
        && let Ok(own) = window.url()
    {
        *lock(&state.home) = Some(own);
    }
    window
        .navigate(url.clone())
        .map_err(|error| error.to_string())
}

/// Returns the main window to the channel list.
#[cfg(desktop)]
fn show_list(app: &AppHandle) {
    let state = app.state::<Shared>();
    *lock(&state.current) = None;
    let home = lock(&state.home).clone();
    if let (Some(home), Some(window)) = (home, app.get_webview_window(MAIN_WINDOW))
        && let Err(error) = window.navigate(home)
    {
        eprintln!("could not return to the list: {error}");
    }
    menu::refresh(app);
}

/// Puts the link rules of [`links`] on a window: the warning page `/go` of the shown site opens
/// in the same window, and the address confirmed there opens in the system browser.
fn follow_links<'a>(
    builder: tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    app: &AppHandle,
    label: &str,
) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let tracker = Arc::new(Mutex::new(links::Tracker::default()));
    let (loads, windows) = (Arc::clone(&tracker), Arc::clone(&tracker));
    let (app, label) = (app.clone(), label.to_owned());
    let (new_app, new_label) = (app.clone(), label.clone());
    builder
        .on_page_load(move |_window, payload| {
            let mut tracker = lock(tracker.as_ref());
            match payload.event() {
                tauri::webview::PageLoadEvent::Started => tracker.shown(payload.url()),
                tauri::webview::PageLoadEvent::Finished => tracker.finished(),
            }
        })
        .on_navigation(move |url| {
            let decision = lock(loads.as_ref()).load(url, Instant::now());
            match decision {
                links::Load::Here => true,
                links::Load::Ignore => false,
                links::Load::Browser { back } => {
                    open_in_browser(&app, &label, url.clone(), back);
                    false
                }
            }
        })
        // Linux and other computers only: a phone's window loads such links itself, and the
        // rules above see them there.
        .on_new_window(move |url, _features| {
            let decision = lock(windows.as_ref()).new_window(&url, Instant::now());
            match decision {
                links::NewWindow::Here => show_here(&new_app, &new_label, url),
                links::NewWindow::Browser => open_in_browser(&new_app, &new_label, url, false),
                links::NewWindow::Ignore => {}
            }
            tauri::webview::NewWindowResponse::Deny
        })
}

/// Opens an address in the system browser. The window's own load is cancelled by the caller; the
/// work runs off the window's thread, which is busy deciding about that load.
fn open_in_browser(app: &AppHandle, label: &str, url: tauri::Url, back: bool) {
    let (app, label) = (app.clone(), label.to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = app.opener().open_url(url.as_str(), None::<&str>) {
            eprintln!("could not open the browser: {error}");
        }
        if back
            && let Some(window) = app.get_webview_window(&label)
            && let Err(error) = window.eval("history.back()")
        {
            eprintln!("could not leave the warning page: {error}");
        }
    });
}

/// Shows a page of the same site in the window that asked for a new one.
fn show_here(app: &AppHandle, label: &str, url: tauri::Url) {
    let (app, label) = (app.clone(), label.to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(window) = app.get_webview_window(&label)
            && let Err(error) = window.navigate(url)
        {
            eprintln!("could not show the page: {error}");
        }
    });
}

/// Window labels allow only letters, digits and a few signs, so the address is turned into one.
#[cfg(desktop)]
fn window_label(address: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in address.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("page-{hash:016x}")
}

/// Starts the app.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_unifiedpush::init())
        // Pages get no access to it: the app itself opens confirmed links (see `follow_links`).
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        );
    #[cfg(desktop)]
    let builder = builder.on_menu_event(|app, event| menu::chosen(app, event.id().as_ref()));
    let result = builder
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            let file = folder.join(LIBRARY_FILE);
            let (library, writable) = load(&file);
            let settings_file = folder.join(SETTINGS_FILE);
            let settings = std::fs::read_to_string(&settings_file)
                .map(|text| AppSettings::from_json(&text))
                .unwrap_or_default();
            let user_agent = settings.user_agent_string();
            let http = reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(REQUEST_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            app.manage(Shared {
                library: Mutex::new(library),
                writable,
                statuses: Mutex::new(HashMap::new()),
                watch: Mutex::new(LiveWatch::default()),
                current: Mutex::new(None),
                home: Mutex::new(None),
                directory: tokio::sync::Mutex::new(None),
                file,
                http,
                settings: Mutex::new(settings),
                settings_file,
                region_closed: std::sync::atomic::AtomicBool::new(is_russian_tag(&system_locale())),
            });
            // The main window is made here rather than from the config, so that it gets the link
            // rules too.
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == MAIN_WINDOW)
                .cloned()
                .ok_or("tauri.conf.json has no main window")?;
            let handle = app.handle();
            follow_links(
                tauri::WebviewWindowBuilder::from_config(handle, &config)?,
                handle,
                MAIN_WINDOW,
            )
            .build()?;
            if let Some(window) = app.get_webview_window(MAIN_WINDOW)
                && user_agent.is_some()
            {
                apply_user_agent(&window, user_agent);
            }
            #[cfg(desktop)]
            menu::refresh(app.handle());
            let handle = app.handle().clone();
            {
                let shared = app.state::<Shared>();
                let waiting: Vec<String> = lock(&shared.library)
                    .channels
                    .iter()
                    .filter(|channel| channel.notify && channel.source() == Source::SyrnykCast)
                    .map(|channel| channel.base.clone())
                    .collect();
                push::catch_up(&handle, &shared.http, waiting);
            }
            tauri::async_runtime::spawn(async move {
                let mut checks: u32 = 0;
                loop {
                    check_all(&handle, checks.is_multiple_of(INFO_EVERY_CHECKS)).await;
                    checks = checks.wrapping_add(1);
                    tokio::time::sleep(POLL_INTERVAL).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            channels,
            add_channel,
            remove_channel,
            set_notify,
            open_window,
            show_page,
            directory,
            app_settings,
            set_user_agent,
            set_hidden,
            set_region_closed,
            system_locale
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("SyrnykCast could not start: {error}");
        std::process::exit(1);
    }
}

mod links;
#[cfg(desktop)]
mod menu;
mod push;

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn window_labels_are_stable_and_safe() {
        let first = window_label("https://a.example.ua/");
        assert_eq!(first, window_label("https://a.example.ua/"));
        assert_ne!(first, window_label("https://a.example.ua/chat"));
        assert!(first.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }
    #[test]
    fn russian_system_languages_are_refused_and_belarusian_passes() {
        for tag in ["ru", "ru-RU", "ru_RU.UTF-8", "ru-BY", "ru_UA@euro", "RU"] {
            assert!(is_russian_tag(tag), "{tag}");
        }
        for tag in [
            "be",
            "be-BY",
            "be_BY@latin",
            "be-tarask",
            "be-Latn",
            "uk_UA.UTF-8",
            "en-US",
            "pl",
            "rue",
            "",
            "C",
        ] {
            assert!(!is_russian_tag(tag), "{tag}");
        }
    }
}
