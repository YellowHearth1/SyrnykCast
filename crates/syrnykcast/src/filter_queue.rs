//! «Видалено фільтром»: messages the filters removed, kept so the streamer can decide what
//! happens next. A ban or a timeout punishes the author where the message was written; immunity
//! tells that filter to leave the author alone from now on; dismissing only closes the entry.
//!
//! The text is kept because the streamer cannot judge a message without reading it. Entries are
//! forgotten after [`KEEP_MS`], and only people who may delete messages ever see them.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::moderation::{
    self, MAX_TIMEOUT_SECONDS, SanctionKind, SanctionOutcome, SanctionRequest, Target,
};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Platform;
use syrnyk_core::filter::{Verdict, WordAction};

/// Entries are forgotten after this long, decided or not.
pub const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1_000;
/// Longest text kept for one message; platforms allow at most 500 characters.
const MAX_TEXT_CHARS: usize = 600;
/// Most entries one listing returns.
const LIST_LIMIT: u32 = 200;

/// Which filter removed the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatchReason {
    /// The word filter.
    Words,
    /// The rule against messages in muscovite.
    Language,
    /// A suspicious or blocked link (В-712). The message stays in chat with the link made
    /// unclickable; `rules` holds the real domains and why each looks suspicious.
    Link,
    /// Viewers complained about the message (В-772). It stays in chat until a moderator decides;
    /// `rules` holds the names of the people who complained.
    Complaint,
}

impl CatchReason {
    /// Name stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Words => "words",
            Self::Language => "language",
            Self::Link => "link",
            Self::Complaint => "complaint",
        }
    }

    fn parse(text: &str) -> Self {
        if text == "language" {
            Self::Language
        } else if text == "link" {
            Self::Link
        } else if text == "complaint" {
            Self::Complaint
        } else {
            Self::Words
        }
    }
}

/// A message one of the filters removed.
#[derive(Debug, Clone)]
pub struct Catch {
    /// Where it was written.
    pub platform: Platform,
    /// Platform account id, or the person id for this site.
    pub account_id: String,
    /// The SyrnykCast person, when known.
    pub person_id: Option<String>,
    /// Name shown in chat at that moment.
    pub author_name: String,
    /// The text as it was written.
    pub text: String,
    /// Which filter removed it.
    pub reason: CatchReason,
    /// Rules that matched.
    pub rules: Vec<String>,
    /// What the filter did.
    pub action: WordAction,
}

impl Catch {
    /// A message the word filter removed, described by the verdict that removed it.
    #[must_use]
    pub fn words(
        platform: Platform,
        account_id: String,
        person_id: Option<String>,
        author_name: String,
        text: &str,
        verdict: &Verdict,
    ) -> Self {
        let mut rules: Vec<String> = verdict
            .hits
            .iter()
            .filter(|hit| hit.action == verdict.action)
            .map(|hit| hit.rule_id.clone())
            .collect();
        rules.dedup();
        Self {
            platform,
            account_id,
            person_id,
            author_name,
            text: text.to_owned(),
            reason: CatchReason::Words,
            rules,
            action: verdict.action,
        }
    }
}

/// What the streamer decided about an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Decision {
    /// Ban the author where the message was written and on this site.
    Ban,
    /// Mute the author for a while.
    Timeout {
        /// Mute length.
        seconds: u32,
    },
    /// The filter that removed the message leaves this author alone from now on.
    Immunity,
    /// Close the entry and do nothing else.
    Dismiss,
}

impl Decision {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ban => "ban",
            Self::Timeout { .. } => "timeout",
            Self::Immunity => "immunity",
            Self::Dismiss => "dismiss",
        }
    }
}

/// One entry as the studio shows it.
#[derive(Debug, Clone, Serialize)]
pub struct CatchView {
    /// Entry id.
    pub id: String,
    /// Where the message was written.
    pub platform: String,
    /// Platform account id, or the person id for this site.
    pub account_id: String,
    /// The SyrnykCast person, when known.
    pub person_id: Option<String>,
    /// Name at that moment.
    pub author_name: String,
    /// The text as it was written.
    pub text: String,
    /// Which filter removed it.
    pub reason: CatchReason,
    /// Rules that matched.
    pub rules: Vec<String>,
    /// What the filter did.
    pub action: String,
    /// When it was removed.
    pub caught_at: i64,
    /// What the streamer decided, if anything yet.
    pub decision: Option<String>,
    /// Who decided.
    pub decided_by: Option<String>,
    /// Whether the author is already immune to the filter that removed the message.
    pub immune: bool,
}

