//! Досягнення: automatic ones for activity and time on the channel, and the streamer's own, such
//! as «Встановити Linux», given by hand. A person shows up to [`MAX_SHOWN`] of them next to their
//! name and picks a name colour of their own.
//!
//! The kinds of automatic achievements: message counts, time spent and time since joining.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;
use thiserror::Error;

/// Most achievements shown next to a name.
pub const MAX_SHOWN: usize = 3;
/// Longest title of an own achievement.
const MAX_TITLE_CHARS: usize = 48;
/// Longest description of an own achievement.
const MAX_DESCRIPTION_CHARS: usize = 200;
/// Most own achievements on one channel.
const MAX_CUSTOM: i64 = 200;
const DAY_MS: i64 = 86_400_000;

/// Icons an own achievement may use; all of them are in `web/assets/icons.svg`.
pub const BADGE_ICONS: &[&str] = &[
    "trophy-outline",
    "medal-outline",
    "star-outline",
    "heart-outline",
    "fire",
    "rocket-launch-outline",
    "crown",
    "linux",
    "gamepad-variant-outline",
    "music-note",
    "coffee-outline",
    "paw",
    "palette-outline",
    "party-popper",
    "cake-variant-outline",
    "flag-checkered",
    "weather-night",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Messages,
    WatchMinutes,
    DaysSinceJoined,
}

struct Automatic {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    title_en: &'static str,
    description_en: &'static str,
    icon: &'static str,
    measure: Measure,
    goal: i64,
}

const AUTOMATIC: &[Automatic] = &[
    Automatic {
        id: "messages-1",
        title: "Перше слово",
        description: "Написати перше повідомлення в чаті.",
        title_en: "First word",
        description_en: "Write a first message in chat.",
        icon: "message-text-outline",
        measure: Measure::Messages,
        goal: 1,
    },
    Automatic {
        id: "messages-100",
        title: "Співрозмовник",
        description: "Надіслати 100 повідомлень.",
        title_en: "Good company",
        description_en: "Send 100 messages.",
        icon: "forum-outline",
        measure: Measure::Messages,
        goal: 100,
    },
    Automatic {
        id: "messages-1000",
        title: "Тисяча повідомлень",
        description: "Надіслати 1000 повідомлень.",
        title_en: "A thousand messages",
        description_en: "Send 1,000 messages.",
        icon: "forum-outline",
        measure: Measure::Messages,
        goal: 1_000,
    },
    Automatic {
        id: "messages-10000",
        title: "Голос чату",
        description: "Надіслати 10 000 повідомлень.",
        title_en: "Voice of the chat",
        description_en: "Send 10,000 messages.",
        icon: "trophy-outline",
        measure: Measure::Messages,
        goal: 10_000,
    },
    Automatic {
        id: "watch-60",
        title: "Перша година",
        description: "Провести годину на етері.",
        title_en: "First hour",
        description_en: "Spend an hour on a live stream.",
        icon: "clock-outline",
        measure: Measure::WatchMinutes,
        goal: 60,
    },
    Automatic {
        id: "watch-300",
        title: "П'ять годин",
        description: "Провести 5 годин на етерах.",
        title_en: "Five hours",
        description_en: "Spend 5 hours on live streams.",
        icon: "clock-outline",
        measure: Measure::WatchMinutes,
        goal: 300,
    },
    Automatic {
        id: "watch-1440",
        title: "Доба з нами",
        description: "Провести 24 години на етерах.",
        title_en: "A day with us",
        description_en: "Spend 24 hours on live streams.",
        icon: "medal-outline",
        measure: Measure::WatchMinutes,
        goal: 1_440,
    },
    Automatic {
        id: "watch-6000",
        title: "Сто годин",
        description: "Провести 100 годин на етерах.",
        title_en: "A hundred hours",
        description_en: "Spend 100 hours on live streams.",
        icon: "trophy-outline",
        measure: Measure::WatchMinutes,
        goal: 6_000,
    },
    Automatic {
        id: "days-30",
        title: "Місяць разом",
        description: "Минув місяць від першого входу на сайт.",
        title_en: "A month together",
        description_en: "A month since the first sign-in.",
        icon: "calendar-heart",
        measure: Measure::DaysSinceJoined,
        goal: 30,
    },
    Automatic {
        id: "days-365",
        title: "Рік разом",
        description: "Минув рік від першого входу на сайт.",
        title_en: "A year together",
        description_en: "A year since the first sign-in.",
        icon: "cake-variant-outline",
        measure: Measure::DaysSinceJoined,
        goal: 365,
    },
];

