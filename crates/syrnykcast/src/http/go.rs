//! The big warning in front of outside links (В-712, В-735), and the owner's «Дозволені» and
//! «Заблоковані» domains.
//!
//! The page is not an open redirect. It takes either a message id and the number of a link in it,
//! and reads the address from the stored message, or an address that the owner wrote into the
//! channel's own texts (description, panels, social links, chat rules). Either way the address is
//! checked again with the current lists. Only a domain the owner allows is opened at once; for
//! any other the person reads the real domain and clicks «Відкрити». A deleted or hidden message
//! opens nothing.
//!
//! Trust in a domain («Довіряти цьому домену») is kept in the person's browser only (`web/assets/trusted-domains.js`); the server never
//! learns which domains someone trusts.

use super::{ApiError, ApiResult, require_owner};
use crate::app::App;
use crate::link_safety::{blocked_sites, lists, own_host, save_lists};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use quick_xml::escape::escape;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::link_safety::{
    self, Concern, DomainLists, KNOWN_DOMAINS, MAX_LINKS, MAX_URL_CHARS, SHORTENERS, Verdict,
};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/go", get(go_page)).route(
        "/api/v1/admin/link-domains",
        get(domain_lists).put(save_domain_lists),
    )
}

#[derive(Debug, Deserialize)]
struct GoQuery {
    #[serde(default)]
    m: String,
    #[serde(default)]
    i: usize,
    /// An address from the channel's own texts, used instead of `m` and `i`.
    #[serde(default)]
    u: String,
}

/// Language of the page: English when the browser prefers it, Ukrainian otherwise.
fn english(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .is_some_and(|first| first.trim().to_ascii_lowercase().starts_with("en"))
}

/// One concern in plain words.
fn concern_text(concern: &Concern, en: bool) -> String {
    match (concern, en) {
        (Concern::LooksLike { domain }, false) => {
            format!("Адреса схожа на {domain}, але це інший сайт: шахраї змінюють одну-дві літери.")
        }
        (Concern::LooksLike { domain }, true) => format!(
            "The address looks like {domain}, but it is a different site: scammers change a letter or two."
        ),
        (Concern::MixedScripts, false) => {
            "У назві змішано літери різних абеток, наприклад латинські й кириличні.".into()
        }
        (Concern::MixedScripts, true) => {
            "The name mixes letters of different alphabets, such as Latin and Cyrillic.".into()
        }
        (Concern::Punycode, false) => {
            "Назву записано кодом xn--, який може ховати схожі літери інших абеток.".into()
        }
        (Concern::Punycode, true) => {
            "The name is written in xn-- code, which can hide look-alike letters.".into()
        }
        (Concern::IpAddress, false) => "Замість назви сайту — IP-адреса.".into(),
        (Concern::IpAddress, true) => "An IP address instead of a site name.".into(),
        (Concern::Credentials, false) => {
            "Перед адресою стоїть ім'я чи пароль: так ховають, куди насправді веде посилання."
                .into()
        }
        (Concern::Credentials, true) => {
            "A name or password stands before the address, which hides where the link leads.".into()
        }
        (Concern::Disguised, false) => "Адресу записано так, щоб сховати справжній сайт.".into(),
        (Concern::Disguised, true) => "The address is written to hide the real site.".into(),
        (Concern::Scheme { scheme }, false) => {
            format!("Посилання «{scheme}:» не відкриває сторінку, а запускає код чи файл.")
        }
        (Concern::Scheme { scheme }, true) => {
            format!("A «{scheme}:» link runs code or opens a file instead of a page.")
        }
        (Concern::Shortener, false) => "Скорочене посилання ховає справжню адресу.".into(),
        (Concern::Shortener, true) => "A short link hides the real address.".into(),
        (Concern::Blocked, false) => "Власник сайту заблокував цей домен.".into(),
        (Concern::Blocked, true) => "The site's owner blocked this domain.".into(),
        (Concern::Listed { reason_uk, .. }, false) => format!(
            "Сайт у переліку заблокованих сайтів, що постачається з програмою. Причина: {reason_uk}"
        ),
        (Concern::Listed { reason_en, .. }, true) => format!(
            "The site is on the list of blocked sites that comes with the program. Reason: {reason_en}"
        ),
    }
}

