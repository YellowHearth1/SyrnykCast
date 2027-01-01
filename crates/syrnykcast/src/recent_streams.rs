//! «Нещодавні етери» in the Studio: the titles and games of the latest broadcasts, so a streamer
//! who returns to the same series does not type them again.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};

const KEY: &str = "recent_streams";
/// Broadcasts remembered.
const KEPT: usize = 8;

/// What a broadcast was called and what was played.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentStream {
    /// Title.
    pub title: String,
    /// Game or category, possibly empty.
    pub game: String,
    /// Link for the game, by which its card is found again.
    pub game_url: String,
}

/// Puts `stream` first; the same title with the same game stays in the list once.
fn put_first(mut list: Vec<RecentStream>, stream: RecentStream) -> Vec<RecentStream> {
    list.retain(|known| known.title != stream.title || known.game != stream.game);
    list.insert(0, stream);
    list.truncate(KEPT);
    list
}

/// The latest broadcasts, the newest first.
///
/// # Errors
/// Fails on database errors.
pub async fn list(app: &App) -> Result<Vec<RecentStream>, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Remembers the broadcast that begins now. Only a convenience: a failure is logged and the
/// broadcast goes on.
pub async fn remember(app: &App) {
    let site = app.site();
    let stream = RecentStream {
        title: site.stream_title.clone(),
        game: site.game_title.clone(),
        game_url: site.game_url.clone(),
    };
    let saved = async {
        let list = put_first(list(app).await?, stream);
        app.save_setting(KEY, &list).await
    };
    if let Err(error) = saved.await {
        tracing::warn!(%error, "could not remember the title of the broadcast");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(title: &str, game: &str) -> RecentStream {
        RecentStream {
            title: title.into(),
            game: game.into(),
            game_url: String::new(),
        }
    }

    #[test]
    fn the_newest_comes_first_once_and_the_list_stays_short() {
        let mut list = Vec::new();
        for number in 0..20 {
            list = put_first(list, stream(&format!("Етер {number}"), "Гра"));
        }
        assert_eq!(list.len(), KEPT);
        list = put_first(list, stream("Етер 15", "Гра"));
        assert_eq!(list.len(), KEPT);
        assert_eq!(list[0].title, "Етер 15");
        assert_eq!(list.iter().filter(|s| s.title == "Етер 15").count(), 1);
        // The same title with another game is another entry.
        list = put_first(list, stream("Етер 15", "Інша гра"));
        assert_eq!(list.iter().filter(|s| s.title == "Етер 15").count(), 2);
    }
}