/// Why a change was refused; the text is shown to the streamer or the viewer.
#[derive(Debug, Error)]
pub enum AchievementError {
    /// Database or randomness failure.
    #[error(transparent)]
    Internal(#[from] AppError),
    /// The input cannot be used.
    #[error("{0}")]
    Invalid(String),
    /// No such achievement or person.
    #[error("not found")]
    NotFound,
}

impl From<crate::db::DbError> for AchievementError {
    fn from(error: crate::db::DbError) -> Self {
        Self::Internal(error.into())
    }
}

/// One achievement as pages show it.
#[derive(Debug, Clone, Serialize)]
pub struct AchievementView {
    /// Identifier.
    pub id: String,
    /// Title in Ukrainian, or as the streamer wrote it.
    pub title: String,
    /// What it is for.
    pub description: String,
    /// English title for built-in achievements, empty for the streamer's own.
    pub title_en: String,
    /// English description for built-in achievements.
    pub description_en: String,
    /// Icon name from the sprite, empty when an image is used.
    pub icon: String,
    /// Hash of an uploaded picture.
    pub image: Option<String>,
    /// Earned by activity rather than given by hand.
    pub automatic: bool,
}

/// What the streamer fills in for an own achievement.
#[derive(Debug, Clone, Deserialize)]
pub struct CustomInput {
    /// Title.
    pub title: String,
    /// What it is for.
    #[serde(default)]
    pub description: String,
    /// Icon from [`BADGE_ICONS`], used when there is no picture.
    #[serde(default)]
    pub icon: String,
    /// Hash of a picture uploaded for it.
    #[serde(default)]
    pub image: Option<String>,
}

/// An achievement a person has.
#[derive(Debug, Clone, Serialize)]
pub struct Earned {
    /// Achievement id.
    pub id: String,
    /// When it was earned.
    pub earned_at: i64,
    /// Shown next to the name.
    pub shown: bool,
    /// Given by hand, so it can be taken back.
    pub given: bool,
}

/// A person's public profile.
#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    /// Person id.
    pub id: String,
    /// Name.
    pub display_name: String,
    /// Picture hash.
    pub avatar: Option<String>,
    /// Chosen name colour.
    pub name_color: Option<String>,
    /// A paid subscriber's saved gradient and texture; the chat shows it only
    /// while the subscription lasts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_style: Option<syrnyk_core::name_style::NameStyle>,
    /// The saved name font (В-587), for the editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_font: Option<String>,
    /// The saved plate under the name, for the editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_plate: Option<syrnyk_core::name_plate::NamePlate>,
    /// First sign-in.
    pub joined_at: i64,
    /// Messages written while signed in.
    pub messages: i64,
    /// Minutes spent on live streams.
    pub watch_minutes: i64,
    /// Achievements, oldest first.
    pub achievements: Vec<Earned>,
    /// Names the person had before, the latest first (В-536).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub earlier_names: Vec<crate::people::EarlierName>,
}

fn automatic_view(item: &Automatic) -> AchievementView {
    AchievementView {
        id: item.id.to_owned(),
        title: item.title.to_owned(),
        description: item.description.to_owned(),
        title_en: item.title_en.to_owned(),
        description_en: item.description_en.to_owned(),
        icon: item.icon.to_owned(),
        image: None,
        automatic: true,
    }
}

