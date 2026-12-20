//! Where links on a channel's pages lead inside the app (В-735).
//!
//! A SyrnykCast site sends every link to another site through its warning page `/go`, and a
//! browser opens that page in a new tab. The app has no tabs and no address bar, so the warning
//! shows in the window that asked for it, and the address the person confirms there opens in the
//! system browser. A link that asks for a new window and leads to another site (a trusted domain,
//! a donation page) opens in the system browser too. Every other load, such as signing in or a
//! player embedded in a page, goes on as before.
//!
//! Only the decisions live here; `lib.rs` puts them on the windows.

use std::time::{Duration, Instant};
use tauri::Url;

/// Path of the warning page on every SyrnykCast site.
const WARNING_PAGE: &str = "/go";

/// Shortest gap between two addresses one window hands to the browser, so that a page cannot
/// fill the screen with browser tabs.
const BROWSER_GAP: Duration = Duration::from_secs(2);

/// What a window does with a load it is about to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// The window loads it.
    Here,
    /// The window loads nothing and the system browser opens the address. With `back`, the
    /// window also leaves the warning page for the page before it.
    Browser { back: bool },
    /// Nothing happens.
    Ignore,
}

/// What happens to a link that asks for a new window (`target="_blank"`, `window.open`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewWindow {
    /// The same window shows it: it belongs to the site the window shows, as `/go` does.
    Here,
    /// The system browser opens it.
    Browser,
    /// Nothing happens.
    Ignore,
}

/// Follows the pages of one window.
#[derive(Debug, Default)]
pub struct Tracker {
    /// The page the window shows (its last committed load).
    shown: Option<Url>,
    /// The window shows the warning page of the site it showed before.
    on_warning: bool,
    /// The warning page of the shown site was asked for and has not appeared yet.
    warning_asked: Option<Url>,
    /// When this window last handed an address to the browser.
    last_browser: Option<Instant>,
}

impl Tracker {
    /// The window has started to show `url`.
    pub fn shown(&mut self, url: &Url) {
        self.on_warning = self
            .warning_asked
            .take()
            .is_some_and(|asked| asked.origin() == url.origin())
            && url.path() == WARNING_PAGE;
        self.shown = Some(url.clone());
    }

    /// A load has ended, finished or failed: a warning page asked for earlier will not appear.
    pub fn finished(&mut self) {
        self.warning_asked = None;
    }

    /// Decides about a load the window is about to start, the page itself or a frame in it.
    pub fn load(&mut self, url: &Url, now: Instant) -> Load {
        if !is_web(url) {
            return Load::Here;
        }
        if self.same_site(url) {
            if url.path() == WARNING_PAGE {
                self.warning_asked = Some(url.clone());
            }
            return Load::Here;
        }
        // Leaving the warning page: the person pressed «Відкрити», or the domain is trusted.
        let back = if self.on_warning {
            true
        // The warning page answered with a redirect: the site's owner allows this domain.
        } else if self.warning_asked.take().is_some() {
            false
        } else {
            return Load::Here;
        };
        if self.browser_allowed(now) {
            Load::Browser { back }
        } else {
            Load::Ignore
        }
    }

    /// Decides about a link that asks for a new window.
    pub fn new_window(&mut self, url: &Url, now: Instant) -> NewWindow {
        if !is_web(url) {
            NewWindow::Ignore
        } else if self.same_site(url) {
            NewWindow::Here
        } else if self.browser_allowed(now) {
            NewWindow::Browser
        } else {
            NewWindow::Ignore
        }
    }

    fn same_site(&self, url: &Url) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|shown| shown.origin() == url.origin())
    }

    fn browser_allowed(&mut self, now: Instant) -> bool {
        if self
            .last_browser
            .is_some_and(|last| now.saturating_duration_since(last) < BROWSER_GAP)
        {
            return false;
        }
        self.last_browser = Some(now);
        true
    }
}