/// What a decision changed.
#[derive(Debug, Clone, Serialize)]
pub struct DecisionOutcome {
    /// Entries closed by it: a ban closes every open entry of the same author.
    pub closed: usize,
    /// Result on each platform for a ban or a timeout.
    pub sanction: Option<SanctionOutcome>,
}

/// Short name of a filter action for storage and the studio.
#[must_use]
pub const fn action_name(action: WordAction) -> &'static str {
    match action {
        WordAction::Allow => "allow",
        WordAction::MaskEdges => "mask_edges",
        WordAction::MaskAll => "mask_all",
        WordAction::Drop => "drop",
        WordAction::Delete => "delete",
        WordAction::Timeout { .. } => "timeout",
        WordAction::Ban => "ban",
    }
}

/// Puts a removed message into the queue and tells staff pages how many are open.
///
/// # Errors
/// Fails when the database or randomness fails.
pub async fn record(app: &App, catch: Catch) -> Result<(), AppError> {
    let id = random_id()?;
    let now = now_ms();
    let text: String = catch.text.chars().take(MAX_TEXT_CHARS).collect();
    let name: String = catch.author_name.chars().take(64).collect();
    let rules = catch.rules.join(",");
    let open = app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM filter_catches WHERE caught_at < ?1",
                [now.saturating_sub(KEEP_MS)],
            )?;
            db.execute(
                "INSERT INTO filter_catches (id, platform, account_id, person_id, author_name, text, reason, rules, action, caught_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    id,
                    catch.platform.as_str(),
                    catch.account_id,
                    catch.person_id,
                    name,
                    text,
                    catch.reason.as_str(),
                    rules,
                    action_name(catch.action),
                    now
                ],
            )?;
            count_open(db)
        })
        .await?;
    app.publish(ServerEvent::FilterQueue { open });
    Ok(())
}

fn count_open(db: &rusqlite::Connection) -> rusqlite::Result<u32> {
    db.query_row(
        "SELECT COUNT(*) FROM filter_catches WHERE decided_at IS NULL",
        [],
        |row| row.get(0),
    )
}

/// Number of entries nobody has decided on yet.
///
/// # Errors
/// Fails when the database fails.
pub async fn open_count(app: &App) -> Result<u32, AppError> {
    Ok(app.db.run(|db| count_open(db)).await?)
}

const VIEW_COLUMNS: &str = "c.id, c.platform, c.account_id, c.person_id, c.author_name, c.text, c.reason, c.rules, c.action, c.caught_at, c.decision, c.decided_by,
    CASE c.reason
      WHEN 'language' THEN EXISTS(SELECT 1 FROM language_allowlist a WHERE a.platform = c.platform AND a.platform_user_id = c.account_id)
      ELSE EXISTS(SELECT 1 FROM filter_immunity i WHERE i.platform = c.platform AND i.account_id = c.account_id)
        OR (c.platform = 'syrnykcast' AND EXISTS(SELECT 1 FROM people p WHERE p.id = c.account_id AND p.filter_exempt = 1))
    END";

fn view_from_row(row: &Row<'_>) -> rusqlite::Result<CatchView> {
    let rules: String = row.get(7)?;
    Ok(CatchView {
        id: row.get(0)?,
        platform: row.get(1)?,
        account_id: row.get(2)?,
        person_id: row.get(3)?,
        author_name: row.get(4)?,
        text: row.get(5)?,
        reason: CatchReason::parse(&row.get::<_, String>(6)?),
        rules: rules
            .split(',')
            .filter(|rule| !rule.is_empty())
            .map(str::to_owned)
            .collect(),
        action: row.get(8)?,
        caught_at: row.get(9)?,
        decision: row.get(10)?,
        decided_by: row.get(11)?,
        immune: row.get(12)?,
    })
}