/// Every achievement the channel has: built-in ones first.
///
/// # Errors
/// Fails when the database fails.
pub async fn catalog(app: &App) -> Result<Vec<AchievementView>, AppError> {
    let mut list: Vec<AchievementView> = AUTOMATIC.iter().map(automatic_view).collect();
    let custom = app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, title, description, icon, image_hash FROM achievements ORDER BY created_at",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(AchievementView {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    description: row.get(2)?,
                    title_en: String::new(),
                    description_en: String::new(),
                    icon: row.get(3)?,
                    image: row.get(4)?,
                    automatic: false,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    list.extend(custom);
    Ok(list)
}

fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn checked(input: CustomInput) -> Result<CustomInput, AchievementError> {
    let title = clean(&input.title, MAX_TITLE_CHARS);
    if title.is_empty() {
        return Err(AchievementError::Invalid("Дайте досягненню назву.".into()));
    }
    let image = input
        .image
        .filter(|hash| hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()));
    let icon = if BADGE_ICONS.contains(&input.icon.as_str()) {
        input.icon
    } else if image.is_some() {
        String::new()
    } else {
        BADGE_ICONS[0].to_owned()
    };
    Ok(CustomInput {
        title,
        description: clean(&input.description, MAX_DESCRIPTION_CHARS),
        icon,
        image,
    })
}

/// Creates the streamer's own achievement.
///
/// # Errors
/// Fails on bad input, too many achievements or a database error.
pub async fn create(
    app: &App,
    actor: &str,
    input: CustomInput,
) -> Result<AchievementView, AchievementError> {
    let input = checked(input)?;
    let id = format!("c-{}", &random_id().map_err(AppError::from)?[..12]);
    let row = (id.clone(), input.clone(), actor.to_owned(), now_ms());
    let created = app
        .db
        .run(move |db| {
            let count: i64 = db.query_row("SELECT COUNT(*) FROM achievements", [], |r| r.get(0))?;
            if count >= MAX_CUSTOM {
                return Ok(false);
            }
            db.execute(
                "INSERT INTO achievements (id, title, description, icon, image_hash, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![row.0, row.1.title, row.1.description, row.1.icon, row.1.image, row.2, row.3],
            )?;
            Ok(true)
        })
        .await?;
    if !created {
        return Err(AchievementError::Invalid(format!(
            "Можна мати щонайбільше {MAX_CUSTOM} власних досягнень."
        )));
    }
    app.audit(actor, "achievement_created", &id, &input.title)
        .await?;
    app.publish(ServerEvent::AchievementsChanged);
    Ok(AchievementView {
        id,
        title: input.title,
        description: input.description,
        title_en: String::new(),
        description_en: String::new(),
        icon: input.icon,
        image: input.image,
        automatic: false,
    })
}

/// Changes the streamer's own achievement.
///
/// # Errors
/// Fails on bad input, an unknown id or a database error.
pub async fn update(
    app: &App,
    actor: &str,
    id: String,
    input: CustomInput,
) -> Result<(), AchievementError> {
    let input = checked(input)?;
    let target = id.clone();
    let title = input.title.clone();
    let changed = app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE achievements SET title = ?2, description = ?3, icon = ?4, image_hash = ?5 WHERE id = ?1",
                params![target, input.title, input.description, input.icon, input.image],
            )
        })
        .await?;
    if changed == 0 {
        return Err(AchievementError::NotFound);
    }
    app.audit(actor, "achievement_changed", &id, &title).await?;
    app.publish(ServerEvent::AchievementsChanged);
    Ok(())
}

/// Removes the streamer's own achievement from everybody who had it.
///
/// # Errors
/// Fails on an unknown id or a database error.
pub async fn remove(app: &App, actor: &str, id: String) -> Result<(), AchievementError> {
    let target = id.clone();
    let removed = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            transaction.execute(
                "DELETE FROM person_achievements WHERE achievement_id = ?1",
                [&target],
            )?;
            let removed =
                transaction.execute("DELETE FROM achievements WHERE id = ?1", [&target])?;
            transaction.commit()?;
            Ok(removed)
        })
        .await?;
    if removed == 0 {
        return Err(AchievementError::NotFound);
    }
    app.audit(actor, "achievement_removed", &id, "").await?;
    app.publish(ServerEvent::AchievementsChanged);
    Ok(())
}

