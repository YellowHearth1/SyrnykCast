//! The unified chat: every message from every platform passes through here.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::filter_queue::{self, Catch, CatchReason};
use crate::moderation::{self, SanctionKind, SanctionRequest, Target};
use crate::people::Viewer;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::borrow::Cow;
use std::sync::PoisonError;
use syrnyk_bridge::{BridgeEvent, ModerationCommand, now_ms};
use syrnyk_core::chat::{
    AuthorBadge, ChatAuthor, ChatMessage, ChatNotice, ClipCard, NoticeChoice, NoticeKind, Platform,
    Sticker,
};
use syrnyk_core::chat_guard::tame;
use syrnyk_core::chat_shield::{self, Post};
use syrnyk_core::filter::names::{HiddenName, check_name};
use syrnyk_core::filter::{Verdict, WordAction};
use syrnyk_core::language::is_russian;
use syrnyk_core::muscovy_flag::without_muscovy_flag;
use syrnyk_core::pacing::SlidingWindow;
use syrnyk_core::relay::{FALLBACK_NAME, Outbound, ReplyContext, format_for_site, leading_mention};
use syrnyk_core::roles::Permission;
use thiserror::Error;

/// Messages kept per request of the history endpoint.
pub const MAX_HISTORY: u32 = 200;
/// Burst allowed for one person.
const FLOOD_LIMIT: usize = 5;
/// Window of the burst limit.
const FLOOD_WINDOW_MS: u64 = 5_000;
/// Characters of the answered message shown above a reply.
const REPLY_EXCERPT_CHARS: usize = 80;
/// `@name` at the start of a message answers someone who wrote this recently.
const MENTION_WINDOW_MS: i64 = 30 * 60 * 1_000;
/// Recent messages searched for that person.
const MENTION_SEARCH_ROWS: i64 = 300;

