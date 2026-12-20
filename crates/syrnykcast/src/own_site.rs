//! The streamer's own site under the stream (requirement В-421): a picture, a title
//! and the clickable sections from the site's map.
//!
//! The streamer types the address and presses «Підтягнути»: the server reads the home page's title,
//! description and preview picture, then `sitemap.xml`, and the titles of up to [`MAX_TITLES`]
//! pages for readable link names. Everything goes through the guarded client, the picture is kept
//! in the site's own store, and the streamer may rename or drop any link before saving.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

/// Settings key of [`OwnSite`].
const KEY: &str = "own_site";
/// Most links on the card.
pub const MAX_LINKS: usize = 30;
/// Pages whose titles are read for link names.
pub const MAX_TITLES: usize = 16;
/// Largest page or map read.
const MAX_PAGE_BYTES: usize = 1024 * 1024;
const MAX_LABEL_CHARS: usize = 60;
const MAX_TEXT_CHARS: usize = 300;

/// One section of the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteLink {
    /// What people read.
    pub label: String,
    /// Address on the same site.
    pub url: String,
}

/// The card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OwnSite {
    /// Shown under the stream.
    pub enabled: bool,
    /// The site's home page, https only.
    pub url: String,
    /// Its title.
    pub title: String,
    /// A sentence about it.
    pub description: String,
    /// Hash of the preview picture in the site's store, or empty.
    pub picture: String,
    /// Sections.
    pub links: Vec<SiteLink>,
}

/// Why the site could not be read or saved; the text is for the streamer.
#[derive(Debug, Error)]
pub enum SiteError {
    /// Not an https address.
    #[error("Адреса сайту має починатися з https://.")]
    BadAddress,
    /// A link leads to another site.
    #[error("Посилання мають вести на той самий сайт: {0}")]
    OtherSite(String),
    /// Too many links.
    #[error("На картці щонайбільше {MAX_LINKS} посилань.")]
    TooMany,
    /// The site did not answer.
    #[error("Сайт не відповів або не дозволив його прочитати. Перевірте адресу.")]
    Unreachable,
    /// Server failure.
    #[error(transparent)]
    App(#[from] AppError),
}

fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// Decodes the few entities titles use.
fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn https(url: &str) -> Option<Url> {
    let parsed = Url::parse(url.trim()).ok()?;
    (parsed.scheme() == "https" && parsed.host_str().is_some() && parsed.username().is_empty())
        .then_some(parsed)
}

/// The page's `<title>`.
fn page_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = start + lower[start..].find('>')? + 1;
    let close = open_end + lower[open_end..].find("</title>")?;
    Some(clean(&unescape(&html[open_end..close]), 200)).filter(|title| !title.is_empty())
}

/// The `content` of a `<meta property="…">` or `<meta name="…">`.
fn meta(html: &str, key: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("<meta") {
        let start = from + found;
        let end = start + lower[start..].find('>')?;
        let tag = &html[start..end];
        let tag_lower = &lower[start..end];
        if tag_lower.contains(&format!("property=\"{key}\""))
            || tag_lower.contains(&format!("name=\"{key}\""))
        {
            let at = tag_lower.find("content=\"")? + "content=\"".len();
            let value_end = at + tag[at..].find('"')?;
            return Some(unescape(&tag[at..value_end]));
        }
        from = end;
    }
    None
}

/// Addresses in a sitemap, on the same host as `home`, without duplicates.
fn sitemap_links(xml: &str, home: &Url) -> Vec<Url> {
    let mut links: Vec<Url> = Vec::new();
    for part in xml.split("<loc>").skip(1) {
        let Some(address) = part.split("</loc>").next() else {
            continue;
        };
        let Some(url) = https(&unescape(address.trim())) else {
            continue;
        };
        if url.host_str() == home.host_str() && !links.contains(&url) {
            links.push(url);
        }
    }
    links
}

