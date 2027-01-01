//! Notices that the site got another address and lists what still knows the old one (В-753).
//!
//! Sign-in services send people back only to an address written down on their side, donation services
//! call the one the owner once pasted there, and OBS opens its sources where it was told to. After a
//! change of the domain all of them stand still without a word. The site cannot change them, but it knows
//! which of them it uses, so the panel lists exactly those with the new addresses, until the owner ticks
//! them off. Nothing is sent anywhere. On the owner's press the site also asks at both addresses who answers
//! there, so a name that leads elsewhere is seen before viewers find out.

use crate::app::{App, AppError};
use crate::lifecycle::RUN;
use crate::netguard::{check_public_url, is_public_ip, read_json};
use crate::oauth;
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;
use url::Url;

/// The address the site had at its last start.
const SEEN_KEY: &str = "site_address";
/// The change the owner has not finished yet.
const CHANGE_KEY: &str = "site_address_change";
/// Services whose sign-in needs no address written down on their side.
const NO_REGISTRATION: &[&str] = &["steam"];

/// The site moved to another address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The old address.
    pub from: String,
    /// When the site first started at the new one, Unix milliseconds.
    pub at: i64,
    /// What the owner ticked off, by [`Item::id`].
    #[serde(default)]
    pub done: Vec<String>,
}

/// What an address is for; the page words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The address a sign-in service sends people back to.
    SignIn,
    /// The address a donation service calls.
    Webhook,
    /// Where OBS sends the broadcast.
    Obs,
    /// Browser sources in OBS.
    Overlays,
    /// Programs with a token of this site, such as `RustTheater`.
    Programs,
    /// Pages of other sites with the player.
    Embeds,
}

/// One place outside the site that keeps its address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// Stable name for the tick.
    pub id: String,
    /// What it is.
    pub kind: Kind,
    /// Name of the service; empty when the kind says it all.
    pub title: String,
    /// The address to put there.
    pub address: String,
    /// Ticked off by the owner.
    pub done: bool,
}

/// A change and what is left to do about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
    /// The old address.
    pub from: String,
    /// The new address.
    pub to: String,
    /// When it changed.
    pub at: i64,
    /// Where the old address still has to be replaced.
    pub items: Vec<Item>,
}

/// The unfinished change after a start at `now_at`, when the site was last seen at `seen`.
fn after_start(seen: &str, now_at: &str, change: Option<Change>, at: i64) -> Option<Change> {
    if seen == now_at {
        return change;
    }
    // Services the owner did not get to still know the first address, not the one in between.
    let from = change.map_or_else(|| seen.to_owned(), |change| change.from);
    (from != now_at).then(|| Change {
        from,
        at,
        done: Vec::new(),
    })
}

/// Compares the address with the one of the last start. A site that only this computer can open has no
/// address anybody else could know.
///
/// # Errors
/// Fails on database errors.
pub async fn note(app: &App) -> Result<(), AppError> {
    if app.config.is_local_development() {
        return Ok(());
    }
    let now_at = app.config.origin();
    let seen: Option<String> = app.load_setting(SEEN_KEY).await?;
    if seen.as_ref() == Some(&now_at) {
        return Ok(());
    }
    if let Some(seen) = seen {
        let change = after_start(&seen, &now_at, load(app).await?, now_ms());
        if change.is_some() {
            tracing::info!(from = %seen, to = %now_at, "the site has another address; the panel lists what to update");
        }
        app.save_setting(CHANGE_KEY, &change).await?;
    }
    app.save_setting(SEEN_KEY, &now_at).await
}

async fn load(app: &App) -> Result<Option<Change>, AppError> {
    Ok(app
        .load_setting::<Option<Change>>(CHANGE_KEY)
        .await?
        .flatten())
}

/// Whether the owner still has a change of the address to finish.
///
/// # Errors
/// Fails on database errors.
pub async fn unfinished(app: &App) -> Result<bool, AppError> {
    Ok(load(app).await?.is_some())
}

/// The unfinished change with every place this site uses that keeps an address.
///
/// # Errors
/// Fails on database errors.
pub async fn view(app: &App) -> Result<Option<View>, AppError> {
    let Some(change) = load(app).await? else {
        return Ok(None);
    };
    let mut items = Vec::new();
    let mut add = |id: String, kind: Kind, title: &str, address: String| {
        let done = change.done.contains(&id);
        items.push(Item {
            id,
            kind,
            title: title.to_owned(),
            address,
            done,
        });
    };
    for (id, title) in oauth::PROVIDERS {
        let used = !NO_REGISTRATION.contains(id)
            && oauth::provider_keys(app, id)
                .await?
                .is_some_and(|keys| !keys.client_id.is_empty());
        if used {
            let address = oauth::redirect_uri(app, id);
            add(format!("sign-in-{id}"), Kind::SignIn, title, address);
        }
    }
    let to = app.config.origin();
    for (id, title, used, address) in [
        {
            let setup = crate::donatello::callback_setup(app, &to).await?;
            ("donatello", "Donatello", setup.enabled, setup.url)
        },
        {
            let setup = crate::kofi::setup(app, &to).await?;
            ("kofi", "Ko-fi", setup.enabled, setup.url)
        },
        {
            let setup = crate::buy_me_a_coffee::setup(app, &to).await?;
            (
                "buy-me-a-coffee",
                "Buy Me a Coffee",
                setup.enabled,
                setup.url,
            )
        },
        {
            let setup = crate::patreon::setup(app, &to).await?;
            ("patreon", "Patreon", setup.enabled, setup.url)
        },
    ] {
        if used {
            add(format!("webhook-{id}"), Kind::Webhook, title, address);
        }
    }
    add("obs".into(), Kind::Obs, "", app.config.absolute("/whip"));
    add(
        "overlays".into(),
        Kind::Overlays,
        "",
        app.config.absolute("/scene"),
    );
    if crate::app_tokens::any(app).await? {
        add("programs".into(), Kind::Programs, "", to.clone());
    }
    if !app.site().embed_sites.is_empty() {
        add(
            "embeds".into(),
            Kind::Embeds,
            "",
            app.config.absolute("/embed"),
        );
    }
    Ok(Some(View {
        from: change.from,
        to,
        at: change.at,
        items,
    }))
}

