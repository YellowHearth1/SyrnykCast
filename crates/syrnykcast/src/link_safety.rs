//! Links in chat messages (В-712): what each link may do on the page, the queue entry for staff
//! when one looks suspicious, and the owner's «Дозволені» and «Заблоковані» domains.
//!
//! The rules themselves are in [`syrnyk_core::link_safety`]; nothing here asks another service.
//! Messages from Twitch and YouTube pass the same check as the site's own. Sites on the list of
//! blocked sites that comes with the program (В-736) are blocked like the owner's «Заблоковані».

use crate::app::{App, AppError};
use crate::chat::ChatView;
use crate::filter_queue::{self, Catch, CatchReason};
use serde::Serialize;
use syrnyk_core::blocked_sites::BlockedSites;
use syrnyk_core::chat::ChatMessage;
use syrnyk_core::filter::WordAction;
use syrnyk_core::link_safety::{self, Concern, DomainLists, Verdict};

/// Setting key of the owner's lists.
const KEY: &str = "link_domains";

/// One link of a message as the page may show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkView {
    /// The link as written; the page matches it in the text.
    pub url: String,
    /// The real domain the link leads to.
    pub host: String,
    /// What the page does with it.
    pub verdict: Verdict,
    /// Why it is suspicious or blocked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub concerns: Vec<Concern>,
    /// The warning page that opens an outside link; absent for trusted and unclickable links.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub go: Option<String>,
}

/// The owner's lists.
///
/// # Errors
/// Fails when the database fails.
pub async fn lists(app: &App) -> Result<DomainLists, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Stores the owner's lists, already cleaned.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_lists(app: &App, lists: &DomainLists) -> Result<(), AppError> {
    app.save_setting(KEY, lists).await
}

/// The list of blocked sites this version of the program carries (В-736); tests give their own.
#[must_use]
pub fn blocked_sites(app: &App) -> &BlockedSites {
    app.endpoints
        .blocked_sites
        .as_ref()
        .unwrap_or_else(|| BlockedSites::built_in())
}

/// The site's own domain, always trusted.
#[must_use]
pub fn own_host(app: &App) -> String {
    app.config
        .base_url
        .host_str()
        .unwrap_or_default()
        .to_owned()
}

/// Every link of a message with what the page may do with it. `message_id` names the message
/// the warning page reads the address from, so that page never redirects anywhere it is told.
#[must_use]
pub fn views(
    text: &str,
    message_id: &str,
    lists: &DomainLists,
    own_host: &str,
    sites: &BlockedSites,
) -> Vec<LinkView> {
    link_safety::find_links(text)
        .into_iter()
        .enumerate()
        .map(|(index, url)| {
            let found = link_safety::check_with(&url, lists, own_host, sites);
            let go = (found.verdict == Verdict::Outside)
                .then(|| format!("/go?m={message_id}&i={index}"));
            LinkView {
                url: found.url,
                host: found.host,
                verdict: found.verdict,
                concerns: found.concerns,
                go,
            }
        })
        .collect()
}

/// Puts the links into chat messages; notices and stickers carry none.
///
/// # Errors
/// Fails when the database fails.
pub async fn annotate(app: &App, messages: &mut [ChatView]) -> Result<(), AppError> {
    if messages.iter().all(|view| !view.text.contains(':')) {
        return Ok(());
    }
    let lists = lists(app).await?;
    let own = own_host(app);
    for view in messages
        .iter_mut()
        .filter(|view| view.notice.is_none() && view.sticker.is_none())
    {
        view.links = views(&view.text, &view.id, &lists, &own, blocked_sites(app));
    }
    Ok(())
}

/// Whether the page shows this link as a warning instead of a link.
#[must_use]
pub const fn unclickable(verdict: Verdict) -> bool {
    matches!(verdict, Verdict::Suspicious | Verdict::Blocked)
}

/// Short codes of a link's concerns for the staff queue, such as `looks_like:reddit.com`.
fn concern_codes(link: &LinkView) -> Vec<String> {
    link.concerns
        .iter()
        .map(|concern| match concern {
            Concern::LooksLike { domain } => format!("looks_like:{domain}"),
            Concern::Scheme { scheme } => format!("scheme:{scheme}"),
            other => serde_json::to_value(other)
                .ok()
                .and_then(|value| value["kind"].as_str().map(str::to_owned))
                .unwrap_or_default(),
        })
        .collect()
}

/// Gives staff a queue entry when a message carries a suspicious or blocked link. The message
/// stays in chat; only its link is not clickable.
///
/// # Errors
/// Fails when the database fails.
pub async fn queue_if_suspicious(
    app: &App,
    message: &ChatMessage,
    view: &ChatView,
) -> Result<(), AppError> {
    let mut rules = Vec::new();
    for link in view.links.iter().filter(|link| unclickable(link.verdict)) {
        let host = if link.host.is_empty() {
            link.url.chars().take(40).collect()
        } else {
            link.host.clone()
        };
        rules.push(host);
        rules.extend(concern_codes(link));
    }
    if rules.is_empty() {
        return Ok(());
    }
    rules.dedup();
    filter_queue::record(
        app,
        Catch {
            platform: message.platform,
            account_id: message.author.platform_user_id.clone(),
            person_id: message.author.person_id.clone(),
            author_name: message.author.display_name.clone(),
            text: view.text.clone(),
            reason: CatchReason::Link,
            rules,
            action: WordAction::Allow,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_links_get_the_warning_page_and_suspicious_ones_none() {
        let lists = DomainLists {
            allowed: vec!["example.org".into()],
            blocked: vec!["bad.example".into()],
        };
        let found = views(
            "див https://uk.wikipedia.org/wiki/A https://redditt.com/x https://example.org/y https://bad.example/z javascript:alert(1)",
            "m1",
            &lists,
            "stream.example.ua",
            &BlockedSites::default(),
        );
        let summary: Vec<(Verdict, Option<&str>)> = found
            .iter()
            .map(|link| (link.verdict, link.go.as_deref()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (Verdict::Outside, Some("/go?m=m1&i=0")),
                (Verdict::Suspicious, None),
                (Verdict::Allowed, None),
                (Verdict::Blocked, None),
                (Verdict::Suspicious, None),
            ]
        );
        assert_eq!(
            concern_codes(&found[1]),
            vec!["looks_like:reddit.com".to_owned()]
        );
        assert_eq!(
            concern_codes(&found[4]),
            vec!["scheme:javascript".to_owned()]
        );
    }
}
