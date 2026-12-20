//! Reads the game catalog's public files, one small piece at a time.
//!
//! The catalog lives on its own site under `ua/api/1/`. Nothing is copied here: the whole catalog
//! has more than fourteen thousand games, and a streamer needs one of them. `g/N.json` holds a few
//! games, `find/N.json` the titles sharing the first letters of a word, `names/N.json` a slice of
//! the companies list. The file numbers follow the site's `build.py`, and `docs/GAMES.md` describes
//! the format.

use super::card::{
    AlertKind, GameAlert, GameCard, GameSource, MAX_LABEL_CHARS, MAX_NOTE_CHARS, Tone, limited,
    safe_card_link,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use url::Url;

/// Folder of the public files, relative to the catalog's address.
pub const API_PATH: &str = "ua/api/1/";
/// The format of those files this program understands.
const API_VERSION: u32 = 1;
/// Shorter author names repeat too often to mean anything: the list holds entries such as «ava».
const MIN_MATCHED_NAME_CHARS: usize = 5;
/// Shown when an author's name equals a listed company.
const SAME_NAME_NOTE: &str = "Ім'я автора збігається з назвою розробника чи видавця в базі VARTA. \
Це може бути випадковий збіг, тому перевірте автора, перш ніж купувати гру.";
/// Used when a rule of the catalog comes without its explanation.
const NOT_RECOMMENDED_FALLBACK: &str = "Каталог не радить цю гру. Причину описано на сторінці гри.";

/// How many files each list is split into.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Parts {
    /// Files with games.
    pub games: u32,
    /// Files for title search.
    pub find: u32,
    /// Files with company names.
    pub names: u32,
}

/// `meta.json`.
#[derive(Debug, Deserialize)]
pub struct Meta {
    /// Format version.
    pub version: u32,
    /// How many first letters of a word choose its search file.
    pub word: usize,
    /// File counts.
    pub parts: Parts,
}

impl Meta {
    /// True when this program can read the catalog.
    #[must_use]
    pub fn is_supported(&self) -> bool {
        self.version == API_VERSION
            && self.word > 0
            && self.parts.games > 0
            && self.parts.find > 0
            && self.parts.names > 0
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct EntryAlert {
    kind: String,
    label: String,
    text: String,
    source: String,
    url: String,
}

/// One game in `g/N.json`. The ready page stored next to it is not read: browsers load it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// Catalog identifier.
    pub id: String,
    /// Title; empty when only the verdict about a Steam number is known.
    pub name: String,
    status: String,
    tone: String,
    alert: Option<EntryAlert>,
    page: String,
}

/// One `g/N.json` file.
pub type GamesFile = HashMap<String, Entry>;

/// One row of `find/N.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindRow {
    id: String,
    name: String,
    status: String,
    tone: String,
    alert: String,
    reviews: u64,
    alternatives: String,
}

/// One search answer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SearchHit {
    /// Catalog identifier.
    pub id: String,
    /// Title.
    pub title: String,
    /// Status.
    pub status: String,
    /// Status colour.
    pub tone: Tone,
    /// Warning kind, when there is one.
    pub alert: Option<AlertKind>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Rule {
    s: Vec<u64>,
    n: Vec<String>,
    c: Vec<String>,
    p: u8,
    note: String,
}

/// `rules.json`: what the catalog says about games it may not list by name.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Rules {
    except: HashSet<String>,
    rules: Vec<Rule>,
}

/// File number of a text: FNV-1a of its UTF-8 bytes, as in the site's build script.
#[must_use]
pub fn shard_of(text: &str, parts: u32) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    hash % parts.max(1)
}

/// Title form used for comparison: no marks, punctuation or letter case.
#[must_use]
pub fn name_key(name: &str) -> String {
    let mapped: String = name
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '™' | '®' | '©' | '\'' | '’' | '`'))
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                ' '
            }
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True for a well-formed catalog identifier.
#[must_use]
pub fn is_catalog_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Search file for a title or query: the one of its longest word.
#[must_use]
pub fn find_shard(key: &str, meta: &Meta) -> Option<u32> {
    let word = key
        .split_whitespace()
        .filter(|word| word.chars().count() >= meta.word)
        .max_by_key(|word| word.chars().count())?;
    let start: String = word.chars().take(meta.word).collect();
    Some(shard_of(&start, meta.parts.find))
}

