//! The subscribers of the owner's Donatello page (`GET /subscribers`, В-543, В-578), for the
//! panel only.
//!
//! The list is read when the owner asks for it and is kept nowhere. It gives nobody anything on
//! the site: a subscriber is known here only by a name they typed, while people of the site are
//! told apart by a permanent id.
//!
//! Donatello describes the answer only behind its sign-in and no open client reads it, so the
//! names of the fields are taken widely, and an answer that still makes no sense comes back as the
//! names of its fields, without a single value, for the owner to pass on.

use crate::app::App;
use crate::donatello::{DonatelloError, MAX_NAME_CHARS, ask, shorten};
use serde::Serialize;
use serde_json::{Map, Value};

/// Most subscribers shown.
const MAX_PEOPLE: usize = 500;
/// Longest level name shown.
const MAX_TIER_CHARS: usize = 60;
/// Most field names passed on from an answer nobody understood.
const MAX_FIELDS: usize = 30;
/// Longest field name passed on.
const MAX_FIELD_CHARS: usize = 40;

/// One subscriber as Donatello names them; any of these may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Subscriber {
    /// Name on Donatello.
    pub name: String,
    /// The subscription's level.
    pub tier: String,
    /// The name on Twitch the subscriber typed.
    pub twitch: String,
    /// The name on Discord the subscriber typed.
    pub discord: String,
}

/// What the panel shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Subscribers {
    /// The subscribers, in Donatello's order.
    pub people: Vec<Subscriber>,
    /// Donatello listed more than are shown here.
    pub more: bool,
    /// Names of the fields of an answer that could not be read; empty when it was.
    pub unknown: Vec<String>,
}

/// Asks Donatello for the subscribers; `None` when no key is saved.
///
/// # Errors
/// Fails when Donatello refuses, cannot be reached, or the key cannot be read.
pub async fn read(app: &App) -> Result<Option<Subscribers>, DonatelloError> {
    Ok(ask(app, "subscribers").await?.as_ref().map(understand))
}

fn understand(answer: &Value) -> Subscribers {
    let Some(rows) = rows(answer) else {
        return Subscribers {
            unknown: field_names(answer.as_object()),
            ..Subscribers::default()
        };
    };
    let mut people: Vec<Subscriber> = rows
        .iter()
        .filter_map(Value::as_object)
        .map(|row| Subscriber {
            name: text(
                row,
                &["clientName", "name", "nickname", "subscriberName"],
                MAX_NAME_CHARS,
            ),
            tier: text(
                row,
                &["tierName", "tier", "level", "levelName", "subscriptionName"],
                MAX_TIER_CHARS,
            ),
            twitch: text(row, &["twitchName", "twitch"], MAX_NAME_CHARS),
            discord: text(row, &["discordName", "discord"], MAX_NAME_CHARS),
        })
        .filter(|person| *person != Subscriber::default())
        .collect();
    let unknown = if people.is_empty() && !rows.is_empty() {
        field_names(rows.iter().find_map(Value::as_object))
    } else {
        Vec::new()
    };
    let total = answer["total"]
        .as_u64()
        .and_then(|total| usize::try_from(total).ok())
        .unwrap_or(0);
    let more = people.len() > MAX_PEOPLE || total > rows.len();
    people.truncate(MAX_PEOPLE);
    Subscribers {
        people,
        more,
        unknown,
    }
}

/// The list inside the answer: under its likely names, else the only list there is.
fn rows(answer: &Value) -> Option<&Vec<Value>> {
    ["subscribers", "content", "clients"]
        .iter()
        .find_map(|name| answer[name].as_array())
        .or_else(|| answer.as_array())
        .or_else(|| {
            let mut lists = answer.as_object()?.values().filter_map(Value::as_array);
            lists.next().filter(|_| lists.next().is_none())
        })
}

/// The first of `names` that holds text, a number, or a thing with a name of its own.
fn text(row: &Map<String, Value>, names: &[&str], longest: usize) -> String {
    names
        .iter()
        .filter_map(|name| match row.get(*name)? {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            Value::Object(inner) => ["name", "title"]
                .iter()
                .find_map(|name| inner.get(*name)?.as_str())
                .map(str::to_owned),
            _ => None,
        })
        .map(|text| shorten(&text, longest))
        .find(|text| !text.is_empty())
        .unwrap_or_default()
}

/// Field names only, and only those that look like field names: a list keyed by people's names
/// must not leak them.
fn field_names(object: Option<&Map<String, Value>>) -> Vec<String> {
    object
        .into_iter()
        .flat_map(Map::keys)
        .filter(|name| {
            name.len() <= MAX_FIELD_CHARS
                && name.starts_with(|c: char| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .take(MAX_FIELDS)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn subscribers_are_read_under_any_of_the_likely_names() {
        let read = understand(&json!({"subscribers": [
            {"clientName": " Оля\u{202e} ", "tier": "Сирник", "twitchName": "olia_live", "discordName": "olia"},
            {"name": "Тарас", "tier": {"name": "Вареник", "price": 100}, "twitchName": null},
            {"nickname": "Леся", "tier": 2},
            "сміття",
            {"clientName": "", "amount": 50}
        ]}));
        assert_eq!(read.people.len(), 3, "{read:?}");
        assert_eq!(read.people[0].name, "Оля");
        assert_eq!(read.people[0].tier, "Сирник");
        assert_eq!(read.people[0].twitch, "olia_live");
        assert_eq!(read.people[0].discord, "olia");
        assert_eq!(read.people[1].tier, "Вареник");
        assert_eq!(read.people[2].tier, "2");
        assert!(read.unknown.is_empty() && !read.more);
    }

    #[test]
    fn a_page_of_a_longer_list_says_so_and_an_empty_list_is_understood() {
        let read =
            understand(&json!({"content": [{"clientName": "Оля"}], "total": 40, "pages": 2}));
        assert!(read.more);
        assert_eq!(
            understand(&json!({"subscribers": []})),
            Subscribers::default()
        );
        assert_eq!(
            understand(&json!([{"clientName": "Оля"}])).people[0].name,
            "Оля"
        );
        let many: Vec<Value> = (0..600)
            .map(|n| json!({"clientName": format!("Л{n}")}))
            .collect();
        let read = understand(&json!({ "people": many }));
        assert_eq!((read.people.len(), read.more), (MAX_PEOPLE, true));
    }

    #[test]
    fn an_unknown_answer_gives_field_names_and_never_values() {
        let read = understand(
            &json!({"subscribers": [{"fullName": "Таємна Людина", "level_id": 3, "Оля": 1,
            "Ivan": 1, "дуже довга назва": 1}]}),
        );
        assert!(read.people.is_empty());
        assert_eq!(read.unknown, ["fullName", "level_id"]);
        assert!(!format!("{read:?}").contains("Таємна"));
        let read = understand(&json!({"success": true, "items": {"olia": 1}}));
        assert_eq!(read.unknown, ["items", "success"]);
        assert_eq!(understand(&json!(null)), Subscribers::default());
    }
}