/// Ticks one place off, or takes the tick back. An unknown name changes nothing.
///
/// # Errors
/// Fails on database errors.
pub async fn tick(app: &App, id: &str, done: bool) -> Result<(), AppError> {
    let known = view(app)
        .await?
        .is_some_and(|view| view.items.iter().any(|item| item.id == id));
    let Some(mut change) = load(app).await?.filter(|_| known) else {
        return Ok(());
    };
    change.done.retain(|one| one != id);
    if done {
        change.done.push(id.to_owned());
    }
    app.save_setting(CHANGE_KEY, &Some(change)).await
}

/// The owner has finished; the list goes away for good.
///
/// # Errors
/// Fails on database errors.
pub async fn finish(app: &App) -> Result<(), AppError> {
    app.save_setting(CHANGE_KEY, &None::<Change>).await
}

/// What answers at one of the site's addresses, as this computer sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// This very server, perhaps after a redirect.
    Here,
    /// Another site, or another server of the same site.
    Elsewhere,
    /// The name leads nowhere: no record, or the record is too new.
    NoName,
    /// The name leads into a home network, where nobody comes from outside.
    Home,
    /// The certificate is missing, too old or somebody else's.
    Certificate,
    /// Nothing answered. Some routers do not let a computer behind them come in by its own outside address.
    Silent,
}

/// Who answers at the two addresses after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Reach {
    /// The new address.
    pub to: Answer,
    /// The old one, which should lead to the new one.
    pub from: Answer,
}

/// Asks at the new address and at the old one who answers there.
///
/// # Errors
/// Fails on database errors.
pub async fn reach(app: &App) -> Result<Option<Reach>, AppError> {
    let Some(change) = load(app).await? else {
        return Ok(None);
    };
    let (to, from) = tokio::join!(
        who_answers(app, app.config.base_url.clone()),
        who_answers(app, Url::parse(&change.from).ok())
    );
    Ok(Some(Reach { to, from }))
}

/// Who answers at a public address; the guarded client goes nowhere else.
async fn who_answers(app: &App, origin: impl Into<Option<Url>>) -> Answer {
    let Some(origin) = origin.into().filter(|url| check_public_url(url).is_ok()) else {
        return Answer::Home;
    };
    let host = origin.host_str().unwrap_or_default().to_owned();
    match tokio::net::lookup_host((host, 443)).await {
        Err(_) => return Answer::NoName,
        Ok(mut found) => {
            if !found.any(|address| is_public_ip(address.ip())) {
                return Answer::Home;
            }
        }
    }
    ask(app.guarded.inner(), &origin).await
}

/// Reads the site's state at `origin`. Every start of the server has a name of its own there, so another
/// site behind the same name is told apart from this one.
pub async fn ask(client: &reqwest::Client, origin: &Url) -> Answer {
    #[derive(Deserialize)]
    struct Status {
        run: String,
    }
    let Ok(url) = origin.join("/api/v1/status") else {
        return Answer::Elsewhere;
    };
    match client.get(url).send().await {
        Ok(response) => match read_json::<Status>(response).await {
            Ok(status) if status.run == RUN.as_str() => Answer::Here,
            _ => Answer::Elsewhere,
        },
        Err(error) if speaks_of_certificate(&error) => Answer::Certificate,
        Err(_) => Answer::Silent,
    }
}

/// The client hides why a connection failed deep inside; a refused certificate is told apart by its words.
fn speaks_of_certificate(error: &(dyn std::error::Error + 'static)) -> bool {
    std::iter::successors(Some(error), |error| error.source())
        .any(|error| error.to_string().contains("certificate"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "https://old.example.ua";
    const NEW: &str = "https://stream.example.ua";

    #[test]
    fn a_new_address_is_noticed_once_and_a_return_forgets_it() {
        assert_eq!(after_start(NEW, NEW, None, 1), None);
        let moved = after_start(OLD, NEW, None, 5);
        assert_eq!(
            moved,
            Some(Change {
                from: OLD.into(),
                at: 5,
                done: Vec::new()
            })
        );
        // The next start keeps what was ticked off.
        let mut ticked = moved.clone().unwrap();
        ticked.done.push("obs".into());
        assert_eq!(
            after_start(NEW, NEW, Some(ticked.clone()), 9),
            Some(ticked.clone())
        );
        // Another change begins the list anew: the services know the first address still.
        let third = after_start(NEW, "https://third.example.ua", Some(ticked), 12).unwrap();
        assert_eq!((third.from.as_str(), third.done.len()), (OLD, 0));
        assert_eq!(after_start(NEW, OLD, moved, 20), None);
    }
}
