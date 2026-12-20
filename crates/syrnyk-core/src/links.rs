//! Link previews in the site's chat (В-461): the first link of a message, and
//! what its page says about itself in its Open Graph and Twitter tags.
//!
//! Only a link written with `http://` or `https://` gets a preview, so a word that merely looks
//! like a domain never makes the server fetch anything. The page is read by the server, never by
//! the viewers' browsers: nobody's address reaches the linked site.

use serde::Serialize;

/// Longest link the chat previews.
const MAX_URL_CHARS: usize = 2_000;
/// Longest title shown.
const MAX_TITLE_CHARS: usize = 120;
/// Longest description shown.
const MAX_DESCRIPTION_CHARS: usize = 220;
/// Longest site name shown.
const MAX_SITE_CHARS: usize = 60;

/// The first `http://` or `https://` link of a message, without the punctuation after it.
#[must_use]
pub fn first_link(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|word| {
        let start = word.find("http://").or_else(|| word.find("https://"))?;
        let link = word[start..].trim_end_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '»' | '"' | '\''
            )
        });
        let host = link.split("://").nth(1)?.split(['/', '?', '#']).next()?;
        (host.contains('.') && link.chars().count() <= MAX_URL_CHARS).then(|| link.to_owned())
    })
}

/// What a page says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageInfo {
    /// Title.
    pub title: String,
    /// Short description.
    pub description: String,
    /// Name of the site.
    pub site: String,
    /// Address of the picture, as written in the page (may be relative).
    pub image: Option<String>,
}

/// Reads a page's preview tags: `og:*` first, then `twitter:*`, then `<title>` and the plain
/// description. A small hand-written reader is enough for these few tags and keeps a whole HTML
/// parser out of the build.
#[must_use]
pub fn page_info(html: &str) -> PageInfo {
    // Only the head matters; a page that never closes it is read up to a sane size.
    let head_end = html
        .to_ascii_lowercase()
        .find("</head")
        .unwrap_or_else(|| html.len().min(256 * 1024));
    let head = &html[..floor_char_boundary(html, head_end)];
    let mut found = std::collections::HashMap::new();
    let lower = head.to_ascii_lowercase();
    let mut from = 0;
    while let Some(offset) = lower[from..].find("<meta") {
        let start = from + offset;
        let Some(length) = lower[start..].find('>') else {
            break;
        };
        let tag = &head[start..start + length];
        let key = attribute(tag, "property").or_else(|| attribute(tag, "name"));
        if let (Some(key), Some(content)) = (key, attribute(tag, "content")) {
            found
                .entry(key.to_ascii_lowercase())
                .or_insert_with(|| decode_entities(&content));
        }
        from = start + length;
    }
    let pick = |keys: &[&str]| {
        keys.iter().find_map(|key| {
            found
                .get(*key)
                .filter(|value| !value.trim().is_empty())
                .cloned()
        })
    };
    let title = pick(&["og:title", "twitter:title"]).or_else(|| title_tag(head));
    PageInfo {
        title: shorten(&title.unwrap_or_default(), MAX_TITLE_CHARS),
        description: shorten(
            &pick(&["og:description", "twitter:description", "description"]).unwrap_or_default(),
            MAX_DESCRIPTION_CHARS,
        ),
        site: shorten(&pick(&["og:site_name"]).unwrap_or_default(), MAX_SITE_CHARS),
        image: pick(&[
            "og:image",
            "og:image:url",
            "og:image:secure_url",
            "twitter:image",
        ]),
    }
}

fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The value of `name="…"` or `name='…'` in a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(offset) = lower[from..].find(name) {
        let at = from + offset;
        let before_ok = at == 0 || !lower.as_bytes()[at - 1].is_ascii_alphanumeric();
        let rest = lower[at + name.len()..].trim_start();
        if before_ok && rest.starts_with('=') {
            let value_start = tag.len() - rest.len() + 1;
            let value = tag[value_start..].trim_start();
            let quote = value.chars().next()?;
            if quote == '"' || quote == '\'' {
                let inner = &value[1..];
                return inner.find(quote).map(|end| inner[..end].to_owned());
            }
            return Some(
                value
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
        from = at + name.len();
    }
    None
}

fn title_tag(head: &str) -> Option<String> {
    let lower = head.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title")?;
    Some(decode_entities(&head[start..end]))
}

/// The common HTML entities pages use in titles: `&amp;`, quotes, `&lt;`, `&gt;`, numbers.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" => Some(' '),
            _ => name
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One line without control characters, cut at a word when it is too long.
fn shorten(text: &str, limit: usize) -> String {
    let line = text
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= limit {
        return line;
    }
    let cut: String = line.chars().take(limit).collect();
    let at_word = cut
        .rfind(' ')
        .filter(|at| *at > limit / 2)
        .unwrap_or(cut.len());
    format!("{}…", cut[..at_word].trim_end())
}

/// A site whose links may turn into a picture or a GIF in chat. Only sites that
/// forbid sexual content and moderate it are listed, and their pictures are taken only from their
/// own picture servers, so that no explicit picture reaches a live broadcast. Links to any other
/// site stay plain text in chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SafeSite {
    /// Name shown to people.
    pub name: &'static str,
    /// Domains whose links get a preview, subdomains included.
    pub pages: &'static [&'static str],
    /// Domains the preview's picture may come from, subdomains included.
    pub pictures: &'static [&'static str],
}

/// The registry of safe sites. A new site comes here only when its rules forbid sexual content,
/// it enforces them, and its picture servers serve nothing uploaded without that moderation.
pub const SAFE_SITES: [SafeSite; 6] = [
    SafeSite {
        name: "GIPHY",
        pages: &["giphy.com"],
        pictures: &["giphy.com"],
    },
    SafeSite {
        name: "Tenor",
        pages: &["tenor.com"],
        pictures: &["tenor.com"],
    },
    SafeSite {
        name: "YouTube",
        pages: &["youtube.com", "youtu.be"],
        pictures: &["ytimg.com"],
    },
    SafeSite {
        name: "Twitch",
        pages: &["twitch.tv"],
        pictures: &["jtvnw.net", "twitch.tv"],
    },
    SafeSite {
        // Since May 2023 Imgur forbids nudity and sexual content and removed what it held;
        // its pictures still pass the nudity filter here.
        name: "Imgur",
        pages: &["imgur.com"],
        pictures: &["imgur.com"],
    },
    SafeSite {
        name: "GitHub",
        pages: &["github.com"],
        // Not githubusercontent.com as a whole: raw files there are anybody's uploads.
        pictures: &[
            "opengraph.githubassets.com",
            "avatars.githubusercontent.com",
        ],
    },
];

/// Whether a host is the domain or one of its subdomains.
fn under(host: &str, domain: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// The registry entry whose links from this host get a preview.
#[must_use]
pub fn safe_site(host: &str) -> Option<&'static SafeSite> {
    SAFE_SITES
        .iter()
        .find(|site| site.pages.iter().any(|domain| under(host, domain)))
}