/// Entries, newest first: only open ones, or the decided ones as well.
///
/// # Errors
/// Fails when the database fails.
pub async fn list(app: &App, include_decided: bool) -> Result<Vec<CatchView>, AppError> {
    let since = now_ms().saturating_sub(KEEP_MS);
    Ok(app
        .db
        .run(move |db| {
            let filter = if include_decided {
                ""
            } else {
                "AND c.decided_at IS NULL"
            };
            let mut statement = db.prepare(&format!(
                "SELECT {VIEW_COLUMNS} FROM filter_catches c WHERE c.caught_at >= ?1 {filter} ORDER BY c.caught_at DESC LIMIT ?2"
            ))?;
            let rows = statement.query_map(params![since, LIST_LIMIT], view_from_row)?;
            rows.collect()
        })
        .await?)
}

/// One entry by id.
///
/// # Errors
/// Fails when the database fails.
pub async fn get(app: &App, id: String) -> Result<Option<CatchView>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                &format!("SELECT {VIEW_COLUMNS} FROM filter_catches c WHERE c.id = ?1"),
                [id],
                view_from_row,
            )
            .optional()
        })
        .await?)
}

/// Who a ban or a timeout from the queue is aimed at.
#[must_use]
pub fn target_of(entry: &CatchView) -> Option<(Platform, Target)> {
    let platform = Platform::parse(&entry.platform)?;
    let target = if platform == Platform::SyrnykCast {
        Target::Person {
            id: entry.account_id.clone(),
        }
    } else {
        Target::Account {
            platform,
            platform_user_id: entry.account_id.clone(),
            display_name: entry.author_name.clone(),
        }
    };
    Some((platform, target))
}

/// Carries out the streamer's decision and closes the entries it settles.
///
/// # Errors
/// Fails when the database fails or a sanction cannot be stored.
pub async fn decide(
    app: &App,
    actor: &str,
    entry: &CatchView,
    decision: Decision,
) -> Result<DecisionOutcome, AppError> {
    let Some((platform, target)) = target_of(entry) else {
        return Ok(DecisionOutcome {
            closed: 0,
            sanction: None,
        });
    };
    let why = if entry.reason == CatchReason::Language {
        "московська мова".to_owned()
    } else if entry.reason == CatchReason::Link {
        format!("підозріле посилання: {}", entry.rules.join(", "))
    } else if entry.reason == CatchReason::Complaint {
        format!("скарга глядачів ({})", entry.rules.len())
    } else {
        entry.rules.join(", ")
    };
    let sanction = match decision {
        Decision::Ban | Decision::Timeout { .. } => {
            let kind = match decision {
                Decision::Timeout { seconds } => SanctionKind::Timeout {
                    seconds: seconds.clamp(1, MAX_TIMEOUT_SECONDS),
                },
                _ => SanctionKind::Ban,
            };
            let mut platforms = vec![platform];
            if platform != Platform::SyrnykCast {
                platforms.push(Platform::SyrnykCast);
            }
            let request = SanctionRequest {
                target,
                kind,
                reason: if entry.reason == CatchReason::Complaint {
                    format!("Після скарги: {why}")
                } else {
                    format!("Видалено фільтром: {why}")
                },
                platforms,
            };
            Some(moderation::apply(app, actor, request, "filter-queue").await?)
        }
        Decision::Immunity => {
            grant_immunity(app, actor, entry, platform).await?;
            None
        }
        Decision::Dismiss => None,
    };
    let closed = close(app, actor, entry, decision).await?;
    if sanction.is_none() {
        let target = format!("{}:{}", entry.platform, entry.account_id);
        app.audit(
            actor,
            &format!("filter_{}", decision.as_str()),
            &target,
            &why,
        )
        .await?;
    }
    app.publish(ServerEvent::FilterQueue {
        open: open_count(app).await?,
    });
    Ok(DecisionOutcome { closed, sanction })
}