/// A link name from a page title without the site's own name, wherever the title puts it:
/// «Сайт: етери» and «Етери · Сайт» both give «етери» / «Етери».
fn label_from_title(title: &str, site_title: &str) -> String {
    const SEPARATORS: [&str; 6] = [": ", " · ", " — ", " | ", " - ", " – "];
    let site = site_title.trim();
    let title = title.trim();
    if title == site {
        return String::new();
    }
    for separator in SEPARATORS {
        if !site.is_empty()
            && let Some(rest) = title
                .strip_prefix(site)
                .and_then(|rest| rest.strip_prefix(separator))
            && !rest.trim().is_empty()
        {
            let mut chars = rest.trim().chars();
            let capital = chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default();
            return clean(&capital, MAX_LABEL_CHARS);
        }
    }
    for separator in SEPARATORS {
        if let Some((first, rest)) = title.split_once(separator)
            && !first.trim().is_empty()
            && (site.is_empty() || rest.contains(site) || separator != ": ")
        {
            return clean(first, MAX_LABEL_CHARS);
        }
    }
    clean(title, MAX_LABEL_CHARS)
}

/// A link name from the address when the page has no title: «/giveaways» → «Giveaways».
fn label_from_path(url: &Url) -> String {
    let last = url
        .path_segments()
        .and_then(|mut segments| segments.rfind(|part| !part.is_empty()))
        .unwrap_or_default();
    let words = last.trim_end_matches(".html").replace(['-', '_'], " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        clean(
            &(first.to_uppercase().collect::<String>() + chars.as_str()),
            MAX_LABEL_CHARS,
        )
    })
}

async fn fetch_text(app: &App, url: &Url, accept: &str) -> Option<String> {
    let bytes = app.guarded.fetch(url, accept, MAX_PAGE_BYTES).await.ok()?;
    String::from_utf8(bytes).ok()
}

/// Reads the site: title, description, picture and sections. Nothing is saved.
///
/// # Errors
/// Fails on an address that is not https or a site that does not answer.
pub async fn discover(app: &App, address: &str) -> Result<OwnSite, SiteError> {
    let home = https(address).ok_or(SiteError::BadAddress)?;
    let page = fetch_text(app, &home, "text/html")
        .await
        .ok_or(SiteError::Unreachable)?;
    let title = meta(&page, "og:site_name")
        .or_else(|| page_title(&page))
        .unwrap_or_else(|| home.host_str().unwrap_or_default().to_owned());
    let description = meta(&page, "og:description")
        .or_else(|| meta(&page, "description"))
        .unwrap_or_default();
    let picture = match meta(&page, "og:image").and_then(|image| home.join(&image).ok()) {
        Some(image) if image.scheme() == "https" => crate::avatars::import(app, image.as_str())
            .await
            .unwrap_or_default(),
        _ => String::new(),
    };
    let map = home
        .join("/sitemap.xml")
        .map_err(|_| SiteError::BadAddress)?;
    let found = match fetch_text(app, &map, "application/xml,text/xml").await {
        Some(xml) => sitemap_links(&xml, &home),
        None => Vec::new(),
    };
    let found: Vec<Url> = found
        .into_iter()
        .filter(|url| url.path() != "/" && url.path() != home.path())
        .take(MAX_TITLES)
        .collect();
    let titles = futures_util::future::join_all(
        found
            .iter()
            .take(MAX_TITLES)
            .map(|url| fetch_text(app, url, "text/html")),
    )
    .await;
    let site_title = clean(&title, MAX_LABEL_CHARS);
    let links = found
        .iter()
        .enumerate()
        .map(|(index, url)| {
            let from_title = titles
                .get(index)
                .and_then(|page| page.as_deref())
                .and_then(page_title)
                .map(|page| label_from_title(&page, &site_title))
                .unwrap_or_default();
            SiteLink {
                label: if from_title.is_empty() {
                    label_from_path(url)
                } else {
                    from_title
                },
                url: url.to_string(),
            }
        })
        .collect();
    Ok(OwnSite {
        enabled: true,
        url: home.to_string(),
        title: site_title,
        description: clean(&description, MAX_TEXT_CHARS),
        picture,
        links,
    })
}