/// The page, with no script of its own: it works with scripts switched off.
fn page(en: bool, title: &str, body: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><title>{title}</title>\
         <link rel=\"icon\" href=\"/assets/syrnyk-64.png\" type=\"image/png\">\
         <link rel=\"stylesheet\" href=\"/assets/app.css\">\
         <link rel=\"stylesheet\" href=\"/assets/link-safety.css\">\
         <script type=\"module\" src=\"/assets/go.js\"></script></head>\
         <body class=\"go-page\"><main class=\"go-box\">{body}</main></body></html>",
        lang = if en { "en" } else { "uk" },
    );
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        html,
    )
        .into_response()
}

fn back(en: bool) -> String {
    format!(
        "<p><a class=\"go-back\" href=\"/\">{}</a></p>",
        if en {
            "Back to the stream"
        } else {
            "Назад до етеру"
        }
    )
}

/// Whether the owner wrote this address into the channel's own texts, which the viewer page
/// turns into links: the description, the panels, the social links and the chat rules.
fn in_channel_texts(app: &App, address: &str) -> bool {
    if !(address.starts_with("https://") || address.starts_with("http://"))
        || address.chars().count() > MAX_URL_CHARS
        || address.chars().any(char::is_whitespace)
    {
        return false;
    }
    let site = app.site();
    let texts = [site.tagline.as_str(), site.chat_rules.as_str()]
        .into_iter()
        .chain(site.panels.iter().map(|panel| panel.text.as_str()));
    let links = site
        .panels
        .iter()
        .map(|panel| panel.link_url.as_str())
        .chain(site.social_links.iter().map(|link| link.url.as_str()));
    texts.into_iter().any(|text| text.contains(address))
        || links.into_iter().any(|link| link == address)
}