/// Reads a search file, skipping rows it cannot understand.
#[must_use]
pub fn parse_find_rows(rows: Vec<Vec<Value>>) -> Vec<FindRow> {
    let text = |row: &[Value], index: usize| {
        row.get(index)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    rows.iter()
        .filter(|row| is_catalog_id(row.first().and_then(Value::as_str).unwrap_or_default()))
        .map(|row| FindRow {
            id: text(row, 0),
            name: text(row, 1),
            status: text(row, 2),
            tone: text(row, 3),
            alert: text(row, 4),
            reviews: row.get(5).and_then(Value::as_u64).unwrap_or(0),
            alternatives: text(row, 6),
        })
        .collect()
}

/// The game with exactly this title, ignoring case and punctuation.
#[must_use]
pub fn exact_title<'a>(rows: &'a [FindRow], key: &str) -> Option<&'a str> {
    rows.iter()
        .filter(|row| name_key(&row.name) == key)
        .max_by_key(|row| row.reviews)
        .map(|row| row.id.as_str())
}

/// Rows where every word of the query starts a word of the title, best first.
#[must_use]
pub fn search_rows(rows: &[FindRow], query: &str, limit: usize) -> Vec<SearchHit> {
    let key = name_key(query);
    let wanted: Vec<&str> = key.split_whitespace().collect();
    let mut found: Vec<(u8, &FindRow)> = rows
        .iter()
        .filter_map(|row| {
            let title = name_key(&row.name);
            let all = name_key(&format!("{} {}", row.name, row.alternatives));
            let words: Vec<&str> = all.split_whitespace().collect();
            let matches = wanted
                .iter()
                .all(|query_word| words.iter().any(|word| word.starts_with(query_word)));
            let rank = if title == key {
                0
            } else if title.starts_with(&key) {
                1
            } else {
                2
            };
            (matches && !wanted.is_empty()).then_some((rank, row))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.reviews.cmp(&a.1.reviews)));
    found
        .into_iter()
        .take(limit)
        .map(|(_, row)| SearchHit {
            id: row.id.clone(),
            title: row.name.clone(),
            status: row.status.clone(),
            tone: Tone::from_name(&row.tone),
            alert: AlertKind::from_name(&row.alert),
        })
        .collect()
}

/// A link of the catalog: its own pages may use its own address, others must be safe to show.
fn catalog_link(base: &Url, value: &str) -> String {
    if value.starts_with(base.as_str()) && Url::parse(value).is_ok() {
        return value.to_owned();
    }
    safe_card_link(value).unwrap_or_default()
}

impl Entry {
    /// Builds the summary kept about the game. `fallback` names a game the catalog knows only by
    /// its number.
    #[must_use]
    pub fn card(&self, base: &Url, provider: &str, fallback: &str, now_ms: i64) -> GameCard {
        let title = if self.name.is_empty() {
            fallback
        } else {
            &self.name
        };
        let mut card = GameCard::new(self.id.clone(), GameSource::Catalog, title, now_ms);
        provider.clone_into(&mut card.provider);
        card.status = limited(&self.status, MAX_LABEL_CHARS);
        card.tone = Tone::from_name(&self.tone);
        card.page_url = catalog_link(base, &self.page);
        if let Ok(mut embed) = base.join("ua/embed") {
            embed.query_pairs_mut().append_pair("g", &self.id);
            card.embed_url = embed.into();
        }
        let alert = self.alert.as_ref().and_then(|alert| {
            let kind = AlertKind::from_name(&alert.kind)?;
            let text = if alert.text.is_empty() {
                NOT_RECOMMENDED_FALLBACK
            } else {
                &alert.text
            };
            Some(GameAlert {
                kind,
                label: limited(&alert.label, MAX_LABEL_CHARS),
                text: limited(text, MAX_NOTE_CHARS),
                source: limited(&alert.source, MAX_NOTE_CHARS),
                source_url: safe_card_link(&alert.url).unwrap_or_default(),
            })
        });
        if let Some(alert) = alert {
            card.set_alert(alert);
        }
        card
    }
}

