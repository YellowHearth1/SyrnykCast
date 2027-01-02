//! Which pages for OBS are open now, and where (В-757). A test alert that nobody sees has a plain reason:
//! the page is open nowhere. The panel says so next to the address of each page. The pages tell it
//! themselves over their connection; it lives in memory and ends with the connection.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// A page for OBS. `/scene` is one itself and says the parts it shows besides. The request player is not
/// here: it has a key of its own and tells about itself (`player_online`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    /// `/scene`
    Scene,
    /// `/alerts`
    Alerts,
    /// `/chat-overlay`
    Chat,
    /// `/goals-overlay`
    Goals,
    /// `/votes-overlay`
    Votes,
    /// `/emotes`
    Emotes,
    /// `/tts-overlay`
    Tts,
}

/// What one connection says of itself.
struct Open {
    address: IpAddr,
    obs: bool,
    pages: Vec<Page>,
}

/// Where a page is open. Only a count: an address is never shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Places {
    /// In OBS, on the server's home network or at the address of the person who asks.
    pub obs: u32,
    /// In OBS at another address. The pages are open to everyone, so it may be a stranger's.
    pub obs_elsewhere: u32,
    /// In an ordinary browser.
    pub browser: u32,
}

/// The pages that are open now.
#[derive(Default)]
pub struct ObsPages {
    open: Mutex<HashMap<u64, Open>>,
    next: AtomicU64,
}

impl ObsPages {
    /// Where each page is open, for a person at the address `asks`. Pages open nowhere are not there.
    #[must_use]
    pub fn seen_from(&self, asks: IpAddr) -> BTreeMap<Page, Places> {
        let asks = syrnyk_media::address_group(asks);
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let mut places: BTreeMap<Page, Places> = BTreeMap::new();
        for one in open.values() {
            let near = syrnyk_media::home_network(one.address)
                || syrnyk_media::address_group(one.address) == asks;
            for page in &one.pages {
                let places = places.entry(*page).or_default();
                match (one.obs, near) {
                    (true, true) => places.obs += 1,
                    (true, false) => places.obs_elsewhere += 1,
                    (false, _) => places.browser += 1,
                }
            }
        }
        places
    }
}

/// One connection, which may turn out to be a page for OBS. Forgotten when the connection ends.
pub(crate) struct Screen<'a> {
    pages: &'a ObsPages,
    id: u64,
    address: IpAddr,
}

impl<'a> Screen<'a> {
    pub(crate) fn new(pages: &'a ObsPages, address: IpAddr) -> Self {
        Self {
            pages,
            id: pages.next.fetch_add(1, Ordering::Relaxed),
            address,
        }
    }

    /// The page says what it shows; the last word counts.
    pub(crate) fn shows(&self, mut pages: Vec<Page>, obs: bool) {
        pages.sort_unstable();
        pages.dedup();
        pages.shrink_to_fit();
        let address = self.address;
        let open = Open {
            address,
            obs,
            pages,
        };
        self.pages
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(self.id, open);
    }
}

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        self.pages
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(obs: u32, obs_elsewhere: u32, browser: u32) -> Places {
        Places {
            obs,
            obs_elsewhere,
            browser,
        }
    }

    #[test]
    fn a_page_counts_where_it_is_open_until_its_connection_ends() {
        let pages = ObsPages::default();
        let home: IpAddr = "127.0.0.1".parse().unwrap();
        let (mine, other): (IpAddr, IpAddr) = (
            "192.0.2.10".parse().unwrap(),
            "198.51.100.7".parse().unwrap(),
        );
        let silent = Screen::new(&pages, home);
        assert!(pages.seen_from(mine).is_empty(), "a viewer says nothing");

        let scene = Screen::new(&pages, home);
        scene.shows(vec![Page::Scene], true);
        // The parts of the scene load one after another.
        scene.shows(vec![Page::Alerts, Page::Scene, Page::Alerts], true);
        let on_vps = Screen::new(&pages, mine);
        on_vps.shows(vec![Page::Alerts], true);
        let stranger = Screen::new(&pages, other);
        stranger.shows(vec![Page::Alerts], true);
        let browser = Screen::new(&pages, mine);
        browser.shows(vec![Page::Chat], false);

        let seen = pages.seen_from(mine);
        assert_eq!(seen[&Page::Alerts], places(2, 1, 0));
        assert_eq!(seen[&Page::Scene], places(1, 0, 0));
        assert_eq!(seen[&Page::Chat], places(0, 0, 1));
        assert_eq!(seen.get(&Page::Tts), None);

        drop((scene, silent, on_vps, browser));
        let left = pages.seen_from(mine);
        assert_eq!(left.len(), 1);
        assert_eq!(left[&Page::Alerts], places(0, 1, 0));
    }

    #[test]
    fn one_home_on_ipv6_is_one_network() {
        let pages = ObsPages::default();
        let obs = Screen::new(&pages, "2001:db8:1:2::aa".parse().unwrap());
        obs.shows(vec![Page::Goals], true);
        let seen = pages.seen_from("2001:db8:1:2::bb".parse().unwrap());
        assert_eq!(seen[&Page::Goals], places(1, 0, 0));
    }
}
