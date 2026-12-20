//! «Друзі каналу» (В-127…В-129, docs/CLIPS.md): streamers and authors of open projects the
//! channel knows. The first message such a person writes during a stream shows a card with their
//! links in the site's chat. A friend is matched by the account's stable id on its platform,
//! never by name, or anybody could take another person's card.

use crate::chat::Platform;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Most friends of one channel.
pub const MAX_FRIENDS: usize = 100;
/// Longest description, in characters.
pub const MAX_DESCRIPTION_CHARS: usize = 200;
/// Most links on one card.
pub const MAX_LINKS: usize = 3;
/// Longest link, in characters.
pub const MAX_LINK_CHARS: usize = 300;
/// Longest name on the card.
pub const MAX_NAME_CHARS: usize = 60;

/// Who the friend is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Streams somewhere.
    #[default]
    Streamer,
    /// Makes an open project.
    Author,
}

/// One friend of the channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    /// Where the account is.
    pub platform: Platform,
    /// The account's stable id there: the person id on this site, the user id on Twitch or
    /// YouTube. Never a name.
    pub platform_user_id: String,
    /// Name on the card.
    pub name: String,
    /// Streamer or author.
    #[serde(default)]
    pub kind: Kind,
    /// A line about them, written by the streamer.
    #[serde(default)]
    pub description: String,
    /// Their channel, repository or site.
    #[serde(default)]
    pub links: Vec<String>,
    /// The card shows only while this is on.
    #[serde(default = "on")]
    pub enabled: bool,
    /// For a Twitch friend: the bot also gives a Twitch shoutout with the first message.
    #[serde(default = "on")]
    pub shoutout: bool,
}

const fn on() -> bool {
    true
}

/// What the site's chat shows under the friend's first message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    /// Name.
    pub name: String,
    /// Streamer or author.
    pub kind: Kind,
    /// The streamer's line.
    pub description: String,
    /// Links.
    pub links: Vec<String>,
}

impl Friend {
    /// The card of this friend.
    #[must_use]
    pub fn card(&self) -> Card {
        Card {
            name: self.name.clone(),
            kind: self.kind,
            description: self.description.clone(),
            links: self.links.clone(),
        }
    }

    /// The key that says the card was already shown this stream.
    #[must_use]
    pub fn key(&self) -> String {
        account_key(self.platform, &self.platform_user_id)
    }
}

/// The key of one account on one platform.
#[must_use]
pub fn account_key(platform: Platform, platform_user_id: &str) -> String {
    format!("{}:{platform_user_id}", platform.as_str())
}

/// Why a list cannot be kept.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FriendError {
    /// More than [`MAX_FRIENDS`].
    #[error("Друзів може бути щонайбільше {MAX_FRIENDS}.")]
    TooMany,
    /// No account id.
    #[error("У «{0}» немає ідентифікатора акаунта. Додайте людину з чату.")]
    NoAccount(String),
    /// The same account twice.
    #[error("«{0}» уже є в списку.")]
    Twice(String),
    /// Name empty or too long.
    #[error("Ім'я має бути від 1 до {MAX_NAME_CHARS} символів.")]
    BadName,
    /// Description too long.
    #[error("Опис «{0}» задовгий: щонайбільше {MAX_DESCRIPTION_CHARS} символів.")]
    LongDescription(String),
    /// Too many links, or a link that is not an `https` address.
    #[error("У «{0}» може бути до {MAX_LINKS} посилань, і кожне має починатися з https://.")]
    BadLink(String),
}

/// Checks a list and trims its text.
///
/// # Errors
/// Names the first friend that cannot be kept.
pub fn normalize(list: Vec<Friend>) -> Result<Vec<Friend>, FriendError> {
    if list.len() > MAX_FRIENDS {
        return Err(FriendError::TooMany);
    }
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::with_capacity(list.len());
    for mut friend in list {
        friend.name = friend.name.trim().to_owned();
        friend.platform_user_id = friend.platform_user_id.trim().to_owned();
        friend.description = friend.description.trim().to_owned();
        let count = friend.name.chars().count();
        if count == 0 || count > MAX_NAME_CHARS {
            return Err(FriendError::BadName);
        }
        if friend.platform_user_id.is_empty() {
            return Err(FriendError::NoAccount(friend.name));
        }
        if !seen.insert(friend.key()) {
            return Err(FriendError::Twice(friend.name));
        }
        if friend.description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(FriendError::LongDescription(friend.name));
        }
        friend.links = friend
            .links
            .iter()
            .map(|link| link.trim().to_owned())
            .filter(|link| !link.is_empty())
            .collect();
        let bad = friend.links.len() > MAX_LINKS
            || friend
                .links
                .iter()
                .any(|link| link.chars().count() > MAX_LINK_CHARS || !is_https(link));
        if bad {
            return Err(FriendError::BadLink(friend.name));
        }
        kept.push(friend);
    }
    Ok(kept)
}

/// Whether a link is a plain `https` address with a host: no other scheme, no spaces, nothing a
/// page could read as markup.
fn is_https(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && !host.contains('@')
        && link
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && !matches!(c, '<' | '>' | '"' | '\\'))
}

/// The enabled friend behind an account, if any.
#[must_use]
pub fn find<'a>(
    list: &'a [Friend],
    platform: Platform,
    platform_user_id: &str,
) -> Option<&'a Friend> {
    list.iter().find(|friend| {
        friend.enabled && friend.platform == platform && friend.platform_user_id == platform_user_id
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friend(name: &str, id: &str) -> Friend {
        Friend {
            platform: Platform::Twitch,
            platform_user_id: id.into(),
            name: name.into(),
            kind: Kind::Streamer,
            description: String::new(),
            links: vec!["https://twitch.tv/olena".into()],
            enabled: true,
            shoutout: true,
        }
    }

    #[test]
    fn a_friend_is_found_by_account_not_by_name() {
        let mut list = vec![friend("Олена", "1001")];
        assert!(find(&list, Platform::Twitch, "1001").is_some());
        assert!(find(&list, Platform::Twitch, "Олена").is_none());
        assert!(find(&list, Platform::YouTube, "1001").is_none());
        list[0].enabled = false;
        assert!(find(&list, Platform::Twitch, "1001").is_none());
    }

    #[test]
    fn the_list_is_checked() {
        assert_eq!(
            normalize(vec![friend("Олена", "1"), friend("Ще Олена", " 1 ")]),
            Err(FriendError::Twice("Ще Олена".into()))
        );
        assert_eq!(
            normalize(vec![friend("Олена", " ")]),
            Err(FriendError::NoAccount("Олена".into()))
        );
        let mut plain = friend("Тарас", "2");
        plain.links = vec!["http://example.com".into()];
        assert_eq!(
            normalize(vec![plain]),
            Err(FriendError::BadLink("Тарас".into()))
        );
        let mut script = friend("Тарас", "2");
        script.links = vec!["javascript:alert(1)".into()];
        assert!(normalize(vec![script]).is_err());
        for wrong in [
            "https://",
            "https:///path",
            "https://user@evil.example",
            "https://a b",
        ] {
            assert!(!is_https(wrong), "{wrong}");
        }
        assert!(is_https(
            "https://github.com/olena/project?tab=readme#start"
        ));
        let mut fine = friend("  Тарас ", "2");
        fine.links.push("  ".into());
        let kept = normalize(vec![fine]).unwrap();
        assert_eq!(kept[0].name, "Тарас");
        assert_eq!(kept[0].links.len(), 1);
    }
}