impl Rules {
    /// The catalog's rule for a title, Steam number or company names.
    #[must_use]
    pub fn verdict(
        &self,
        title: &str,
        steam: Option<u64>,
        companies: &[String],
        provider: &str,
    ) -> Option<GameAlert> {
        let key = name_key(title);
        let joined = companies.join(" ").to_lowercase();
        self.rules
            .iter()
            .find(|rule| {
                rule.p == 0
                    && (steam.is_some_and(|app| rule.s.contains(&app)) || rule.n.contains(&key))
            })
            .or_else(|| {
                self.rules.iter().find(|rule| {
                    rule.p != 0
                        && (rule.c.iter().any(|name| joined.contains(name.as_str()))
                            || rule.n.iter().any(|name| key.starts_with(name.as_str())))
                })
            })
            .map(|rule| GameAlert {
                kind: AlertKind::NotRecommended,
                label: "Не раджу".to_owned(),
                text: limited(
                    if rule.note.is_empty() {
                        NOT_RECOMMENDED_FALLBACK
                    } else {
                        &rule.note
                    },
                    MAX_NOTE_CHARS,
                ),
                source: provider.to_owned(),
                source_url: String::new(),
            })
    }

    /// Author names worth looking up in the companies list.
    #[must_use]
    pub fn names_to_check(&self, authors: &[String]) -> Vec<String> {
        authors
            .iter()
            .map(|name| name.trim().to_lowercase())
            .filter(|name| {
                name.chars().count() >= MIN_MATCHED_NAME_CHARS && !self.except.contains(name)
            })
            .collect()
    }
}

