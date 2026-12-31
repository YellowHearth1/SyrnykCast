//! What a messenger or a social network shows when somebody shares a link to the site: the name of
//! the channel, what is on now and a picture (Open Graph). And the note for search engines on which
//! pages are not for them.

use crate::app::App;
use crate::settings::SiteSettings;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Redirect, Response};
use quick_xml::escape::escape;
use std::sync::Arc;

/// Shown when the channel has neither a banner nor a picture.
const OWN_PICTURE: &str = "/assets/syrnyk-512.png";
/// Longest description; messengers cut the rest anyway.
const MAX_DESCRIPTION: usize = 200;

/// The channel's own pages and pages for OBS stay out of search; the rest is public.
const ROBOTS: &str = "User-agent: *
Disallow: /admin
Disallow: /studio
Disallow: /setup
Disallow: /auth/
Disallow: /api/
Allow: /api/v1/recordings/*/cover
Allow: /api/v1/kept-clips/*/frame
Allow: /api/v1/kept-clips/*/video
Disallow: /go
Disallow: /alerts
Disallow: /chat-overlay
Disallow: /votes-overlay
Disallow: /tts-overlay
Disallow: /goals-overlay
Disallow: /scene
Disallow: /requests/
Disallow: /latency
Disallow: /qr
Disallow: /check
";

pub(super) async fn robots() -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        ROBOTS,
    )
        .into_response()
}

/// Where the channel's own picture lies, and whether it is a wide one.
fn channel_picture(site: &SiteSettings) -> (String, bool) {
    let path = |hash: &String| format!("/avatars/{hash}");
    match (&site.channel_banner, &site.channel_avatar) {
        (Some(banner), _) => (path(banner), true),
        (None, Some(avatar)) => (path(avatar), false),
        (None, None) => (OWN_PICTURE.to_owned(), false),
    }
}

/// A picture of the broadcast, or the channel's own one while there is none.
pub(super) async fn frame(State(app): State<Arc<App>>) -> Response {
    if let Some(picture) = crate::live_frame::current(&app).await {
        let kept = format!("public, max-age={}", crate::live_frame::FRESH.as_secs());
        return (
            [
                (header::CONTENT_TYPE, "image/jpeg".to_owned()),
                (header::CACHE_CONTROL, kept),
            ],
            picture,
        )
            .into_response();
    }
    let (own, _) = channel_picture(&app.site());
    (
        [(header::CACHE_CONTROL, "no-store")],
        Redirect::temporary(&own),
    )
        .into_response()
}

fn tag(out: &mut String, name: &str, content: &str) {
    if content.is_empty() {
        return;
    }
    // Twitter's own tags are the only ones named by `name`.
    let key = if name.starts_with("twitter:") {
        "name"
    } else {
        "property"
    };
    out.push_str(&format!(
        "<meta {key}=\"{name}\" content=\"{}\">\n",
        escape(content)
    ));
}

/// The tags of one page. `live` is the title and the game of the running broadcast, `frame` the
/// current minute when a picture of the broadcast may be shown.
fn tags(
    site: &SiteSettings,
    origin: &str,
    path: &str,
    live: Option<(&str, &str)>,
    frame: Option<i64>,
) -> String {
    let name = site.site_name.trim();
    let title = match (path, live) {
        ("/", Some((title, _))) if !title.trim().is_empty() => {
            format!("{} · {name}", title.trim())
        }
        ("/recordings", _) => format!("Записи етерів · {name}"),
        ("/clips", _) => format!("Кліпи · {name}"),
        _ => name.to_owned(),
    };
    let tagline = site.tagline.trim();
    let description = match live {
        Some((_, game)) if path == "/" => {
            let now = if game.trim().is_empty() {
                "Зараз в етері.".to_owned()
            } else {
                format!("Зараз в етері: {}.", game.trim())
            };
            format!("{now} {tagline}")
        }
        _ => tagline.to_owned(),
    };
    let description: String = description.trim().chars().take(MAX_DESCRIPTION).collect();
    // The address changes every minute, because messengers keep a picture for days.
    let (image, wide) = match frame {
        Some(minute) if path == "/" => (format!("/frame.jpg?{minute}"), true),
        _ => channel_picture(site),
    };
    let url = format!("{origin}{path}");
    let image = format!("{origin}{image}");
    card(name, &title, &description, &url, &image, wide)
}

/// The tags themselves.
fn card(name: &str, title: &str, description: &str, url: &str, image: &str, wide: bool) -> String {
    let mut out = String::new();
    tag(&mut out, "og:type", "website");
    tag(&mut out, "og:site_name", name);
    tag(&mut out, "og:title", title);
    tag(&mut out, "og:description", description);
    tag(&mut out, "og:url", url);
    tag(&mut out, "og:image", image);
    tag(&mut out, "og:image:alt", name);
    let size = if wide {
        "summary_large_image"
    } else {
        "summary"
    };
    tag(&mut out, "twitter:card", size);
    out
}

/// The tags of a link that opens one recording.
pub(super) fn recording_tags(app: &App, recording: &crate::recordings::Recording) -> String {
    let site = app.site();
    let name = site.site_name.trim();
    let title = match recording.title.trim() {
        "" => "Запис етеру",
        title => title,
    };
    let (origin, id) = (app.config.origin(), recording.id);
    card(
        name,
        &format!("{title} · {name}"),
        &format!("Запис етеру. {}", site.tagline.trim()),
        &format!("{origin}/recordings?id={id}"),
        &format!("{origin}/api/v1/recordings/{id}/cover"),
        true,
    )
}

/// The tags of a link that opens one clip. A messenger that plays video plays it right there.
pub(super) fn clip_tags(app: &App, clip: &crate::recordings::kept::GalleryClip) -> String {
    let site = app.site();
    let name = site.site_name.trim();
    let (origin, id) = (app.config.origin(), clip.id);
    let files = format!("{origin}/api/v1/kept-clips/{id}");
    let (image, wide) = if clip.has_frame {
        (format!("{files}/frame"), true)
    } else {
        let (own, wide) = channel_picture(&site);
        (format!("{origin}{own}"), wide)
    };
    let mut out = card(
        name,
        &format!("{} · {name}", clip.title.trim()),
        &format!("Кліп з етеру. Автор: {}.", clip.author),
        &format!("{origin}/clips?id={id}"),
        &image,
        wide,
    );
    tag(&mut out, "og:video", &format!("{files}/video"));
    tag(&mut out, "og:video:type", "video/mp4");
    out
}

/// The tags for a page of the site as it is now; empty for pages nobody shares.
pub(super) fn page_tags(app: &App, page: &str) -> String {
    let path = match page {
        "index.html" => "/",
        "recordings.html" => "/recordings",
        "clips.html" => "/clips",
        _ => return String::new(),
    };
    let site = app.site();
    let on_air = app.media.status().borrow().live && !app.rehearsal.is_on();
    let live = on_air.then_some((site.stream_title.as_str(), site.game_title.as_str()));
    let frame = crate::live_frame::allowed(app).then_some(syrnyk_bridge::now_ms() / 60_000);
    tags(&site, &app.config.origin(), path, live, frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "https://stream.example.ua";

    fn site() -> SiteSettings {
        SiteSettings {
            site_name: "Кава & код".into(),
            tagline: "Пишемо ігри наживо".into(),
            ..SiteSettings::default()
        }
    }

    #[test]
    fn a_link_during_a_broadcast_says_what_is_on() {
        let html = tags(
            &site(),
            ORIGIN,
            "/",
            Some(("Бос \"останній\"", "Celeste")),
            None,
        );
        assert!(html.contains("og:title\" content=\"Бос &quot;останній&quot; · Кава &amp; код\""));
        assert!(html.contains("Зараз в етері: Celeste. Пишемо ігри наживо"));
        assert!(html.contains("content=\"https://stream.example.ua/assets/syrnyk-512.png\""));
        assert!(html.contains("name=\"twitter:card\" content=\"summary\""));
        let html = tags(&site(), ORIGIN, "/", Some(("Бос", "")), Some(7));
        assert!(html.contains("content=\"https://stream.example.ua/frame.jpg?7\""));
        assert!(html.contains("summary_large_image"));
    }

    #[test]
    fn between_broadcasts_the_channel_speaks_for_itself() {
        let mut site = site();
        site.channel_avatar = Some("aa11".into());
        let html = tags(&site, ORIGIN, "/", None, None);
        assert!(html.contains("og:title\" content=\"Кава &amp; код\""));
        assert!(!html.contains("Зараз в етері"));
        assert!(html.contains("https://stream.example.ua/avatars/aa11"));
        site.channel_banner = Some("bb22".into());
        let html = tags(&site, ORIGIN, "/clips", Some(("Бос", "Celeste")), Some(7));
        assert!(html.contains("content=\"Кліпи · Кава &amp; код\""));
        assert!(html.contains("/avatars/bb22") && html.contains("summary_large_image"));
        assert!(html.contains("content=\"https://stream.example.ua/clips\""));
    }
}