/// Why a message from the site was not published.
#[derive(Debug, Error)]
pub enum ChatRefusal {
    /// The author is banned or timed out.
    #[error("{0}")]
    Blocked(String),
    /// Empty or longer than the site's limit (В-700).
    #[error("Повідомлення має містити від 1 до {0} символів.")]
    Length(usize),
    /// Writing too fast.
    #[error("Зачекайте трохи перед наступним повідомленням.")]
    TooFast,
    /// The filter stopped it.
    #[error("Повідомлення не пройшло фільтр слів цього каналу.")]
    Filtered,
    /// The person has not been let into the chat yet: the reason in words.
    #[error("{0}")]
    NotAdmitted(String),
    /// A switch against a raid refused it (В-772).
    #[error("{0}")]
    Shielded(#[from] syrnyk_core::chat_shield::Refusal),
    /// More stickers in a minute than the site allows (В-772).
    #[error("Не більше {0} наліпок за хвилину. Зачекайте трохи.")]
    TooManyStickers(u32),
    /// Internal failure.
    #[error("Не вдалося надіслати повідомлення.")]
    Internal(#[from] AppError),
}

/// Parent message preview.
#[derive(Debug, Clone, Serialize)]
pub struct ReplyPreview {
    /// Unified id, when the answered message is stored here.
    pub id: Option<String>,
    /// Author name.
    pub author: String,
    /// Start of the text.
    pub excerpt: String,
    /// Platform the answered person wrote on.
    pub platform: Platform,
    /// Their account on that platform.
    pub author_id: Option<String>,
    /// Their mention name.
    pub handle: String,
    /// Their profile on this site.
    pub person_id: Option<String>,
}

/// A message as browsers receive it.
#[derive(Debug, Clone, Serialize)]
pub struct ChatView {
    /// Unified id.
    pub id: String,
    /// Source platform.
    pub platform: Platform,
    /// Platform account id, used for moderation.
    pub author_id: String,
    /// Name.
    pub author: String,
    /// Mention name on the source platform.
    pub handle: String,
    /// Marks from the source platform.
    pub badges: Vec<AuthorBadge>,
    /// Linked SyrnykCast person.
    pub person_id: Option<String>,
    /// Hash of the person's picture.
    pub avatar: Option<String>,
    /// Channel owner.
    pub is_owner: bool,
    /// Channel moderator.
    pub is_moderator: bool,
    /// Text.
    pub text: String,
    /// Parent message.
    pub reply: Option<ReplyPreview>,
    /// Set when this entry is a channel event.
    pub notice: Option<ChatNotice>,
    /// Set when the message is a sticker.
    pub sticker: Option<Sticker>,
    /// Set when the message shows a clip kept on the site.
    pub clip: Option<ClipCard>,
    /// Hidden from ordinary viewers.
    pub hidden: bool,
    /// Unix milliseconds.
    pub sent_at_ms: i64,
    /// Name colour the person chose; pages still make it readable on their theme.
    pub name_color: Option<String>,
    /// Achievements the person shows next to their name.
    pub achievements: Vec<String>,
    /// The person's subscription to the streamer, for the badge.
    pub subscription: Option<SubscriptionBadge>,
    /// The site account follows the channel now, for the follower badge (В-780). Only people of
    /// this site: Twitch and YouTube do not tell who follows in their chat messages.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub follows: bool,
    /// Emoji from the author's own packs the text uses (В-457, В-458).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own_emotes: Vec<crate::packs::OwnEmote>,
    /// Version of the Twitch subscriber badge the author shows, only when the server keeps its
    /// picture (`/api/v1/badges/twitch/subscriber/{version}`, `platform_badges`): otherwise the
    /// page draws its own badge without asking for a picture that is not there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_badge: Option<String>,
    /// The author's Twitch role badges whose pictures the server keeps (В-693): `broadcaster`,
    /// `moderator`, `vip`. The page shows `/api/v1/badges/twitch/{role}/1` for each and draws its
    /// own badge for any role not listed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub twitch_roles: Vec<&'static str>,
    /// A paid subscriber's gradient and texture (В-525), only while the
    /// subscription lasts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_style: Option<syrnyk_core::name_style::NameStyle>,
    /// A paid subscriber's name font (В-587), one of `syrnyk_core::name_font::FONTS`; shown while
    /// the subscription lasts, and to everybody.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_font: Option<String>,
    /// The plate under the name (В-531…В-534), with the text colour and
    /// outline that keep the name readable on it. A gradient plate only while the subscription
    /// lasts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_plate: Option<syrnyk_core::name_plate::ShownPlate>,
    /// The first link of a message from the site, so a preview that arrives later finds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// What that link shows (В-461).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<crate::link_previews::Preview>,
    /// The shared pack the link points to, when it is this site's own link to one (В-463); such
    /// a link gets this card in place of a preview.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<crate::packs::PackCard>,
    /// Every link of the message and what the page may do with it (В-712); the page makes a
    /// link clickable only from this list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<crate::link_safety::LinkView>,
}

/// What the subscriber badge next to a name shows.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct SubscriptionBadge {
    /// Tier number from 1.
    pub tier: i64,
    /// Months paid in all.
    pub months: i64,
    /// Badge step from 0, common to rare.
    pub badge: usize,
}

const SELECT_VIEW: &str = "SELECT m.id, m.platform, m.author_id, m.author_name, m.person_id, m.is_owner, m.is_moderator,
    m.text, m.hidden, m.sent_at, p.id, p.author_name, p.text, a.avatar_hash,
    m.author_handle, m.author_badges, m.notice, m.reply_author, m.reply_handle, m.reply_excerpt,
    p.platform, p.author_id, p.author_handle, p.person_id,
    COALESCE(NULLIF(a.name_color, ''), m.author_color),
    (SELECT group_concat(achievement_id, ',') FROM (SELECT achievement_id FROM person_achievements
      WHERE person_id = m.person_id AND shown = 1 ORDER BY earned_at, achievement_id LIMIT 3)),
    (SELECT tier FROM subscriptions WHERE person_id = m.person_id AND expires_at > CAST(strftime('%s', 'now') AS INTEGER) * 1000),
    (SELECT months FROM subscriptions WHERE person_id = m.person_id AND expires_at > CAST(strftime('%s', 'now') AS INTEGER) * 1000),
    m.sticker, m.own_emotes,
    (SELECT b.version FROM platform_badges b WHERE b.platform = 'twitch' AND b.set_id = 'subscriber'
      AND b.version = m.author_sub_badge AND m.platform = 'twitch'),
    (SELECT a.name_style FROM subscriptions s WHERE s.person_id = m.person_id
      AND s.expires_at > CAST(strftime('%s', 'now') AS INTEGER) * 1000),
    a.name_plate, a.name_style, m.clip,
    (SELECT group_concat(b.set_id, ',') FROM platform_badges b WHERE m.platform = 'twitch'
      AND b.platform = 'twitch' AND b.set_id IN ('broadcaster', 'moderator', 'vip') AND b.version = '1'),
    EXISTS(SELECT 1 FROM follows f WHERE f.person_id = m.person_id AND f.active = 1),
    (SELECT a.name_font FROM subscriptions s WHERE s.person_id = m.person_id
      AND s.expires_at > CAST(strftime('%s', 'now') AS INTEGER) * 1000),
    a.name_font
    FROM messages m LEFT JOIN messages p ON p.id = m.reply_to AND p.deleted_at IS NULL AND p.hidden = 0 LEFT JOIN people a ON a.id = m.person_id";

/// One message as people see it. On a free site (requirement В-588) nobody wears a subscription
/// badge, and everybody's name style and gradient plate show, as subscriptions gave them before.
fn view_from_row(row: &Row<'_>, free_site: bool) -> rusqlite::Result<ChatView> {
    let platform: String = row.get(1)?;
    let platform = Platform::parse(&platform).unwrap_or(Platform::SyrnykCast);
    let parent: Option<String> = row.get(10)?;
    let hint_author: Option<String> = row.get(17)?;
    let reply = if let Some(id) = parent {
        let text: String = row.get(12)?;
        let parent_platform: String = row.get(20)?;
        Some(ReplyPreview {
            id: Some(id),
            author: row.get(11)?,
            excerpt: text.chars().take(REPLY_EXCERPT_CHARS).collect(),
            platform: Platform::parse(&parent_platform).unwrap_or(platform),
            author_id: row.get(21)?,
            handle: row.get(22)?,
            person_id: row.get(23)?,
        })
    } else if let Some(author) = hint_author {
        // The platform described a message that never reached this server.
        Some(ReplyPreview {
            id: None,
            author,
            excerpt: row.get::<_, Option<String>>(19)?.unwrap_or_default(),
            platform,
            author_id: None,
            handle: row.get::<_, Option<String>>(18)?.unwrap_or_default(),
            person_id: None,
        })
    } else {
        None
    };
    let badges: String = row.get(15)?;
    let badges: Vec<AuthorBadge> = serde_json::from_str(&badges).unwrap_or_default();
    let is_owner: bool = row.get(5)?;
    let is_moderator: bool = row.get(6)?;
    let kept_roles: Option<String> = row.get(35)?;
    let twitch_roles = kept_roles.map_or_else(Vec::new, |kept| {
        [
            ("broadcaster", is_owner),
            ("moderator", is_moderator),
            ("vip", badges.contains(&AuthorBadge::Vip)),
        ]
        .into_iter()
        .filter(|(role, has)| *has && kept.split(',').any(|set| set == *role))
        .map(|(role, _)| role)
        .collect()
    });
    let notice: Option<String> = row.get(16)?;
    let sticker: Option<String> = row.get(28)?;
    let own_emotes: Option<String> = row.get(29)?;
    let name_color = row
        .get::<_, Option<String>>(24)?
        .filter(|color| !color.is_empty());
    let name_style = row
        .get::<_, Option<String>>(if free_site { 33 } else { 31 })?
        .and_then(|text| serde_json::from_str::<syrnyk_core::name_style::NameStyle>(&text).ok())
        .filter(syrnyk_core::name_style::NameStyle::is_valid);
    let name_font = row
        .get::<_, Option<String>>(if free_site { 38 } else { 37 })?
        .filter(|font| syrnyk_core::name_font::find(font).is_some());
    let subscription = match (
        row.get::<_, Option<i64>>(26)?,
        row.get::<_, Option<i64>>(27)?,
    ) {
        _ if free_site => None,
        (Some(tier), Some(months)) => Some(SubscriptionBadge {
            tier,
            months,
            badge: syrnyk_core::subscriptions::badge_step(u32::try_from(months).unwrap_or(0)),
        }),
        _ => None,
    };
    let name_plate = row
        .get::<_, Option<String>>(32)?
        .and_then(|text| serde_json::from_str::<syrnyk_core::name_plate::NamePlate>(&text).ok())
        .filter(|plate| {
            !plate.is_empty() && (!plate.is_gradient() || subscription.is_some() || free_site)
        })
        .and_then(|plate| {
            let painted = match (&name_style, &name_color) {
                (Some(style), _) => style.zones.clone(),
                (None, Some(color)) => vec![color.clone()],
                (None, None) => Vec::new(),
            };
            syrnyk_core::name_plate::shown(&plate, &painted)
        });
    Ok(ChatView {
        id: row.get(0)?,
        platform,
        author_id: row.get(2)?,
        author: row.get(3)?,
        handle: row.get(14)?,
        badges,
        notice: notice.and_then(|notice| serde_json::from_str(&notice).ok()),
        sticker: sticker.and_then(|sticker| serde_json::from_str(&sticker).ok()),
        clip: row
            .get::<_, Option<String>>(34)?
            .and_then(|clip| serde_json::from_str(&clip).ok()),
        person_id: row.get(4)?,
        avatar: row.get(13)?,
        is_owner,
        is_moderator,
        text: row.get(7)?,
        hidden: row.get(8)?,
        sent_at_ms: row.get(9)?,
        reply,
        name_color,
        achievements: row
            .get::<_, Option<String>>(25)?
            .map(|ids| ids.split(',').map(str::to_owned).collect())
            .unwrap_or_default(),
        subscription,
        follows: row.get(36)?,
        own_emotes: own_emotes
            .and_then(|list| serde_json::from_str(&list).ok())
            .unwrap_or_default(),
        sub_badge: row
            .get::<_, Option<String>>(30)?
            .filter(|version| !version.is_empty()),
        twitch_roles,
        name_style,
        name_font,
        name_plate,
        link: None,
        preview: None,
        pack: None,
        links: Vec::new(),
    })
}

/// Marks the first link of site messages and puts the known previews under them.
async fn attach_previews(app: &App, views: &mut [ChatView]) -> Result<(), AppError> {
    crate::link_safety::annotate(app, views).await?;
    let mut wanted = Vec::new();
    let mut packs = Vec::new();
    for view in views.iter_mut() {
        if view.platform == Platform::SyrnykCast
            && view.notice.is_none()
            && view.sticker.is_none()
            && view.clip.is_none()
        {
            // A suspicious link gets no preview: its page's title and picture would only make
            // it look trustworthy (В-712).
            view.link = syrnyk_core::links::first_link(&view.text).filter(|first| {
                !view
                    .links
                    .iter()
                    .any(|link| &link.url == first && crate::link_safety::unclickable(link.verdict))
            });
            if let Some(link) = &view.link {
                match crate::packs::linked_pack(link, &app.config.base_url) {
                    Some(id) => packs.push(id),
                    None => wanted.push(link.clone()),
                }
            }
        }
    }
    let mut found = crate::link_previews::cached(app, wanted).await?;
    let cards = crate::packs::cards(app, packs).await?;
    for view in views.iter_mut() {
        if let Some(link) = &view.link {
            view.preview = found.get(link).cloned();
            view.pack = crate::packs::linked_pack(link, &app.config.base_url)
                .and_then(|id| cards.get(&id).cloned());
        }
    }
    found.clear();
    Ok(())
}

/// Recent messages, oldest first.
pub async fn history(
    app: &App,
    limit: u32,
    include_hidden: bool,
) -> Result<Vec<ChatView>, AppError> {
    let limit = limit.clamp(1, MAX_HISTORY);
    let free_site = app.site().free_site;
    let rows = app
        .db
        .run(move |db| {
            let sql = format!(
                "{SELECT_VIEW} WHERE m.deleted_at IS NULL AND (?1 OR m.hidden = 0) ORDER BY m.sent_at DESC, m.rowid DESC LIMIT ?2"
            );
            let mut statement = db.prepare_cached(&sql)?;
            let rows = statement.query_map(params![include_hidden, limit], |row| {
                view_from_row(row, free_site)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    let mut views: Vec<ChatView> = rows.into_iter().rev().collect();
    attach_previews(app, &mut views).await?;
    Ok(views)
}

/// Most messages [`between`] answers with at once.
pub const MAX_BETWEEN: usize = 500;

/// Messages everybody may see that were sent from `from` until `until` (Unix milliseconds, `until`
/// not included), oldest first, at most [`MAX_BETWEEN`]: the chat beside a recording.
///
/// # Errors
/// Fails when the database fails.
pub async fn between(app: &App, from: i64, until: i64) -> Result<Vec<ChatView>, AppError> {
    let free_site = app.site().free_site;
    let mut views = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(&format!(
                "{SELECT_VIEW} WHERE m.deleted_at IS NULL AND m.hidden = 0
                   AND m.sent_at >= ?1 AND m.sent_at < ?2 ORDER BY m.sent_at, m.rowid LIMIT {MAX_BETWEEN}"
            ))?;
            let rows =
                statement.query_map(params![from, until], |row| view_from_row(row, free_site))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    attach_previews(app, &mut views).await?;
    Ok(views)
}

/// 🇷🇺 becomes the `moskovia` flag in the text and the name before a message is stored, shown,
/// sent to webhooks or relayed (В-665). Why, and why it stays: `syrnyk_core::muscovy_flag`.
fn replace_muscovy_flag(message: &mut ChatMessage) {
    if let Cow::Owned(text) = without_muscovy_flag(&message.text) {
        message.text = text;
    }
    if let Cow::Owned(name) = without_muscovy_flag(&message.author.display_name) {
        message.author.display_name = name;
    }
}

async fn store_message(
    app: &App,
    message: &ChatMessage,
    hidden: bool,
) -> Result<Option<ChatView>, AppError> {
    let mut stored = message.clone();
    replace_muscovy_flag(&mut stored);
    let badges = serde_json::to_string(&message.author.badges)?;
    let notice = message
        .notice
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let sticker = message
        .sticker
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let clip = message
        .clip
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    // Only the site's own people have packs; their emoji travel with the message.
    let own_emotes = match (&message.platform, &message.author.person_id) {
        (Platform::SyrnykCast, Some(person)) if message.notice.is_none() => {
            crate::packs::own_emotes(app, person, &message.text).await?
        }
        _ => Vec::new(),
    };
    let own_emotes = (!own_emotes.is_empty())
        .then(|| serde_json::to_string(&own_emotes))
        .transpose()?;
    let free_site = app.site().free_site;
    let view = app
        .db
        .run(move |db| {
            let hint = stored.reply_hint.as_ref();
            let inserted = db.execute(
                "INSERT OR IGNORE INTO messages (id, platform, platform_message_id, author_id, author_name, person_id,
                 is_owner, is_moderator, text, reply_to, hidden, sent_at, author_handle, author_badges, notice,
                 reply_author, reply_handle, reply_excerpt, sticker, own_emotes, author_color, author_sub_badge, clip)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)",
                params![
                    stored.id,
                    stored.platform.as_str(),
                    stored.platform_message_id,
                    stored.author.platform_user_id,
                    stored.author.display_name,
                    stored.author.person_id,
                    stored.author.is_owner,
                    stored.author.is_moderator,
                    stored.text,
                    stored.reply_to,
                    hidden,
                    stored.sent_at_ms,
                    stored.author.handle,
                    badges,
                    notice,
                    hint.map(|hint| hint.author.as_str()),
                    hint.map(|hint| hint.handle.as_str()),
                    hint.map(|hint| hint.excerpt.as_str()),
                    sticker,
                    own_emotes,
                    stored.author.color.as_deref().unwrap_or_default(),
                    stored.author.sub_badge.as_deref().unwrap_or_default(),
                    clip,
                ],
            )?;
            if inserted == 0 {
                return Ok(None);
            }
            db.query_row(&format!("{SELECT_VIEW} WHERE m.id = ?1"), [&stored.id], |row| {
                view_from_row(row, free_site)
            })
            .optional()
        })
        .await?;
    Ok(view)
}

fn check_pace(app: &App, viewer: &Viewer) -> Result<(), ChatRefusal> {
    let flood = SlidingWindow::new(FLOOD_LIMIT, FLOOD_WINDOW_MS, 0);
    if !crate::commands::allowed(app, format!("flood:{}", viewer.id), flood) {
        return Err(ChatRefusal::TooFast);
    }
    let gap = u64::from(app.site().slow_mode_seconds) * 1_000;
    if gap > 0 && !viewer.can(Permission::BypassSlowMode) {
        let slow = SlidingWindow::new(1, gap, gap);
        if !crate::commands::allowed(app, format!("slow:{}", viewer.id), slow) {
            return Err(ChatRefusal::TooFast);
        }
    }
    Ok(())
}

fn clean_text(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Applies the action the word filter chose for a message written on the site.
async fn enforce_local_verdict(
    app: &App,
    viewer: &Viewer,
    verdict: &Verdict,
    catch: Catch,
) -> Result<(), ChatRefusal> {
    if verdict.action >= WordAction::Drop {
        filter_queue::record(app, catch).await?;
    }
    let reason = verdict
        .hits
        .first()
        .map_or("фільтр слів", |hit| hit.rule_id.as_str());
    let kind = match verdict.action {
        WordAction::Timeout { seconds } => SanctionKind::Timeout { seconds },
        WordAction::Ban => SanctionKind::Ban,
        WordAction::Drop | WordAction::Delete => return Err(ChatRefusal::Filtered),
        WordAction::Allow | WordAction::MaskEdges | WordAction::MaskAll => return Ok(()),
    };
    let request = SanctionRequest {
        target: Target::Person {
            id: viewer.id.clone(),
        },
        kind,
        reason: format!("Фільтр слів: {reason}"),
        platforms: vec![Platform::SyrnykCast],
    };
    moderation::apply(app, app.site().bot_name.as_str(), request, "filter").await?;
    Err(ChatRefusal::Filtered)
}

/// The author of a message written on the site.
fn site_author(viewer: &Viewer) -> ChatAuthor {
    ChatAuthor {
        sub_badge: None,
        color: None,
        platform_user_id: viewer.id.clone(),
        display_name: viewer.display_name.clone(),
        person_id: Some(viewer.id.clone()),
        is_owner: viewer.is_owner(),
        is_moderator: viewer.can(Permission::DeleteMessages),
        handle: String::new(),
        badges: Vec::new(),
    }
}

/// Refuses what the chat would refuse from this person, before anything is written or paid:
/// not let into the chat yet (rules, form or test), a ban or a timeout, writing too fast.
///
/// # Errors
/// Returns the refusal to show the person.
pub(crate) async fn check_can_post(app: &App, viewer: &Viewer) -> Result<(), ChatRefusal> {
    check_admitted(app, viewer).await?;
    check_pace(app, viewer)
}

/// [`check_can_post`] without the pace, for what shows in chat but is not a message.
///
/// # Errors
/// Returns the refusal to show the person.
pub(crate) async fn check_admitted(app: &App, viewer: &Viewer) -> Result<(), ChatRefusal> {
    let gate = crate::chat_admission::gate(app, viewer).await?;
    if gate != crate::chat_admission::Gate::Open {
        let mode = app.site().chat_admission.mode;
        return Err(ChatRefusal::NotAdmitted(
            crate::chat_admission::refusal_text(gate, mode),
        ));
    }
    if let Some(reason) = moderation::block_reason(app, &viewer.id).await? {
        return Err(ChatRefusal::Blocked(reason));
    }
    Ok(())
}

/// Applies the site's switches against a raid (В-772) to what the person posts. Moderators and
/// the streamer are never stopped: they calm the chat down.
///
/// # Errors
/// Returns the switch that refuses the post.
pub(crate) async fn check_shield(
    app: &App,
    viewer: &Viewer,
    post: Post,
) -> Result<(), ChatRefusal> {
    if viewer.can(Permission::DeleteMessages) || viewer.is_owner() {
        return Ok(());
    }
    let shield = app.site().chat_shield;
    if shield.is_off() {
        return Ok(());
    }
    let member_minutes = member_minutes(app, &viewer.id).await?;
    chat_shield::check(&shield, member_minutes, post)?;
    if post == Post::Sticker && shield.stickers_per_minute > 0 {
        let limit = shield.stickers_per_minute;
        let window = SlidingWindow::new(limit as usize, 60_000, 0);
        if !crate::commands::allowed(app, format!("stickers:{}", viewer.id), window) {
            return Err(ChatRefusal::TooManyStickers(limit));
        }
    }
    Ok(())
}

/// Whole minutes since the person joined the site.
async fn member_minutes(app: &App, person_id: &str) -> Result<u64, AppError> {
    let id = person_id.to_owned();
    let joined: Option<i64> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT created_at FROM people WHERE id = ?1",
                [&id],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    let joined = joined.unwrap_or_else(now_ms);
    Ok(u64::try_from(now_ms().saturating_sub(joined)).unwrap_or(0) / 60_000)
}

/// Publishes a sticker from the person, after [`check_can_post`] passed. Other platforms get its
/// name, since the bot cannot send them pictures.
///
/// # Errors
/// Fails when the message cannot be stored.
pub(crate) async fn publish_sticker(
    app: &App,
    viewer: &Viewer,
    sticker: Sticker,
) -> Result<(), ChatRefusal> {
    let message = ChatMessage {
        id: format!("sc-{}", random_id().map_err(AppError::from)?),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: site_author(viewer),
        text: format!("🖼 {}", sticker.name),
        reply_to: None,
        reply_hint: None,
        notice: None,
        sticker: Some(sticker),
        clip: None,
        sent_at_ms: now_ms(),
    };
    publish_and_relay(app, message, false).await?;
    crate::rewards::chatted(app, &viewer.id);
    Ok(())
}

/// Publishes a message written on the site.
pub async fn post_local(
    app: &App,
    viewer: &Viewer,
    text: &str,
    reply_to: Option<String>,
) -> Result<(), ChatRefusal> {
    // The limit counts what the person typed, as the counter under the field does; taming
    // then only removes what no one reads (В-700, В-701).
    let limit = app.site().max_message_chars;
    let typed = clean_text(text);
    if typed.chars().count() > limit {
        return Err(ChatRefusal::Length(limit));
    }
    let text = tame(&typed).trim().to_owned();
    if text.is_empty() {
        return Err(ChatRefusal::Length(limit));
    }
    let text = checked_text(app, viewer, text).await?;
    let message = ChatMessage {
        id: format!("sc-{}", random_id().map_err(AppError::from)?),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: site_author(viewer),
        text,
        reply_to,
        reply_hint: None,
        notice: None,
        sticker: None,
        clip: None,
        sent_at_ms: now_ms(),
    };
    let mut message = message;
    answer_leading_mention(app, &mut message).await?;
    let incoming = message.clone();
    publish_and_relay(app, message, false).await?;
    crate::rewards::chatted(app, &viewer.id);
    crate::commands::respond(app, &incoming).await?;
    Ok(())
}

/// Checks text a person writes on the site before it is shown: bans and pace, the word filter
/// and the language rules. Returns the text as it may be shown.
async fn checked_text(app: &App, viewer: &Viewer, mut text: String) -> Result<String, ChatRefusal> {
    check_can_post(app, viewer).await?;
    let has_link = !syrnyk_core::link_safety::find_links(&text).is_empty();
    check_shield(app, viewer, Post::Text { has_link }).await?;
    if !viewer.filter_exempt && !viewer.can(Permission::BypassWordFilter) {
        let verdict = app.word_rules().check(&text, Platform::SyrnykCast);
        let catch = Catch::words(
            Platform::SyrnykCast,
            viewer.id.clone(),
            Some(viewer.id.clone()),
            viewer.display_name.clone(),
            &text,
            &verdict,
        );
        enforce_local_verdict(app, viewer, &verdict, catch).await?;
        text = verdict.text;
    }
    if !viewer.can(Permission::DeleteMessages)
        && let Some(action) =
            language_rule_hits(app, Platform::SyrnykCast, viewer.id.clone(), &text).await?
    {
        let verdict = Verdict {
            action,
            text: String::new(),
            hits: Vec::new(),
        };
        let catch = Catch {
            platform: Platform::SyrnykCast,
            account_id: viewer.id.clone(),
            person_id: Some(viewer.id.clone()),
            author_name: viewer.display_name.clone(),
            text: text.clone(),
            reason: CatchReason::Language,
            rules: Vec::new(),
            action: action.max(WordAction::Drop),
        };
        if action < WordAction::Drop {
            // Masking cannot fix a language, so the message is refused and kept for review.
            filter_queue::record(app, catch.clone()).await?;
        }
        enforce_local_verdict(app, viewer, &verdict, catch).await?;
        if matches!(action, WordAction::MaskEdges | WordAction::MaskAll) {
            return Err(ChatRefusal::Filtered);
        }
    }
    Ok(text)
}

/// Checks the title of a clip its author keeps on the site, as a message written on the site:
/// the same bans, pace, word filter and language rules (requirement В-121).
///
/// # Errors
/// [`ChatRefusal`] says why the title may not be shown.
pub(crate) async fn clip_title(
    app: &App,
    viewer: &Viewer,
    title: &str,
) -> Result<String, ChatRefusal> {
    let title = tame(&clean_text(title)).trim().to_owned();
    if title.is_empty() {
        return Err(ChatRefusal::Filtered);
    }
    checked_text(app, viewer, title).await
}

/// Shows a kept clip in the chat as a card from its author. Other platforms get its title, since
/// the bot cannot send them the video; a link would only become the placeholder there.
///
/// # Errors
/// Fails when the message cannot be stored.
pub(crate) async fn publish_clip(
    app: &App,
    viewer: &Viewer,
    card: ClipCard,
) -> Result<(), AppError> {
    let message = ChatMessage {
        id: format!("sc-{}", random_id()?),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: site_author(viewer),
        text: format!("🎬 {}", card.title),
        reply_to: None,
        reply_hint: None,
        notice: None,
        sticker: None,
        clip: Some(card),
        sent_at_ms: now_ms(),
    };
    publish_and_relay(app, message, false).await
}

/// Shows a channel event, such as the streamer's announcement, in this site's chat only.
pub async fn publish_site_notice(
    app: &App,
    author: &str,
    text: &str,
    kind: NoticeKind,
) -> Result<(), AppError> {
    let verdict = app.word_rules().check(text, Platform::SyrnykCast);
    let message = ChatMessage {
        id: format!("sc-{}", random_id()?),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: "channel".into(),
            display_name: author.to_owned(),
            person_id: None,
            is_owner: true,
            is_moderator: false,
            handle: String::new(),
            badges: Vec::new(),
        },
        text: verdict.text,
        reply_to: None,
        reply_hint: None,
        notice: Some(ChatNotice {
            kind,
            count: 0,
            amount: String::new(),
            level: String::new(),
            detail: String::new(),
            recipient: String::new(),
            choice: None,
        }),
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    };
    if let Some(view) = store_message(app, &message, false).await? {
        app.publish(ServerEvent::Message {
            message: Box::new(view),
        });
    }
    Ok(())
}

/// The newest recent message by someone with this name or mention name.
async fn find_mentioned(app: &App, mentioned: &str) -> Result<Option<String>, AppError> {
    let wanted = mentioned.to_lowercase();
    let since = now_ms() - MENTION_WINDOW_MS;
    Ok(app
        .db
        .run(move |db| {
            let mut rows = db.prepare(
                "SELECT id, author_name, author_handle FROM messages
                 WHERE deleted_at IS NULL AND hidden = 0 AND notice IS NULL AND sent_at >= ?1
                 ORDER BY sent_at DESC, rowid DESC LIMIT ?2",
            )?;
            let found = rows
                .query_map(params![since, MENTION_SEARCH_ROWS], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })?
                .filter_map(Result::ok)
                .find(|(_, name, handle)| {
                    name.trim_start_matches('@').to_lowercase() == wanted
                        || handle.trim_start_matches('@').to_lowercase() == wanted
                })
                .map(|(id, _, _)| id);
            Ok::<_, rusqlite::Error>(found)
        })
        .await?)
}

/// Treats `@name text` as an answer to that person, as people do where replies do not exist.
async fn answer_leading_mention(app: &App, message: &mut ChatMessage) -> Result<(), AppError> {
    if message.reply_to.is_some() || message.reply_hint.is_some() || message.notice.is_some() {
        return Ok(());
    }
    let Some((mentioned, rest)) = leading_mention(&message.text) else {
        return Ok(());
    };
    if rest.is_empty() {
        return Ok(());
    }
    if let Some(parent) = find_mentioned(app, mentioned).await? {
        let rest = rest.to_owned();
        message.reply_to = Some(parent);
        message.text = rest;
    }
    Ok(())
}

/// Finds which platform message to thread a relayed reply under.
async fn reply_target_on(
    app: &App,
    parent: Option<String>,
    destination: Platform,
) -> Result<Option<String>, AppError> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    let platform = destination.as_str();
    Ok(app
        .db
        .run(move |db| {
            let original: Option<String> = db
                .query_row(
                    "SELECT platform_message_id FROM messages WHERE id = ?1 AND platform = ?2",
                    (&parent, platform),
                    |row| row.get(0),
                )
                .optional()?
                .flatten();
            if original.is_some() {
                return Ok(original);
            }
            db.query_row(
                "SELECT platform_message_id FROM relay_copies WHERE source_id = ?1 AND platform = ?2",
                (&parent, platform),
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

async fn publish_and_relay(app: &App, message: ChatMessage, hidden: bool) -> Result<(), AppError> {
    publish_and_relay_named(app, message, hidden, None).await
}

/// [`publish_and_relay`] for a message whose author's name the site replaced on arrival;
/// `refused` says why, so the bot never thanks a follower under the stand-in name.
async fn publish_and_relay_named(
    app: &App,
    mut message: ChatMessage,
    hidden: bool,
    refused: Option<HiddenName>,
) -> Result<(), AppError> {
    replace_muscovy_flag(&mut message);
    let Some(mut view) = store_message(app, &message, hidden).await? else {
        return Ok(());
    };
    attach_previews(app, std::slice::from_mut(&mut view)).await?;
    if !hidden {
        crate::link_safety::queue_if_suspicious(app, &message, &view).await?;
    }
    // A link not seen before gets its preview in the background; pages add it when it arrives.
    // This site's own link to a pack needs no preview: it has the pack's card (В-463).
    let own_pack = view
        .link
        .as_deref()
        .and_then(|link| crate::packs::linked_pack(link, &app.config.base_url))
        .is_some();
    if !hidden && view.link.is_some() && view.preview.is_none() && !own_pack {
        crate::link_previews::want(app, &view.text);
    }
    let parent = view.reply.clone();
    let speech = (view.id.clone(), view.author.clone(), view.text.clone());
    app.publish(ServerEvent::Message {
        message: Box::new(view),
    });
    if hidden {
        return Ok(());
    }
    let (id, author, text) = speech;
    if message.notice.is_none() {
        crate::webhooks::notify_chat(app, &message);
        crate::tts::offer(app, id, author, &text).await?;
        crate::channel_friends::greet(app, &message).await?;
        if let Some(person) = message.author.person_id.clone() {
            crate::achievements::record_message(app, person).await?;
        }
    } else if let Some(notice) = message
        .notice
        .as_ref()
        .filter(|notice| notice.kind == NoticeKind::Support)
    {
        crate::tts::offer_support(app, id, author, &notice.amount, &text).await?;
    }
    if !relays_onward(app, &message).await? {
        return Ok(());
    }
    let Some(bridge) = app.current_bridge() else {
        return Ok(());
    };
    let kind = message.notice.as_ref().map(|notice| notice.kind);
    // Platforms do not show follows in their own chat, so the bot thanks people there with the
    // streamer's template, never with a name that fails the check (В-692).
    if kind == Some(NoticeKind::Follow) {
        crate::follow_thanks::thank(app, &message, refused);
        return Ok(());
    }
    let site = app.site();
    if (kind.is_some() && !site.relay.notices) || kind == Some(NoticeKind::Rename) {
        return Ok(());
    }
    let rules = app.word_rules();
    let host = app.config.public_host();
    for destination in [Platform::Twitch, Platform::YouTube] {
        if destination == message.platform || !site.relay.enabled_for(destination) {
            continue;
        }
        let reply = ReplyContext {
            platform_message_id: reply_target_on(app, message.reply_to.clone(), destination)
                .await?,
            to_name: parent.as_ref().map(|parent| parent.author.clone()),
            to_handle: parent.as_ref().map(|parent| parent.handle.clone()),
            to_platform: parent.as_ref().map(|parent| parent.platform),
        };
        if let Some(line) = format_for_site(&message, destination, &rules, reply, host.as_deref()) {
            let author_key = format!(
                "{}:{}",
                message.platform.as_str(),
                message.author.platform_user_id
            );
            bridge.relay(author_key, line);
        }
    }
    Ok(())
}

/// A signed-in viewer follows the channel for the first time: the chat, the on-screen alerts and
/// the other platforms learn it the same way as a Twitch follow.
///
/// # Errors
/// Fails when the message cannot be stored.
pub async fn announce_site_follow(app: &App, viewer: &Viewer) -> Result<(), AppError> {
    let message = ChatMessage {
        id: format!("sc-{}", random_id().map_err(AppError::from)?),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: viewer.id.clone(),
            display_name: viewer.display_name.clone(),
            person_id: Some(viewer.id.clone()),
            is_owner: viewer.is_owner(),
            is_moderator: viewer.can(Permission::DeleteMessages),
            handle: String::new(),
            badges: Vec::new(),
        },
        text: String::new(),
        reply_to: None,
        reply_hint: None,
        notice: Some(syrnyk_core::chat::ChatNotice {
            kind: NoticeKind::Follow,
            count: 0,
            amount: String::new(),
            level: String::new(),
            detail: String::new(),
            recipient: String::new(),
            choice: None,
        }),
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    };
    publish_and_relay(app, message, false).await
}

/// A person of this site changed their name: the chat says who they were
/// (В-536). The line stays on this site; Twitch and YouTube do not know the site's names.
///
/// # Errors
/// Fails when the message cannot be stored.
pub async fn announce_rename(
    app: &App,
    viewer: &Viewer,
    name: &str,
    old: &str,
) -> Result<(), AppError> {
    let message = ChatMessage {
        id: format!("sc-{}", random_id().map_err(AppError::from)?),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: viewer.id.clone(),
            display_name: name.to_owned(),
            person_id: Some(viewer.id.clone()),
            is_owner: viewer.is_owner(),
            is_moderator: viewer.can(Permission::DeleteMessages),
            handle: String::new(),
            badges: Vec::new(),
        },
        text: String::new(),
        reply_to: None,
        reply_hint: None,
        notice: Some(syrnyk_core::chat::ChatNotice {
            kind: NoticeKind::Rename,
            count: 0,
            amount: String::new(),
            level: String::new(),
            detail: old.to_owned(),
            recipient: String::new(),
            choice: None,
        }),
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    };
    publish_and_relay(app, message, false).await
}

/// A donation from a support service such as Donatello.
pub struct Donation {
    /// Stable message id, so the same donation is never shown twice.
    pub id: String,
    /// Donor name as the service gives it, or «Анонім».
    pub name: String,
    /// Amount with its currency sign.
    pub amount: String,
    /// The donor's words; may be empty.
    pub message: String,
    /// Name of the service.
    pub source: &'static str,
    /// A picture and a sound the donor chose for the alert.
    pub choice: Option<NoticeChoice>,
}

/// Settings key of the donations shown lately.
const SHOWN_KEY: &str = "donations_shown";
/// How many of them are remembered: more than a busy day brings.
const SHOWN_LIMIT: usize = 500;

/// Ids of the donations shown lately, oldest first.
fn donations_shown(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let stored: Option<String> = db
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [SHOWN_KEY],
            |row| row.get(0),
        )
        .optional()?;
    Ok(stored
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

/// Adds a donation to those shown lately.
fn note_donation_shown(db: &mut Connection, id: String) -> rusqlite::Result<()> {
    let transaction = db.transaction()?;
    let mut shown = donations_shown(&transaction)?;
    shown.retain(|known| *known != id);
    shown.push(id);
    let extra = shown.len().saturating_sub(SHOWN_LIMIT);
    shown.drain(..extra);
    transaction.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (SHOWN_KEY, serde_json::to_string(&shown).unwrap_or_default()),
    )?;
    transaction.commit()
}

/// Shows a donation as a «Підтримка» notice in chat; the on-screen alerts show it like a Super
/// Chat, and the other platforms get it by the same relay settings as other notices. The donor's
/// name and words pass the site's word filter: a name that does not pass becomes «Анонім».
///
/// The same donation shows once. The chat keeps a line for as long as the streamer chose, a day by
/// default, while a service may send a donation again later than that, so the ids of the last
/// donations are remembered apart from the chat.
///
/// # Errors
/// Fails when the message cannot be stored.
pub async fn announce_donation(app: &App, donation: Donation) -> Result<(), AppError> {
    announce_support(app, donation, false).await
}

/// The same for a payment that repeats every month: the line says «Щомісячна підтримка».
///
/// # Errors
/// Fails when the message cannot be stored.
pub async fn announce_monthly_donation(app: &App, donation: Donation) -> Result<(), AppError> {
    announce_support(app, donation, true).await
}

/// A donor's name as people may see it: one that does not pass the word filter becomes «Анонім».
pub(crate) fn donor_name(app: &App, name: String) -> String {
    if app.word_rules().check(&name, Platform::SyrnykCast).action == WordAction::Allow {
        name
    } else {
        "Анонім".to_owned()
    }
}

async fn announce_support(app: &App, donation: Donation, monthly: bool) -> Result<(), AppError> {
    let id = donation.id.clone();
    let shown = app
        .db
        .run(move |db| Ok(donations_shown(db)?.contains(&id)))
        .await?;
    if shown {
        return Ok(());
    }
    let id = donation.id.clone();
    let name = donor_name(app, donation.name);
    let rules = app.word_rules();
    let words = rules.check(&donation.message, Platform::SyrnykCast);
    let text = if words.action >= WordAction::Drop {
        String::new()
    } else {
        words.text
    };
    let message = ChatMessage {
        id: donation.id,
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: donation.source.to_lowercase(),
            display_name: name,
            person_id: None,
            is_owner: false,
            is_moderator: false,
            handle: String::new(),
            badges: Vec::new(),
        },
        text,
        reply_to: None,
        reply_hint: None,
        notice: Some(ChatNotice {
            kind: NoticeKind::Support,
            count: u32::from(monthly),
            amount: donation.amount,
            level: String::new(),
            detail: donation.source.to_owned(),
            recipient: String::new(),
            choice: donation.choice.map(Box::new),
        }),
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    };
    publish_and_relay(app, message, false).await?;
    app.db.run(move |db| note_donation_shown(db, id)).await?;
    Ok(())
}

/// Thanks a viewer in chat for a subscription given to someone else (В-433, В-434).
///
/// # Errors
/// Fails when the message cannot be stored.
pub async fn announce_gift(app: &App, gift: &crate::subscriptions::Gift) -> Result<(), AppError> {
    let message = ChatMessage {
        id: format!("gift-{}-{}", gift.giver_id, now_ms()),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: gift.giver_id.clone(),
            display_name: gift.giver_name.clone(),
            person_id: Some(gift.giver_id.clone()),
            is_owner: false,
            is_moderator: false,
            handle: String::new(),
            badges: Vec::new(),
        },
        text: String::new(),
        reply_to: None,
        reply_hint: None,
        notice: Some(ChatNotice {
            kind: NoticeKind::Gift,
            count: 0,
            amount: String::new(),
            level: gift.tier_name.clone(),
            detail: "SyrnykCast".into(),
            recipient: gift.recipient_name.clone(),
            choice: None,
        }),
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    };
    publish_and_relay(app, message, false).await
}

/// Thanks a new or returning subscriber in this site's chat; the on-screen alerts show it as a
/// subscription, and the other platforms get it by the same relay settings as other notices.
///
/// # Errors
/// Fails when the database fails.
pub async fn announce_subscription(
    app: &App,
    granted: &crate::subscriptions::Granted,
) -> Result<(), AppError> {
    let message = ChatMessage {
        id: format!("sub-{}-{}", granted.person_id, now_ms()),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: granted.person_id.clone(),
            display_name: granted.name.clone(),
            person_id: Some(granted.person_id.clone()),
            is_owner: false,
            is_moderator: false,
            handle: String::new(),
            badges: Vec::new(),
        },
        text: String::new(),
        reply_to: None,
        reply_hint: None,
        notice: Some(ChatNotice {
            kind: NoticeKind::Subscription,
            count: granted.months,
            amount: String::new(),
            level: granted.tier_name.clone(),
            detail: "SyrnykCast".into(),
            recipient: String::new(),
            choice: None,
        }),
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    };
    publish_and_relay(app, message, false).await
}

async fn resolve_person(
    app: &App,
    platform: Platform,
    user_id: String,
) -> Result<Option<String>, AppError> {
    let platform = platform.as_str();
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT person_id FROM platform_links WHERE platform = ?1 AND platform_user_id = ?2",
                (platform, user_id),
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

async fn resolve_parent(
    app: &App,
    platform: Platform,
    parent: Option<String>,
) -> Result<Option<String>, AppError> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    let platform = platform.as_str();
    Ok(app
        .db
        .run(move |db| {
            let copy: Option<String> = db
                .query_row(
                    "SELECT source_id FROM relay_copies WHERE platform = ?1 AND platform_message_id = ?2",
                    (platform, &parent),
                    |row| row.get(0),
                )
                .optional()?;
            if copy.is_some() {
                return Ok(copy);
            }
            db.query_row(
                "SELECT id FROM messages WHERE platform = ?1 AND platform_message_id = ?2",
                (platform, &parent),
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

/// True when the language rule applies to this author on this platform.
pub async fn language_rule_hits(
    app: &App,
    platform: Platform,
    account: String,
    text: &str,
) -> Result<Option<WordAction>, AppError> {
    let action = app.site().language_filter.action_for(platform);
    if action == WordAction::Allow || !is_russian(text) {
        return Ok(None);
    }
    let name = platform.as_str();
    let allowed: bool = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM language_allowlist WHERE platform = ?1 AND platform_user_id = ?2)",
                (name, account),
                |row| row.get(0),
            )
        })
        .await?;
    Ok((!allowed).then_some(action))
}

/// Applies the language rule to a message from another platform. True means hide it.
async fn police_language(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if message.author.is_owner || message.author.is_moderator {
        return Ok(false);
    }
    let hit = language_rule_hits(
        app,
        message.platform,
        message.author.platform_user_id.clone(),
        &message.text,
    )
    .await?;
    let Some(action) = hit else { return Ok(false) };
    filter_queue::record(
        app,
        Catch {
            platform: message.platform,
            account_id: message.author.platform_user_id.clone(),
            person_id: message.author.person_id.clone(),
            author_name: message.author.display_name.clone(),
            text: message.text.clone(),
            reason: CatchReason::Language,
            rules: Vec::new(),
            action: action.max(WordAction::Drop),
        },
    )
    .await?;
    if let (Some(bridge), Some(id)) = (app.current_bridge(), &message.platform_message_id) {
        let command = ModerationCommand::DeleteMessage {
            platform_message_id: id.clone(),
        };
        if let Err(error) = bridge.moderate(message.platform, command).await {
            tracing::warn!(platform = message.platform.as_str(), %error, "could not delete a message");
        }
    }
    match action {
        WordAction::Timeout { seconds } => {
            punish_platform_user(app, message, SanctionKind::Timeout { seconds }).await
        }
        WordAction::Ban => punish_platform_user(app, message, SanctionKind::Ban).await,
        _ => {}
    }
    Ok(true)
}

/// Moderates a message on the platform where it was written and returns the verdict.
async fn police_origin(app: &App, message: &ChatMessage) -> Option<Verdict> {
    let site = app.site();
    if !site.censor_platform_chat || message.author.is_owner || message.author.is_moderator {
        return None;
    }
    let verdict = app.word_rules().check(&message.text, message.platform);
    if verdict.action == WordAction::Allow {
        return None;
    }
    let bridge = app.current_bridge()?;
    if let Some(id) = &message.platform_message_id {
        let command = ModerationCommand::DeleteMessage {
            platform_message_id: id.clone(),
        };
        if let Err(error) = bridge.moderate(message.platform, command).await {
            tracing::warn!(platform = message.platform.as_str(), %error, "could not delete a filtered message");
        }
    }
    match verdict.action {
        WordAction::Timeout { seconds } => {
            punish_platform_user(app, message, SanctionKind::Timeout { seconds }).await
        }
        WordAction::Ban => punish_platform_user(app, message, SanctionKind::Ban).await,
        WordAction::MaskEdges | WordAction::MaskAll => {
            let line = format!(
                "[{}] {}: {}",
                message.platform.tag(),
                message.author.display_name,
                verdict.text
            );
            let name_is_clean = app
                .word_rules()
                .check(&message.author.display_name, message.platform)
                .action
                == WordAction::Allow;
            let text = if name_is_clean {
                line
            } else {
                format!("[{}] глядач: {}", message.platform.tag(), verdict.text)
            };
            bridge.relay(
                format!("censor:{}", message.author.platform_user_id),
                Outbound {
                    destination: message.platform,
                    text,
                    source_id: message.id.clone(),
                    reply_to_platform_id: None,
                    priority: true,
                    // The masked line goes back to the platform it was written on.
                    relayed: false,
                },
            );
        }
        WordAction::Allow | WordAction::Drop | WordAction::Delete => {}
    }
    Some(verdict)
}

async fn punish_platform_user(app: &App, message: &ChatMessage, kind: SanctionKind) {
    let request = SanctionRequest {
        target: Target::Account {
            platform: message.platform,
            platform_user_id: message.author.platform_user_id.clone(),
            display_name: message.author.display_name.clone(),
        },
        kind,
        reason: "Фільтр слів".into(),
        platforms: vec![message.platform, Platform::SyrnykCast],
    };
    if let Err(error) =
        moderation::apply(app, app.site().bot_name.as_str(), request, "filter").await
    {
        tracing::warn!(%error, "automatic sanction failed");
    }
}

/// Handles a message that arrived from another platform.
pub async fn ingest_external(
    app: &App,
    mut message: ChatMessage,
    parent: Option<String>,
) -> Result<(), AppError> {
    // Nothing from another platform may break the page or the server either (В-701).
    message.text = tame(&message.text);
    message.author.display_name = tame(&message.author.display_name);
    message.author.person_id = if name_own_bot(app, &mut message) {
        None
    } else {
        resolve_person(
            app,
            message.platform,
            message.author.platform_user_id.clone(),
        )
        .await?
    };
    message.reply_to = resolve_parent(app, message.platform, parent).await?;
    if message.reply_to.is_some() {
        // The answered message is stored here, so its own row describes it best.
        message.reply_hint = None;
    }
    // A name such as `strimerpidaras` is never written out on this site either; moderators still
    // see the account by its platform id.
    let refused = check_name(
        &message.author.display_name,
        Platform::SyrnykCast,
        &app.word_rules(),
    )
    .err();
    if refused.is_some() {
        message.author.display_name = FALLBACK_NAME.to_owned();
        message.author.handle = String::new();
    }
    answer_leading_mention(app, &mut message).await?;
    let wrong_language = police_language(app, &message).await?;
    // The streamer gave this account immunity from the word filter in the «Видалено фільтром»
    // queue. Text sent on to other platforms still passes `format_for`.
    let immune = filter_queue::is_immune(
        app,
        message.platform,
        message.author.platform_user_id.clone(),
    )
    .await?;
    let written = message.text.clone();
    let origin = if wrong_language || immune {
        None
    } else {
        police_origin(app, &message).await
    };
    if let Some(origin) = &origin {
        message.text.clone_from(&origin.text);
    }
    let verdict = if immune {
        Verdict {
            action: WordAction::Allow,
            text: message.text.clone(),
            hits: Vec::new(),
        }
    } else {
        app.word_rules().check(&message.text, Platform::SyrnykCast)
    };
    let strongest = match &origin {
        Some(origin) if origin.action >= verdict.action => origin,
        _ => &verdict,
    };
    if !wrong_language && strongest.action >= WordAction::Drop {
        let catch = Catch::words(
            message.platform,
            message.author.platform_user_id.clone(),
            message.author.person_id.clone(),
            message.author.display_name.clone(),
            &written,
            strongest,
        );
        filter_queue::record(app, catch).await?;
    }
    let sanctioned = moderation::account_is_sanctioned(
        app,
        message.platform,
        message.author.platform_user_id.clone(),
    )
    .await?;
    let hidden = wrong_language || sanctioned || verdict.action >= WordAction::Drop;
    message.text = verdict.text;
    let incoming = (!hidden).then(|| message.clone());
    publish_and_relay_named(app, message, hidden, refused).await?;
    if let Some(incoming) = incoming {
        crate::commands::respond(app, &incoming).await?;
    }
    Ok(())
}

/// The bot's own lines on a platform (an announcement, an answer to a command) were written for
/// that chat, and the other chats get their own copy, so passing them on would repeat them there.
fn is_bot_line(message: &ChatMessage) -> bool {
    message.author.badges.contains(&AuthorBadge::Bot)
}

/// Whether a message goes on to the other platforms: not the bot's own lines, and not a call of
/// a chat command, which is answered in its own chat and means nothing elsewhere.
async fn relays_onward(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    Ok(!is_bot_line(message) && !crate::commands::is_call(app, message).await?)
}

/// Shows the bot's answer to a command in this site's chat, without sending it anywhere else.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn publish_bot_answer(app: &App, message: ChatMessage) -> Result<(), AppError> {
    publish_and_relay(app, message, false).await
}

/// The channel's own bot writes on Twitch and YouTube under whatever its account is called there.
/// In this chat and on the stream screen it always carries the one name from the settings, with
/// the bot badge. When the streamer's own account serves as the bot, its lines
/// are the streamer's and keep the streamer's name. The platform login stays for moderators and
/// for answers sent back to the platform.
fn name_own_bot(app: &App, message: &mut ChatMessage) -> bool {
    if message.author.is_owner {
        return false;
    }
    let own = app
        .own_bots
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&message.platform)
        .is_some_and(|id| *id == message.author.platform_user_id);
    if own {
        message.author.display_name = app.site().bot_name.clone();
        message.author.badges = vec![AuthorBadge::Bot];
    }
    own
}

