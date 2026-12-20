//! The menu bar on a computer: the way back to the list, and every followed channel one click away,
//! the ones on air first. It does the job of a streaming site's sidebar while a channel page fills
//! the window.

use super::{MAIN_WINDOW, Shared, go_to, lock, open_window_for, page_of, show_list};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, Wry};

const HOME: &str = "home";
const WATCH: &str = "watch";
const CHAT: &str = "chat";
const MINI: &str = "mini";
const STUDIO: &str = "studio";
const RELOAD: &str = "reload";
const CHANNEL: &str = "channel:";

struct Words {
    channels: &'static str,
    list: &'static str,
    page: &'static str,
    watch: &'static str,
    chat: &'static str,
    mini: &'static str,
    studio: &'static str,
    reload: &'static str,
    viewers: &'static str,
}

/// Menu words follow the system language; muscovite and Belarusian systems get Ukrainian.
fn words() -> Words {
    let language = std::env::var("LANGUAGE")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default()
        .to_lowercase();
    if language.starts_with("en") {
        Words {
            channels: "Channels",
            list: "All channels",
            page: "Stream",
            watch: "Watch",
            chat: "Pop out chat",
            mini: "Mini window on top",
            studio: "Studio",
            reload: "Reload page",
            viewers: "watching",
        }
    } else {
        Words {
            channels: "Канали",
            list: "Усі канали",
            page: "Етер",
            watch: "Дивитися",
            chat: "Чат окремо",
            mini: "Міні-вікно поверх інших",
            studio: "Студія",
            reload: "Оновити сторінку",
            viewers: "дивляться",
        }
    }
}

fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let words = words();
    let state = app.state::<Shared>();
    let mut channels = lock(&state.library).channels.clone();
    let statuses = lock(&state.statuses).clone();
    let open = lock(&state.current).is_some();
    let live = |base: &str| statuses.get(base).filter(|state| state.live);
    channels.sort_by_key(|channel| {
        std::cmp::Reverse(live(&channel.base).map_or(0, |state| u64::from(state.viewers) + 1))
    });
    let list = Submenu::new(app, words.channels, true)?;
    list.append(&MenuItem::with_id(
        app,
        HOME,
        words.list,
        true,
        Some("Alt+Home"),
    )?)?;
    list.append(&PredefinedMenuItem::separator(app)?)?;
    for channel in &channels {
        let label = match live(&channel.base) {
            Some(state) => format!("● {} · {} {}", channel.name, state.viewers, words.viewers),
            None => channel.name.clone(),
        };
        let id = format!("{CHANNEL}{}", channel.base);
        list.append(&MenuItem::with_id(app, id, label, true, None::<&str>)?)?;
    }
    let page = Submenu::with_items(
        app,
        words.page,
        open,
        &[
            &MenuItem::with_id(app, WATCH, words.watch, open, None::<&str>)?,
            &MenuItem::with_id(app, CHAT, words.chat, open, None::<&str>)?,
            &MenuItem::with_id(app, MINI, words.mini, open, None::<&str>)?,
            &MenuItem::with_id(app, STUDIO, words.studio, open, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, RELOAD, words.reload, open, Some("F5"))?,
        ],
    )?;
    Menu::with_items(app, &[&list, &page])
}

/// Rebuilds the menu, for example when a stream starts.
pub(crate) fn refresh(app: &AppHandle) {
    let built = build(app);
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    match built.and_then(|menu| window.set_menu(menu)) {
        Ok(_) => {}
        Err(error) => eprintln!("could not update the menu: {error}"),
    }
}

/// Carries out a menu choice.
pub(crate) fn chosen(app: &AppHandle, id: &str) {
    let current = lock(&app.state::<Shared>().current).clone();
    let result = match (id, current) {
        (HOME, _) => {
            show_list(app);
            Ok(())
        }
        (WATCH | STUDIO, Some(base)) => go_to(app, &base, id),
        (CHAT | MINI, Some(base)) => page_of(&app.state::<Shared>(), &base, id)
            .and_then(|(name, url)| open_window_for(app, &name, &url, id)),
        (RELOAD, Some(_)) => app
            .get_webview_window(MAIN_WINDOW)
            .map_or(Ok(()), |window| {
                window.reload().map_err(|error| error.to_string())
            }),
        (other, _) => match other.strip_prefix(CHANNEL) {
            Some(base) => go_to(app, base, WATCH),
            None => Ok(()),
        },
    };
    if let Err(error) = result {
        eprintln!("{error}");
    }
}