/// The address of a link: from a stored message, or from the channel's own texts.
async fn find_address(app: &App, query: GoQuery) -> ApiResult<Option<String>> {
    if !query.u.is_empty() {
        return Ok(in_channel_texts(app, &query.u).then_some(query.u));
    }
    let id = query.m;
    if id.is_empty() || id.len() > 64 || query.i >= MAX_LINKS {
        return Ok(None);
    }
    let text: Option<String> = app
        .db
        .run(move |db| {
            use rusqlite::OptionalExtension;
            db.query_row(
                "SELECT text FROM messages WHERE id = ?1 AND deleted_at IS NULL AND hidden = 0",
                [id],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    Ok(text.and_then(|text| link_safety::find_links(&text).into_iter().nth(query.i)))
}

/// Sends the browser straight to a link the owner allows. The address is written in plain ASCII
/// (punycode, percent escapes), as a `Location` header needs.
fn open_at_once(address: &str) -> Option<Response> {
    let parsed = url::Url::parse(address).ok()?;
    let location = HeaderValue::from_str(parsed.as_str()).ok()?;
    Some(
        (
            StatusCode::SEE_OTHER,
            [
                (header::LOCATION, location),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ],
        )
            .into_response(),
    )
}

async fn go_page(
    State(app): State<Arc<App>>,
    Query(query): Query<GoQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let en = english(&headers);
    let Some(url) = find_address(&app, query).await? else {
        let (title, note) = if en {
            (
                "Link not found",
                "The message was deleted, or this link is out of date.",
            )
        } else {
            (
                "Посилання не знайдено",
                "Повідомлення видалено, або це посилання застаріло.",
            )
        };
        return Ok(page(
            en,
            title,
            &format!("<h1>{title}</h1><p>{note}</p>{}", back(en)),
        ));
    };
    let found = link_safety::check_with(
        &url,
        &lists(&app).await?,
        &own_host(&app),
        blocked_sites(&app),
    );
    if found.verdict == Verdict::Allowed
        && let Some(response) = open_at_once(&found.url)
    {
        return Ok(response);
    }
    let host = escape(found.host.as_str()).into_owned();
    let address = escape(found.url.as_str()).into_owned();
    if matches!(found.verdict, Verdict::Suspicious | Verdict::Blocked) {
        let title = if en {
            "This link does not open"
        } else {
            "Це посилання не відкривається"
        };
        let reasons: String = found
            .concerns
            .iter()
            .map(|concern| format!("<li>{}</li>", escape(concern_text(concern, en).as_str())))
            .collect();
        return Ok(page(
            en,
            title,
            &format!(
                "<h1>{title}</h1><p class=\"go-address\"><code>{address}</code></p><ul class=\"go-reasons\">{reasons}</ul>{}",
                back(en)
            ),
        ));
    }
    let (title, lead, warning, hint, trust, open, cancel) = if en {
        (
            "Leaving this site",
            "This link leads to another site:",
            "This site has not checked this address. By opening it, you take responsibility for it.",
            "Check the address: scammers imitate well-known sites by changing a letter or two.",
            format!("Trust {host} and open its links right away"),
            "Open",
            "Cancel",
        )
    } else {
        (
            "Перехід на інший сайт",
            "Посилання веде на інший сайт:",
            "Сайт не перевіряв цю адресу. Відкриваючи її, ви берете відповідальність на себе.",
            "Перевірте адресу: шахраї підробляють відомі сайти, змінюючи одну-дві літери.",
            format!("Довіряти {host} і відкривати його посилання одразу"),
            "Відкрити",
            "Скасувати",
        )
    };
    // The trust box needs a script to remember the choice, so it stays hidden without one.
    Ok(page(
        en,
        title,
        &format!(
            "<section class=\"go-warning\" role=\"alert\">\
             <p class=\"go-lead\"><span aria-hidden=\"true\">⚠</span> {lead}</p>\
             <h1 class=\"go-host\">{host}</h1>\
             <p class=\"go-address\"><code>{address}</code></p>\
             <p class=\"go-responsibility\">{warning}</p>\
             <p class=\"go-hint\">{hint}</p></section>\
             <label class=\"go-trust\" hidden><input type=\"checkbox\" id=\"go-trust\"> <span>{trust}</span></label>\
             <p class=\"go-actions\"><a class=\"go-button\" id=\"go-open\" data-host=\"{host}\" href=\"{address}\" rel=\"noopener noreferrer nofollow\">{open}</a>\
             <a class=\"go-cancel\" id=\"go-cancel\" href=\"/\">{cancel}</a></p>"
        ),
    ))
}

/// The owner's lists, with the sizes of the built-in ones.
async fn domain_lists(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let lists = lists(&app).await?;
    Ok(Json(json!({
        "allowed": lists.allowed,
        "blocked": lists.blocked,
        "known": KNOWN_DOMAINS.len(),
        "shorteners": SHORTENERS.len(),
        // The list of blocked sites this version carries (В-736), shown to the owner as it is.
        "project": blocked_sites(&app).sites(),
    })))
}

async fn save_domain_lists(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<DomainLists>,
) -> ApiResult<Json<DomainLists>> {
    require_owner(&app, &headers).await?;
    let cleaned = body.cleaned().map_err(ApiError::BadRequest)?;
    save_lists(&app, &cleaned).await?;
    Ok(Json(cleaned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_concern_is_explained_in_both_languages() {
        let all = [
            Concern::LooksLike {
                domain: "reddit.com".into(),
            },
            Concern::MixedScripts,
            Concern::Punycode,
            Concern::IpAddress,
            Concern::Credentials,
            Concern::Disguised,
            Concern::Scheme {
                scheme: "javascript".into(),
            },
            Concern::Shortener,
            Concern::Blocked,
            Concern::Listed {
                reason_uk: "Бот засипає чати посиланнями.".into(),
                reason_en: "A bot floods chats with links.".into(),
            },
        ];
        for concern in &all {
            let uk = concern_text(concern, false);
            let en = concern_text(concern, true);
            assert!(!uk.is_empty() && !en.is_empty() && uk != en, "{concern:?}");
        }
    }

    #[test]
    fn the_page_language_follows_the_browser() {
        let mut headers = HeaderMap::new();
        assert!(!english(&headers));
        headers.insert(header::ACCEPT_LANGUAGE, "en-GB,en;q=0.9".parse().unwrap());
        assert!(english(&headers));
        headers.insert(header::ACCEPT_LANGUAGE, "uk,en;q=0.5".parse().unwrap());
        assert!(!english(&headers));
    }
}