/// Routes one event from the platform bridge.
pub async fn handle_bridge_event(app: &App, event: BridgeEvent) -> Result<(), AppError> {
    match event {
        BridgeEvent::Chat {
            message,
            reply_to_platform_id,
        } => ingest_external(app, *message, reply_to_platform_id).await,
        BridgeEvent::ChatCleared { platform } => {
            moderation::clear_platform(app, platform, platform.as_str()).await
        }
        BridgeEvent::UserMessagesCleared {
            platform,
            platform_user_id,
        } => moderation::mirror_user_clear(app, platform, platform_user_id).await,
        BridgeEvent::MessageDeleted {
            platform,
            platform_message_id,
        } => moderation::mirror_deletion(app, platform, platform_message_id).await,
        BridgeEvent::UserBanned {
            platform,
            platform_user_id,
            display_name,
            reason,
            until_ms,
        } => {
            moderation::mirror_platform_ban(
                app,
                platform,
                platform_user_id,
                display_name,
                reason,
                until_ms,
            )
            .await
        }
        BridgeEvent::UserUnbanned {
            platform,
            platform_user_id,
        } => moderation::mirror_platform_unban(app, platform, platform_user_id).await,
        BridgeEvent::RelaySent {
            source_id,
            platform,
            platform_message_id,
        } => {
            app.db
                .run(move |db| {
                    db.execute(
                        "INSERT OR REPLACE INTO relay_copies (platform, platform_message_id, source_id) VALUES (?1, ?2, ?3)",
                        (platform.as_str(), platform_message_id, source_id),
                    )
                    .map(|_| ())
                })
                .await?;
            Ok(())
        }
        BridgeEvent::TokensRefreshed {
            account,
            replaced,
            tokens,
        } => crate::linked::save_tokens(app, account, &replaced, tokens).await,
        BridgeEvent::Connection {
            platform,
            connected,
            detail,
        } => {
            app.connections
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(platform, (connected, detail.clone()));
            if connected {
                app.dyndns.connection_is_back();
            }
            app.publish(ServerEvent::Connection {
                platform,
                connected,
                detail,
            });
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message_with(badges: Vec<AuthorBadge>) -> ChatMessage {
        ChatMessage {
            id: "tw-1".into(),
            platform: Platform::Twitch,
            platform_message_id: Some("1".into()),
            author: ChatAuthor {
                sub_badge: None,
                color: None,
                platform_user_id: "200".into(),
                display_name: "Syrnyk".into(),
                person_id: None,
                is_owner: false,
                is_moderator: true,
                handle: String::new(),
                badges,
            },
            text: "Оголошення для всіх".into(),
            reply_to: None,
            reply_hint: None,
            notice: None,
            sent_at_ms: 0,
            sticker: None,
            clip: None,
        }
    }

    #[test]
    fn the_bots_own_lines_are_not_sent_on_to_other_platforms() {
        assert!(is_bot_line(&message_with(vec![AuthorBadge::Bot])));
        assert!(!is_bot_line(&message_with(vec![AuthorBadge::Subscriber])));
        assert!(!is_bot_line(&message_with(Vec::new())));
    }
}