/// Only web addresses leave the app; the app's own pages, frames made by a page and saved clips
/// (`about:`, `blob:`, `data:`) load as before.
fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        text.parse().unwrap()
    }

    const SITE: &str = "https://stream.example.ua";

    /// A window that shows the stream page of `SITE`.
    fn on_stream() -> Tracker {
        let mut tracker = Tracker::default();
        tracker.shown(&url(&format!("{SITE}/")));
        tracker
    }

    /// Opens the warning page the way a chat link does.
    fn open_warning(tracker: &mut Tracker, now: Instant) {
        let warning = url(&format!("{SITE}/go?m=12&i=0"));
        assert_eq!(tracker.new_window(&warning, now), NewWindow::Here);
        assert_eq!(tracker.load(&warning, now), Load::Here);
        tracker.shown(&warning);
    }

    #[test]
    fn the_confirmed_address_opens_in_the_browser_and_the_window_goes_back() {
        let now = Instant::now();
        let mut tracker = on_stream();
        open_warning(&mut tracker, now);
        let outside = url("https://uk.wikipedia.org/wiki/Сирник");
        assert_eq!(tracker.load(&outside, now), Load::Browser { back: true });
        // The window returns to the stream page.
        tracker.shown(&url(&format!("{SITE}/")));
        assert_eq!(
            tracker.load(&url("https://www.youtube-nocookie.com/embed/x"), now),
            Load::Here
        );
    }

    #[test]
    fn a_redirect_from_the_warning_page_opens_in_the_browser_without_going_back() {
        let now = Instant::now();
        let mut tracker = on_stream();
        let warning = url(&format!("{SITE}/go?u=https%3A%2F%2Fexample.org%2F"));
        assert_eq!(tracker.load(&warning, now), Load::Here);
        // The owner allows example.org, so the site answers with a redirect; the warning page
        // never appears and the stream page stays.
        assert_eq!(
            tracker.load(&url("https://example.org/"), now),
            Load::Browser { back: false }
        );
        assert_eq!(
            tracker.load(
                &url("https://player.twitch.tv/?channel=x"),
                now + BROWSER_GAP
            ),
            Load::Here
        );
    }

    #[test]
    fn sign_in_and_embedded_players_load_in_the_window() {
        let now = Instant::now();
        let mut tracker = on_stream();
        assert_eq!(
            tracker.load(&url("https://id.twitch.tv/oauth2/authorize?x=1"), now),
            Load::Here
        );
        assert_eq!(
            tracker.load(&url("https://www.youtube-nocookie.com/embed/x"), now),
            Load::Here
        );
        assert_eq!(
            tracker.load(&url(&format!("{SITE}/latency")), now),
            Load::Here
        );
        assert_eq!(
            tracker.load(&url("blob:https://stream.example.ua/1"), now),
            Load::Here
        );
        assert_eq!(tracker.load(&url("about:blank"), now), Load::Here);
    }

    #[test]
    fn new_windows_stay_on_the_site_or_go_to_the_browser() {
        let now = Instant::now();
        let mut tracker = on_stream();
        assert_eq!(
            tracker.new_window(&url(&format!("{SITE}/privacy")), now),
            NewWindow::Here
        );
        assert_eq!(
            tracker.new_window(&url("https://uk.wikipedia.org/"), now),
            NewWindow::Browser
        );
        assert_eq!(
            tracker.new_window(&url("mailto:a@example.ua"), now),
            NewWindow::Ignore
        );
        assert_eq!(
            tracker.new_window(&url("javascript:alert(1)"), now + BROWSER_GAP),
            NewWindow::Ignore
        );
        // The app's own list opens outside links in the browser too.
        let mut list = Tracker::default();
        list.shown(&url("tauri://localhost/index.html"));
        assert_eq!(
            list.new_window(&url("https://standforukraine.com/"), now),
            NewWindow::Browser
        );
    }

    #[test]
    fn a_warning_page_of_another_site_is_not_the_sites_own() {
        let now = Instant::now();
        let mut tracker = on_stream();
        // A sign-in page of another site happens to live at /go.
        assert_eq!(
            tracker.load(&url("https://other.example.ua/go"), now),
            Load::Here
        );
        tracker.shown(&url("https://other.example.ua/go"));
        assert_eq!(tracker.load(&url("https://example.org/"), now), Load::Here);
    }

    #[test]
    fn a_warning_page_that_failed_to_load_changes_nothing() {
        let now = Instant::now();
        let mut tracker = on_stream();
        assert_eq!(
            tracker.load(&url(&format!("{SITE}/go?m=1&i=0")), now),
            Load::Here
        );
        tracker.finished();
        assert_eq!(tracker.load(&url("https://example.org/"), now), Load::Here);
    }

    #[test]
    fn a_page_cannot_fill_the_screen_with_browser_tabs() {
        let now = Instant::now();
        let mut tracker = on_stream();
        let outside = url("https://example.org/");
        assert_eq!(tracker.new_window(&outside, now), NewWindow::Browser);
        assert_eq!(
            tracker.new_window(&outside, now + Duration::from_millis(500)),
            NewWindow::Ignore
        );
        open_warning(&mut tracker, now + Duration::from_secs(1));
        assert_eq!(
            tracker.load(&outside, now + Duration::from_millis(1500)),
            Load::Ignore
        );
        assert_eq!(
            tracker.load(&outside, now + BROWSER_GAP),
            Load::Browser { back: true }
        );
    }
}