/// The caution shown when an author is called the same as a listed company. Only a name matches
/// here, and nicknames repeat, so it must not read as a verdict.
#[must_use]
pub fn same_name_alert() -> GameAlert {
    GameAlert {
        kind: AlertKind::Question,
        label: "Перевірте розробника".to_owned(),
        text: SAME_NAME_NOTE.to_owned(),
        source: "База VARTA".to_owned(),
        source_url: "https://varta.games/".to_owned(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn meta() -> Meta {
        serde_json::from_value(json!({
            "version": 1, "word": 2, "parts": {"games": 1024, "find": 512, "names": 128}
        }))
        .unwrap()
    }

    fn rows() -> Vec<FindRow> {
        let value = json!([
            ["s1", "Mansion", "Українізатор", "ok", "", 9000, ""],
            [
                "s275850",
                "No Man's Sky",
                "У роботі",
                "wip",
                "",
                300,
                "NMS Безмежне небо"
            ],
            [
                "s1924360",
                "Погана гра",
                "Ворожий розробник",
                "bad",
                "hostile",
                5,
                ""
            ],
            ["../bad", "Зламаний рядок", "", "", "", 0, ""]
        ]);
        parse_find_rows(serde_json::from_value(value).unwrap())
    }

    fn base() -> Url {
        Url::parse("https://example.org/").unwrap()
    }

    #[test]
    fn file_numbers_match_the_site() {
        // Computed separately with the site's Python function and with JavaScript.
        assert_eq!(shard_of("s275850", 128), 101);
        assert_eq!(shard_of("s275850", 1024), 613);
        assert_eq!(shard_of("їж", 512), 159);
    }

    #[test]
    fn titles_compare_without_marks_and_case() {
        assert_eq!(name_key("No Man's Sky™"), "no mans sky");
        assert_eq!(name_key("  Ґанок: Їжак! "), "ґанок їжак");
    }

    #[test]
    fn the_longest_word_chooses_the_search_file() {
        let meta = meta();
        assert_eq!(
            find_shard("no mans", &meta),
            Some(shard_of("ma", meta.parts.find))
        );
        assert_eq!(find_shard("a", &meta), None, "too short to look up");
    }

    #[test]
    fn a_broken_row_is_skipped() {
        assert_eq!(rows().len(), 3);
    }

    #[test]
    fn search_finds_word_beginnings_and_other_names() {
        let rows = rows();
        assert_eq!(search_rows(&rows, "no man", 5)[0].id, "s275850");
        assert_eq!(search_rows(&rows, "man", 5).len(), 2);
        assert_eq!(search_rows(&rows, "безмежне", 5)[0].id, "s275850");
        assert!(search_rows(&rows, "an", 5).is_empty(), "only word starts");
        assert!(search_rows(&rows, "!!!", 5).is_empty());
        let hostile = &search_rows(&rows, "погана", 5)[0];
        assert_eq!(hostile.alert, Some(AlertKind::Hostile));
        assert_eq!(hostile.tone, Tone::Bad);
    }

    #[test]
    fn an_exact_title_is_found_in_any_case() {
        assert_eq!(
            exact_title(&rows(), &name_key("NO MAN’S SKY")),
            Some("s275850")
        );
        assert_eq!(exact_title(&rows(), "no man"), None);
    }

    #[test]
    fn an_entry_becomes_a_small_card_with_the_address_of_its_page() {
        let entry: Entry = serde_json::from_value(json!({
            "id": "s275850", "name": "No Man's Sky", "status": "Редагують: 70%", "tone": "wip",
            "page": "https://example.org/ua/g/s275850", "alert": null,
            "html": "<section>ця сторінка лишається на сайті каталогу</section>"
        }))
        .unwrap();
        let card = entry.card(&base(), "Каталог", "", 5);
        assert_eq!(card.title, "No Man's Sky");
        assert_eq!(card.tone, Tone::Wip);
        assert_eq!(card.embed_url, "https://example.org/ua/embed?g=s275850");
        assert_eq!(card.page_url, "https://example.org/ua/g/s275850");
        assert!(!serde_json::to_string(&card).unwrap().contains("section"));
    }

    #[test]
    fn a_verdict_without_a_title_still_warns() {
        let entry: Entry = serde_json::from_value(json!({
            "id": "s66", "name": "", "status": "Ворожий розробник", "tone": "bad",
            "alert": {"kind": "hostile", "label": "Ворожий розробник", "text": "Не купуйте.",
                      "source": "VARTA", "url": "https://varta.games/"}
        }))
        .unwrap();
        let card = entry.card(&base(), "Каталог", "Гра зі Steam", 5);
        assert_eq!(card.title, "Гра зі Steam");
        let alert = card.alert.unwrap();
        assert_eq!(
            (alert.kind, alert.text.as_str()),
            (AlertKind::Hostile, "Не купуйте.")
        );
        assert_eq!(alert.source_url, "https://varta.games/");
    }

    #[test]
    fn rules_follow_the_site() {
        let rules: Rules = serde_json::from_value(json!({
            "except": ["aspyr media"],
            "rules": [
                {"s": [700], "n": ["окрема гра"], "c": [], "p": 0, "note": "Пояснення гри."},
                {"s": [], "n": ["genshin"], "c": ["hoyoverse"], "p": 1, "note": "Пояснення правила."}
            ]
        }))
        .unwrap();
        let text = |title: &str, steam, companies: &[&str]| {
            let names: Vec<String> = companies.iter().map(|name| (*name).to_owned()).collect();
            rules
                .verdict(title, steam, &names, "Каталог")
                .map(|alert| alert.text)
        };
        assert_eq!(text("Окрема гра!", None, &[]).unwrap(), "Пояснення гри.");
        assert_eq!(text("Будь-яка", Some(700), &[]).unwrap(), "Пояснення гри.");
        assert_eq!(
            text("Genshin Impact 2", None, &[]).unwrap(),
            "Пояснення правила."
        );
        assert_eq!(
            text("Нова", None, &["HoYoverse Studio"]).unwrap(),
            "Пояснення правила."
        );
        assert_eq!(text("Нова", None, &["Добрий автор"]), None);
        let authors = [
            "Aspyr Media".to_owned(),
            "ava".to_owned(),
            "Злий видавець".to_owned(),
        ];
        assert_eq!(rules.names_to_check(&authors), ["злий видавець"]);
    }
}