/// Whether a preview picture from this host may be shown for a link of this site.
#[must_use]
pub fn safe_picture(site: &SafeSite, host: &str) -> bool {
    site.pictures.iter().any(|domain| under(host, domain))
        || site.pages.iter().any(|domain| under(host, domain))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn only_written_links_are_previewed() {
        assert_eq!(
            first_link("дивись https://uk.wikipedia.org/wiki/Сирник!"),
            Some("https://uk.wikipedia.org/wiki/Сирник".into())
        );
        assert_eq!(
            first_link("(http://example.org/a?b=c), а ще https://x.org"),
            Some("http://example.org/a?b=c".into())
        );
        assert_eq!(first_link("сайт example.org без схеми"), None);
        assert_eq!(
            first_link("https://localhost/admin"),
            None,
            "no dotted host"
        );
        assert_eq!(first_link("ftp://example.org/file"), None);
    }

    #[test]
    fn open_graph_tags_win_over_the_title() {
        let html = r#"<html><head><title>Запасна назва</title>
            <meta property="og:title" content="Сирники &amp; сметана">
            <meta name="description" content="Простий опис">
            <meta property='og:description' content='Найкращі сирники &#8212; рецепт'>
            <META PROPERTY="og:image" CONTENT="/img/syrnyky.jpg">
            <meta property="og:site_name" content="Кухня">
            </head><body><meta property="og:title" content="Не з голови"></body></html>"#;
        let info = page_info(html);
        assert_eq!(info.title, "Сирники & сметана");
        assert_eq!(info.description, "Найкращі сирники — рецепт");
        assert_eq!(info.site, "Кухня");
        assert_eq!(info.image.as_deref(), Some("/img/syrnyky.jpg"));
    }

    #[test]
    fn a_plain_page_still_has_a_title_and_long_text_is_cut_at_a_word() {
        let info = page_info("<head><title>  Просто   сторінка\n</title></head>");
        assert_eq!(info.title, "Просто сторінка");
        assert_eq!(info.image, None);
        let long = format!(
            "<head><meta name=\"description\" content=\"{}\"></head>",
            "слово ".repeat(80)
        );
        let description = page_info(&long).description;
        assert!(
            description.ends_with('…') && description.chars().count() <= 221,
            "{description}"
        );
        assert!(!description.contains("сло…"), "cut at a word");
    }
    #[test]
    fn only_registry_sites_and_their_picture_servers_count() {
        assert_eq!(
            safe_site("media.giphy.com").map(|site| site.name),
            Some("GIPHY")
        );
        assert_eq!(
            safe_site("www.youtube.com").map(|site| site.name),
            Some("YouTube")
        );
        assert_eq!(safe_site("YOUTU.BE").map(|site| site.name), Some("YouTube"));
        assert_eq!(
            safe_site("i.imgur.com").map(|site| site.name),
            Some("Imgur")
        );
        for other in [
            "pornhub.com",
            "giphy.com.evil.example",
            "notgiphy.com",
            "raw.githubusercontent.com",
            "x.com",
            "",
        ] {
            assert!(safe_site(other).is_none(), "{other}");
        }
        let youtube = safe_site("youtube.com").unwrap();
        assert!(safe_picture(youtube, "i.ytimg.com"));
        assert!(!safe_picture(youtube, "evil.example"));
        let github = safe_site("github.com").unwrap();
        assert!(safe_picture(github, "opengraph.githubassets.com"));
        assert!(
            !safe_picture(github, "raw.githubusercontent.com"),
            "anybody's uploads"
        );
    }

    /// One shown line of a preview: no controls, no runs of spaces, at most `limit` characters
    /// and the `…` of a cut.
    fn check_line(line: &str, limit: usize) -> Result<(), TestCaseError> {
        prop_assert!(line.chars().count() <= limit + 1, "{line:?}");
        prop_assert!(!line.chars().any(char::is_control), "{line:?}");
        prop_assert!(!line.contains("  ") && line.trim() == line, "{line:?}");
        Ok(())
    }

    /// What any page, however broken, gives a preview (В-714 fuzzing of HTML previews).
    fn check_page(html: &str) -> Result<(), TestCaseError> {
        let info = page_info(html);
        check_line(&info.title, MAX_TITLE_CHARS)?;
        check_line(&info.description, MAX_DESCRIPTION_CHARS)?;
        check_line(&info.site, MAX_SITE_CHARS)?;
        Ok(())
    }

    /// What any chat message gives as its link.
    fn check_message(text: &str) -> Result<(), TestCaseError> {
        if let Some(link) = first_link(text) {
            prop_assert!(text.contains(&link));
            prop_assert!(link.starts_with("http://") || link.starts_with("https://"));
            prop_assert!(!link.chars().any(char::is_whitespace));
            prop_assert!(link.chars().count() <= MAX_URL_CHARS);
        }
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(3000))]

        #[test]
        fn tag_soup_gives_a_clean_preview(
            parts in proptest::collection::vec(prop_oneof![
                Just("<meta property=\"og:title\" content=\"".to_owned()),
                Just("<meta name='description' content='".to_owned()),
                Just("<META property=og:site_name content=".to_owned()),
                Just("<meta property=\"og:image\" content=\"".to_owned()),
                Just("<title>".to_owned()),
                Just("</title>".to_owned()),
                Just("</head>".to_owned()),
                Just("\"".to_owned()),
                Just("'".to_owned()),
                Just(">".to_owned()),
                "&(amp|lt|#x[0-9a-fA-F]{0,8}|#[0-9]{0,9}|[a-z]{0,10});?",
                "[ a-zж\n\t\u{0}\u{7}\u{85}\u{2028}…=/]{0,30}",
            ], 0..60)
        ) {
            check_page(&parts.concat())?;
        }

        #[test]
        fn any_page_gives_a_clean_preview(html in any::<String>()) {
            check_page(&html)?;
        }

        #[test]
        fn any_message_gives_a_whole_link(text in "[ a-z.:/?#)»!\n\u{a0}\u{2003}жhtps]{0,120}") {
            check_message(&text)?;
        }

        #[test]
        fn any_text_gives_a_whole_link(text in any::<String>()) {
            check_message(&text)?;
        }
    }
}