async fn grant_immunity(
    app: &App,
    actor: &str,
    entry: &CatchView,
    platform: Platform,
) -> Result<(), AppError> {
    let row = (
        platform.as_str(),
        entry.account_id.clone(),
        entry.author_name.clone(),
        actor.to_owned(),
        now_ms(),
    );
    let reason = entry.reason;
    app.db
        .run(move |db| {
            match (reason, platform) {
                (CatchReason::Language, _) => db.execute(
                    "INSERT OR REPLACE INTO language_allowlist (platform, platform_user_id, display_name, added_by, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![row.0, row.1, row.2, row.3, row.4],
                ),
                (CatchReason::Words, Platform::SyrnykCast) => db.execute(
                    "UPDATE people SET filter_exempt = 1 WHERE id = ?1",
                    [row.1],
                ),
                (CatchReason::Words, _) => db.execute(
                    "INSERT OR REPLACE INTO filter_immunity (platform, account_id, display_name, added_by, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![row.0, row.1, row.2, row.3, row.4],
                ),
                // The route refuses immunity for links and complaints before it gets here.
                (CatchReason::Link | CatchReason::Complaint, _) => Ok(0),
            }
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Closes the entry; a ban or a timeout settles every open entry of the author, and immunity
/// every open entry of the author from the same filter.
async fn close(
    app: &App,
    actor: &str,
    entry: &CatchView,
    decision: Decision,
) -> Result<usize, AppError> {
    let now = now_ms();
    let row = (
        now,
        actor.to_owned(),
        decision.as_str(),
        entry.id.clone(),
        entry.platform.clone(),
        entry.account_id.clone(),
        entry.reason.as_str(),
    );
    Ok(app
        .db
        .run(move |db| {
            let set = "UPDATE filter_catches SET decided_at = ?1, decided_by = ?2, decision = ?3";
            match decision {
                Decision::Dismiss => db.execute(
                    &format!("{set} WHERE id = ?4 AND decided_at IS NULL"),
                    params![row.0, row.1, row.2, row.3],
                ),
                Decision::Immunity => db.execute(
                    &format!("{set} WHERE platform = ?4 AND account_id = ?5 AND reason = ?6 AND decided_at IS NULL"),
                    params![row.0, row.1, row.2, row.4, row.5, row.6],
                ),
                Decision::Ban | Decision::Timeout { .. } => db.execute(
                    &format!("{set} WHERE platform = ?4 AND account_id = ?5 AND decided_at IS NULL"),
                    params![row.0, row.1, row.2, row.4, row.5],
                ),
            }
        })
        .await?)
}

/// Whether the word filter leaves this platform account alone.
///
/// # Errors
/// Fails when the database fails.
pub async fn is_immune(
    app: &App,
    platform: Platform,
    account_id: String,
) -> Result<bool, AppError> {
    let name = platform.as_str();
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM filter_immunity WHERE platform = ?1 AND account_id = ?2)",
                (name, account_id),
                |row| row.get(0),
            )
        })
        .await?)
}

/// A platform account the word filter leaves alone.
#[derive(Debug, Clone, Serialize)]
pub struct ImmunityView {
    /// Platform.
    pub platform: String,
    /// Account id there.
    pub account_id: String,
    /// Name when immunity was given.
    pub display_name: String,
    /// Who gave it.
    pub added_by: String,
    /// When.
    pub added_at: i64,
}

/// Every platform account with immunity from the word filter, newest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn immunities(app: &App) -> Result<Vec<ImmunityView>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT platform, account_id, display_name, added_by, added_at FROM filter_immunity ORDER BY added_at DESC",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(ImmunityView {
                    platform: row.get(0)?,
                    account_id: row.get(1)?,
                    display_name: row.get(2)?,
                    added_by: row.get(3)?,
                    added_at: row.get(4)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// Takes immunity away from a platform account. True when it had immunity.
///
/// # Errors
/// Fails when the database fails.
pub async fn revoke_immunity(
    app: &App,
    actor: &str,
    platform: Platform,
    account_id: String,
) -> Result<bool, AppError> {
    let target = format!("{}:{account_id}", platform.as_str());
    let name = platform.as_str();
    let removed = app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM filter_immunity WHERE platform = ?1 AND account_id = ?2",
                (name, account_id),
            )
        })
        .await?;
    if removed > 0 {
        app.audit(actor, "filter_immunity_revoke", &target, "")
            .await?;
    }
    Ok(removed > 0)
}
