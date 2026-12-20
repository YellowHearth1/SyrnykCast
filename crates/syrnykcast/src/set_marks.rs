//! The author's marks on sets of stickers and emoji, and the protection of authors' files
//! (requirements В-767…В-769).
//!
//! Every file of a set is protected from downloading until its author marks it «Вільне до
//! завантаження»; «Зроблено за допомогою ШІ» tells viewers the pictures were generated with
//! artificial intelligence. Marks of subscribers' own packs live with the packs in the database;
//! the channel's emoji and stickers, whose author is the streamer, keep theirs in one setting.
//!
//! Protection makes copying harder; it cannot stop a screenshot. It never tracks who looked at or
//! tried to save a picture and sends nothing anywhere. A new set does refuse a file that is a
//! byte-for-byte copy of somebody else's protected picture ([`foreign_protected`]); changed
//! copies are not recognised.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use syrnyk_core::sticker_access::{Marks, SetKind};

/// Settings key of [`ChannelMarks`].
const KEY: &str = "set_marks";

/// Why a picture was refused, for the person who added it.
pub const COPY_REFUSED: &str = "Цей файл байт у байт збігається з чужою наліпкою чи емоджі, яку \
     автор захистив від завантаження. Додайте власну роботу або попросіть автора позначити свою \
     «Вільне до завантаження».";

/// The streamer's marks on the channel's own emoji and stickers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelMarks {
    /// Marks of the whole emoji set.
    pub emoji: Marks,
    /// Marks of the whole sticker set.
    pub stickers: Marks,
    /// Marks of single emoji, by name; an emoji without marks is not listed.
    pub emoji_items: BTreeMap<String, Marks>,
    /// Marks of single stickers, by name.
    pub sticker_items: BTreeMap<String, Marks>,
}

impl ChannelMarks {
    /// Marks of the whole set of this kind.
    #[must_use]
    pub const fn set(&self, kind: SetKind) -> Marks {
        match kind {
            SetKind::Emoji => self.emoji,
            SetKind::Stickers => self.stickers,
        }
    }

    /// The marks the streamer put on this picture alone.
    #[must_use]
    pub fn own(&self, kind: SetKind, name: &str) -> Marks {
        self.items(kind).get(name).copied().unwrap_or_default()
    }

    /// The marks viewers see on this picture: its own and its set's.
    #[must_use]
    pub fn shown(&self, kind: SetKind, name: &str) -> Marks {
        self.own(kind, name).with(self.set(kind))
    }

    const fn items(&self, kind: SetKind) -> &BTreeMap<String, Marks> {
        match kind {
            SetKind::Emoji => &self.emoji_items,
            SetKind::Stickers => &self.sticker_items,
        }
    }

    const fn items_mut(&mut self, kind: SetKind) -> &mut BTreeMap<String, Marks> {
        match kind {
            SetKind::Emoji => &mut self.emoji_items,
            SetKind::Stickers => &mut self.sticker_items,
        }
    }
}

/// The streamer's marks on the channel's own sets.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<ChannelMarks, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Marks the whole emoji or sticker set of the channel.
///
/// # Errors
/// Fails when the database fails.
pub async fn mark_set(app: &App, actor: &str, kind: SetKind, marks: Marks) -> Result<(), AppError> {
    let mut stored = load(app).await?;
    match kind {
        SetKind::Emoji => stored.emoji = marks,
        SetKind::Stickers => stored.stickers = marks,
    }
    app.save_setting(KEY, &stored).await?;
    app.audit(actor, "set.marks", kind_name(kind), &describe(marks))
        .await
}

/// Marks one emoji or sticker of the channel; no marks removes its entry.
///
/// # Errors
/// Fails when the database fails.
pub async fn mark_item(
    app: &App,
    actor: &str,
    kind: SetKind,
    name: &str,
    marks: Marks,
) -> Result<(), AppError> {
    let mut stored = load(app).await?;
    if marks.is_empty() {
        stored.items_mut(kind).remove(name);
    } else {
        stored.items_mut(kind).insert(name.to_owned(), marks);
    }
    app.save_setting(KEY, &stored).await?;
    app.audit(actor, "picture.marks", name, &describe(marks))
        .await
}