/// Gives the streamer's own achievement to a person.
///
/// # Errors
/// Fails when the achievement or the person does not exist, or on a database error.
pub async fn grant(
    app: &App,
    actor: &str,
    person_id: String,
    id: String,
) -> Result<bool, AchievementError> {
    let row = (person_id.clone(), id.clone(), actor.to_owned(), now_ms());
    let outcome = app
        .db
        .run(move |db| {
            let known: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM achievements WHERE id = ?1) AND EXISTS(SELECT 1 FROM people WHERE id = ?2)",
                (&row.1, &row.0),
                |r| r.get(0),
            )?;
            if !known {
                return Ok(None);
            }
            let added = db.execute(
                "INSERT OR IGNORE INTO person_achievements (person_id, achievement_id, earned_at, granted_by) VALUES (?1, ?2, ?3, ?4)",
                params![row.0, row.1, row.3, row.2],
            )?;
            Ok(Some(added > 0))
        })
        .await?;
    let added = outcome.ok_or(AchievementError::NotFound)?;
    if added {
        app.audit(
            actor,
            "achievement_granted",
            &format!("{person_id}:{id}"),
            "",
        )
        .await?;
        app.publish(ServerEvent::AchievementEarned {
            person_id,
            achievement_id: id,
        });
    }
    Ok(added)
}

/// Takes an achievement given by hand away from a person.
///
/// # Errors
/// Fails on a database error.
pub async fn revoke(
    app: &App,
    actor: &str,
    person_id: String,
    id: String,
) -> Result<bool, AchievementError> {
    let row = (person_id.clone(), id.clone());
    let removed = app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM person_achievements WHERE person_id = ?1 AND achievement_id = ?2 AND granted_by IS NOT NULL",
                (row.0, row.1),
            )
        })
        .await?;
    if removed > 0 {
        app.audit(
            actor,
            "achievement_revoked",
            &format!("{person_id}:{id}"),
            "",
        )
        .await?;
    }
    Ok(removed > 0)
}

/// People who hold an achievement, newest first.
///
/// # Errors
/// Fails on a database error.
pub async fn holders(app: &App, id: String) -> Result<Vec<(String, String, i64)>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT p.id, p.display_name, pa.earned_at FROM person_achievements pa JOIN people p ON p.id = pa.person_id
                 WHERE pa.achievement_id = ?1 ORDER BY pa.earned_at DESC LIMIT 500",
            )?;
            let rows = statement.query_map([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            rows.collect()
        })
        .await?)
}

/// Gives every automatic achievement a person has reached and announces the new ones.
async fn award_due(app: &App, person_id: String) -> Result<(), AppError> {
    let now = now_ms();
    let person = person_id.clone();
    let earned = app
        .db
        .run(move |db| {
            let stats: Option<(i64, i64, i64)> = db
                .query_row(
                    "SELECT message_count, watch_minutes, created_at FROM people WHERE id = ?1",
                    [&person],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            let Some((messages, minutes, joined)) = stats else {
                return Ok(Vec::new());
            };
            let days = (now - joined) / DAY_MS;
            // Most messages earn nothing new, so the ones already held are skipped without a write.
            let held: std::collections::HashSet<String> = db
                .prepare("SELECT achievement_id FROM person_achievements WHERE person_id = ?1")?
                .query_map([&person], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut earned = Vec::new();
            for item in AUTOMATIC {
                if held.contains(item.id) {
                    continue;
                }
                let value = match item.measure {
                    Measure::Messages => messages,
                    Measure::WatchMinutes => minutes,
                    Measure::DaysSinceJoined => days,
                };
                if value < item.goal {
                    continue;
                }
                let added = db.execute(
                    "INSERT OR IGNORE INTO person_achievements (person_id, achievement_id, earned_at) VALUES (?1, ?2, ?3)",
                    params![person, item.id, now],
                )?;
                if added > 0 {
                    earned.push(item.id);
                }
            }
            Ok(earned)
        })
        .await?;
    for id in earned {
        app.publish(ServerEvent::AchievementEarned {
            person_id: person_id.clone(),
            achievement_id: id.to_owned(),
        });
    }
    Ok(())
}

/// Counts a chat message a signed-in person wrote and gives what it earns.
///
/// # Errors
/// Fails on a database error.
pub async fn record_message(app: &App, person_id: String) -> Result<(), AppError> {
    let person = person_id.clone();
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET message_count = message_count + 1 WHERE id = ?1",
                [person],
            )
        })
        .await?;
    award_due(app, person_id).await
}