/// Checks the streamer's card before saving.
///
/// # Errors
/// Fails on an address that is not https, a link to another site, or too many links.
pub fn normalize(mut site: OwnSite) -> Result<OwnSite, SiteError> {
    if site.url.trim().is_empty() {
        site.enabled = false;
        site.links.clear();
        return Ok(site);
    }
    let home = https(&site.url).ok_or(SiteError::BadAddress)?;
    site.url = home.to_string();
    site.title = clean(&site.title, MAX_LABEL_CHARS);
    site.description = clean(&site.description, MAX_TEXT_CHARS);
    if !site.picture.bytes().all(|b| b.is_ascii_hexdigit()) {
        site.picture.clear();
    }
    site.links.retain(|link| !link.url.trim().is_empty());
    if site.links.len() > MAX_LINKS {
        return Err(SiteError::TooMany);
    }
    for link in &mut site.links {
        let url = https(&link.url).ok_or(SiteError::BadAddress)?;
        if url.host_str() != home.host_str() {
            return Err(SiteError::OtherSite(link.url.clone()));
        }
        link.url = url.to_string();
        link.label = clean(&link.label, MAX_LABEL_CHARS);
        if link.label.is_empty() {
            link.label = label_from_path(&url);
        }
    }
    Ok(site)
}

/// The card as saved.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<OwnSite, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Saves the card.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, site: &OwnSite) -> Result<(), AppError> {
    app.save_setting(KEY, site).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head><TITLE>Олена (@Fox)</TITLE>
        <meta property="og:image" content="/img/og.jpg?v=1">
        <meta name="description" content="Стріми &amp; ігри"></head></html>"#;

    #[test]
    fn titles_and_meta_tags_are_read() {
        assert_eq!(page_title(PAGE).as_deref(), Some("Олена (@Fox)"));
        assert_eq!(meta(PAGE, "og:image").as_deref(), Some("/img/og.jpg?v=1"));
        assert_eq!(meta(PAGE, "description").as_deref(), Some("Стріми & ігри"));
        assert_eq!(meta(PAGE, "og:title"), None);
    }

    #[test]
    fn the_sitemap_gives_links_on_the_same_site_once() {
        let home = Url::parse("https://fox.example.ua/").unwrap();
        let xml = "<urlset><url><loc>https://fox.example.ua/streams</loc></url>\
                   <url><loc>https://fox.example.ua/streams</loc></url>\
                   <url><loc>https://evil.example/x</loc></url>\
                   <url><loc>http://fox.example.ua/plain</loc></url>\
                   <url><loc> https://fox.example.ua/games </loc></url></urlset>";
        let links: Vec<String> = sitemap_links(xml, &home)
            .iter()
            .map(Url::to_string)
            .collect();
        assert_eq!(
            links,
            [
                "https://fox.example.ua/streams",
                "https://fox.example.ua/games"
            ]
        );
    }

    #[test]
    fn link_names_come_from_titles_without_the_site_name() {
        assert_eq!(label_from_title("Стріми · Олена", "Олена"), "Стріми");
        assert_eq!(label_from_title("Олена", "Олена"), "");
        assert_eq!(label_from_title("Олена: етери", "Олена"), "Етери");
        assert_eq!(
            label_from_title("Alex: картка на сайті Олена", "Олена"),
            "Alex"
        );
        assert_eq!(label_from_title("Час: 10:00", "Сайт"), "Час: 10:00");
        let url = Url::parse("https://fox.example.ua/ua/give-aways.html").unwrap();
        assert_eq!(label_from_path(&url), "Give aways");
    }

    #[test]
    fn saved_links_stay_on_the_site() {
        let site = OwnSite {
            enabled: true,
            url: "https://fox.example.ua".into(),
            links: vec![SiteLink {
                label: "Чуже".into(),
                url: "https://evil.example/x".into(),
            }],
            ..OwnSite::default()
        };
        assert!(matches!(normalize(site), Err(SiteError::OtherSite(_))));
        let plain = OwnSite {
            url: "http://fox.example.ua".into(),
            ..OwnSite::default()
        };
        assert!(matches!(normalize(plain), Err(SiteError::BadAddress)));
        let ok = OwnSite {
            enabled: true,
            url: "https://fox.example.ua".into(),
            picture: "<script>".into(),
            links: vec![SiteLink {
                label: " ".into(),
                url: "https://fox.example.ua/arts".into(),
            }],
            ..OwnSite::default()
        };
        let saved = normalize(ok).unwrap();
        assert_eq!(saved.links[0].label, "Arts");
        assert!(saved.picture.is_empty());
    }
}