/// Drops the marks of a picture the streamer removed, so a new picture with its name starts clean.
///
/// # Errors
/// Fails when the database fails.
pub async fn forget_item(app: &App, kind: SetKind, name: &str) -> Result<(), AppError> {
    let mut stored = load(app).await?;
    if stored.items_mut(kind).remove(name).is_some() {
        app.save_setting(KEY, &stored).await?;
    }
    Ok(())
}

/// Whether any of these files is a picture of somebody else's set that its author protected from
/// downloading (В-767). `person_id` adds the picture; `owns_channel` is true for the streamer, the
/// author of the channel's own sets. Compares exact bytes through the content hash.
///
/// # Errors
/// Fails when the database fails.
pub async fn foreign_protected(
    app: &App,
    hashes: Vec<String>,
    person_id: String,
    owns_channel: bool,
) -> Result<bool, AppError> {
    let channel = if owns_channel {
        Vec::new()
    } else {
        let wanted = hashes.clone();
        app.db
            .run(move |db| {
                let mut found = Vec::new();
                for (table, kind) in [("emotes", SetKind::Emoji), ("stickers", SetKind::Stickers)] {
                    let mut statement =
                        db.prepare(&format!("SELECT name FROM {table} WHERE hash = ?1"))?;
                    for hash in &wanted {
                        let names = statement
                            .query_map([hash], |row| row.get::<_, String>(0))?
                            .collect::<rusqlite::Result<Vec<_>>>()?;
                        found.extend(names.into_iter().map(|name| (kind, name)));
                    }
                }
                Ok(found)
            })
            .await?
    };
    if !channel.is_empty() {
        let marks = load(app).await?;
        if channel
            .iter()
            .any(|(kind, name)| !marks.shown(*kind, name).free_download)
        {
            return Ok(true);
        }
    }
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT 1 FROM pack_items i JOIN packs p ON p.id = i.pack_id
                 WHERE i.hash = ?1 AND p.person_id <> ?2 AND p.free_download = 0 AND i.free_download = 0
                 LIMIT 1",
            )?;
            for hash in &hashes {
                if statement.exists(rusqlite::params![hash, person_id])? {
                    return Ok(true);
                }
            }
            Ok(false)
        })
        .await?)
}

const fn kind_name(kind: SetKind) -> &'static str {
    match kind {
        SetKind::Emoji => "emoji",
        SetKind::Stickers => "stickers",
    }
}

/// The marks in words for the audit log.
fn describe(marks: Marks) -> String {
    match (marks.free_download, marks.ai_made) {
        (false, false) => "без позначок".to_owned(),
        (true, false) => "вільне до завантаження".to_owned(),
        (false, true) => "зроблено за допомогою ШІ".to_owned(),
        (true, true) => "вільне до завантаження; зроблено за допомогою ШІ".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_shows_its_own_marks_and_the_set_marks_of_its_kind() {
        let mut marks = ChannelMarks {
            stickers: Marks {
                free_download: false,
                ai_made: true,
            },
            ..ChannelMarks::default()
        };
        marks.items_mut(SetKind::Stickers).insert(
            "kit".into(),
            Marks {
                free_download: true,
                ai_made: false,
            },
        );
        assert_eq!(
            marks.shown(SetKind::Stickers, "kit"),
            Marks {
                free_download: true,
                ai_made: true
            }
        );
        assert_eq!(
            marks.shown(SetKind::Stickers, "pes"),
            Marks {
                free_download: false,
                ai_made: true
            }
        );
        // Emoji with the same name are another set and carry nothing from the stickers.
        assert_eq!(marks.shown(SetKind::Emoji, "kit"), Marks::default());
        let text = serde_json::to_string(&marks).unwrap();
        assert_eq!(serde_json::from_str::<ChannelMarks>(&text).unwrap(), marks);
        assert_eq!(
            serde_json::from_str::<ChannelMarks>("{}").unwrap(),
            ChannelMarks::default()
        );
    }
}