/// Adds time on a live stream to the people watching and gives what it earns.
///
/// # Errors
/// Fails on a database error.
pub async fn record_watching(app: &App, people: Vec<String>, minutes: i64) -> Result<(), AppError> {
    if people.is_empty() || minutes <= 0 {
        return Ok(());
    }
    let list = people.clone();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            {
                let mut statement = transaction.prepare(
                    "UPDATE people SET watch_minutes = watch_minutes + ?2 WHERE id = ?1",
                )?;
                for person in &list {
                    statement.execute((person, minutes))?;
                }
            }
            transaction.commit()
        })
        .await?;
    for person in people {
        award_due(app, person).await?;
    }
    Ok(())
}

/// A person's public profile with their achievements; checks time-based achievements first.
///
/// # Errors
/// Fails on a database error.
pub async fn profile(app: &App, person_id: String) -> Result<Option<Profile>, AppError> {
    award_due(app, person_id.clone()).await?;
    Ok(app
        .db
        .run(move |db| {
            let base = db
                .query_row(
                    "SELECT id, display_name, avatar_hash, name_color, created_at, message_count, watch_minutes, name_style, name_plate, name_font FROM people WHERE id = ?1",
                    [&person_id],
                    |row| {
                        let color: String = row.get(3)?;
                        Ok(Profile {
                            id: row.get(0)?,
                            display_name: row.get(1)?,
                            avatar: row.get(2)?,
                            name_color: (!color.is_empty()).then_some(color),
                            name_style: serde_json::from_str::<syrnyk_core::name_style::NameStyle>(
                                &row.get::<_, String>(7)?,
                            )
                            .ok()
                            .filter(syrnyk_core::name_style::NameStyle::is_valid),
                            name_font: Some(row.get::<_, String>(9)?)
                                .filter(|font| syrnyk_core::name_font::find(font).is_some()),
                            name_plate: serde_json::from_str::<syrnyk_core::name_plate::NamePlate>(
                                &row.get::<_, String>(8)?,
                            )
                            .ok()
                            .filter(|plate| !plate.is_empty()),
                            joined_at: row.get(4)?,
                            messages: row.get(5)?,
                            watch_minutes: row.get(6)?,
                            achievements: Vec::new(),
                            earlier_names: Vec::new(),
                        })
                    },
                )
                .optional()?;
            let Some(mut profile) = base else {
                return Ok(None);
            };
            let mut statement = db.prepare(
                "SELECT achievement_id, earned_at, shown, granted_by IS NOT NULL FROM person_achievements WHERE person_id = ?1 ORDER BY earned_at, achievement_id",
            )?;
            profile.achievements = statement
                .query_map([&person_id], |row| {
                    Ok(Earned {
                        id: row.get(0)?,
                        earned_at: row.get(1)?,
                        shown: row.get(2)?,
                        given: row.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            let mut statement = db.prepare(
                "SELECT old_name, changed_at FROM name_history WHERE person_id = ?1
                 ORDER BY changed_at DESC, rowid DESC LIMIT ?2",
            )?;
            profile.earlier_names = statement
                .query_map(
                    rusqlite::params![&person_id, crate::people::EARLIER_NAMES_SHOWN],
                    |row| {
                        Ok(crate::people::EarlierName {
                            name: row.get(0)?,
                            until: row.get(1)?,
                        })
                    },
                )?
                .collect::<rusqlite::Result<_>>()?;
            Ok(Some(profile))
        })
        .await?)
}

/// Normalises a name colour: `#rrggbb` in lower case, or nothing.
///
/// # Errors
/// Fails for anything that is not a six-digit hex colour.
pub fn parse_color(color: &str) -> Result<Option<String>, AchievementError> {
    let color = color.trim();
    if color.is_empty() {
        return Ok(None);
    }
    let hex = color.strip_prefix('#').unwrap_or(color);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(Some(format!("#{}", hex.to_ascii_lowercase())))
    } else {
        Err(AchievementError::Invalid(
            "Колір має бути у вигляді #ff8800.".into(),
        ))
    }
}

/// Saves what a person shows next to their name: up to [`MAX_SHOWN`] of their own achievements
/// and a name colour.
///
/// # Errors
/// Fails when an achievement is not theirs, there are too many, or on a database error.
pub async fn set_look(
    app: &App,
    person_id: String,
    shown: Vec<String>,
    color: Option<String>,
) -> Result<(), AchievementError> {
    let mut shown = shown;
    shown.dedup();
    if shown.len() > MAX_SHOWN {
        return Err(AchievementError::Invalid(format!(
            "Біля імені вміщається щонайбільше {MAX_SHOWN} значки."
        )));
    }
    let accepted = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            for id in &shown {
                let owned: bool = transaction.query_row(
                    "SELECT EXISTS(SELECT 1 FROM person_achievements WHERE person_id = ?1 AND achievement_id = ?2)",
                    (&person_id, id),
                    |row| row.get(0),
                )?;
                if !owned {
                    return Ok(false);
                }
            }
            transaction.execute(
                "UPDATE person_achievements SET shown = 0 WHERE person_id = ?1",
                [&person_id],
            )?;
            for id in &shown {
                transaction.execute(
                    "UPDATE person_achievements SET shown = 1 WHERE person_id = ?1 AND achievement_id = ?2",
                    (&person_id, id),
                )?;
            }
            transaction.execute(
                "UPDATE people SET name_color = ?2 WHERE id = ?1",
                (&person_id, color.unwrap_or_default()),
            )?;
            transaction.commit()?;
            Ok(true)
        })
        .await?;
    if accepted {
        Ok(())
    } else {
        Err(AchievementError::Invalid(
            "Біля імені можна показати лише свої досягнення.".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_achievements_have_unique_ids_and_known_icons() {
        let mut ids: Vec<&str> = AUTOMATIC.iter().map(|item| item.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), AUTOMATIC.len());
        let sprite = include_str!("../../../web/assets/icons.svg");
        for icon in AUTOMATIC
            .iter()
            .map(|item| item.icon)
            .chain(BADGE_ICONS.iter().copied())
        {
            assert!(sprite.contains(&format!("id=\"{icon}\"")), "{icon}");
        }
    }

    #[test]
    fn name_colours_are_six_digit_hex() {
        assert_eq!(parse_color("#FF8800").unwrap().as_deref(), Some("#ff8800"));
        assert_eq!(parse_color("00aa11").unwrap().as_deref(), Some("#00aa11"));
        assert_eq!(parse_color("  ").unwrap(), None);
        for bad in ["red", "#fff", "#12345g", "#1234567", "url(x)"] {
            assert!(parse_color(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn own_achievements_need_a_title_and_a_known_icon() {
        let input = |title: &str, icon: &str| CustomInput {
            title: title.into(),
            description: "  ".into(),
            icon: icon.into(),
            image: None,
        };
        assert!(checked(input("   ", "linux")).is_err());
        let fixed = checked(input("Встановити Linux", "<script>")).unwrap();
        assert_eq!(fixed.icon, BADGE_ICONS[0]);
        assert_eq!(
            checked(input("Встановити Linux", "linux")).unwrap().icon,
            "linux"
        );
    }
}
