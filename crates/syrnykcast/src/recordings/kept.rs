//! Clips kept on the site (requirements В-119, В-121): the author of a ready clip gives it a title
//! and shows it in the site's chat as a card. The video stays in `<data>/clips/kept`; a frame from
//! its middle shows on the card, and the video loads only when someone presses the card.
//!
//! Limits (docs/CLIPS.md, requirement В-142): nothing is kept while the disk has less free space
//! than the owner's floor; one person shows at most the owner's number of clips a day (moderators
//! and the owner are not limited); all kept clips stay within the owner's space, the oldest going
//! first, their cards then saying the clip is gone. The author or a moderator deletes a clip
//! together with its message.

use crate::app::{App, AppError};
use crate::chat::{self, ChatRefusal};
use crate::people::Viewer;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::ClipCard;
use syrnyk_core::roles::Permission;
use syrnyk_media::clip::low_priority;

/// The longest title, in characters.
pub const TITLE_CHARS: usize = 100;
/// The longest FFmpeg may take for the card's frame.
const FRAME_TIMEOUT: Duration = Duration::from_secs(30);
/// The frame's height at most: a card is small.
const FRAME_HEIGHT: u32 = 360;
/// The span of the daily limit.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Why a clip was not kept.
#[derive(Debug)]
pub enum KeepRefusal {
    /// The title is empty or longer than [`TITLE_CHARS`].
    Title,
    /// This person has no ready clip under that number, or it is kept already.
    NotReady,
    /// The chat refused the title or its author: a ban, writing too fast, the word filter.
    Chat(ChatRefusal),
    /// The disk has less free space than the owner's floor.
    NoSpace,
    /// The disk chosen for kept clips (`clips_dir`, В-143) is not mounted.
    DiskMissing,
    /// This person showed the owner's number of clips in the last 24 hours.
    Quota(u32),
    /// The server could not keep the file.
    Internal(AppError),
}

/// Why a kept clip was not deleted.
#[derive(Debug)]
pub enum RemoveRefusal {
    /// No such kept clip.
    NotFound,
    /// Neither its author nor a moderator.
    NotAllowed,
    /// The server failed.
    Internal(AppError),
}

/// Clips kept on the site, for the owner's panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct KeptSpace {
    /// How many.
    pub count: u64,
    /// The space their videos take.
    pub bytes: u64,
}

/// The folder new clips are kept in: `clips_dir` from the configuration when the owner put them
/// on another disk (В-143), otherwise inside the data folder.
#[must_use]
pub fn folder(app: &App) -> PathBuf {
    app.config
        .clips_dir
        .clone()
        .unwrap_or_else(|| default_folder(app))
}

fn default_folder(app: &App) -> PathBuf {
    app.config.data_dir.join("clips").join("kept")
}

/// Where a kept clip's file lies: the current folder first, then the data folder, where clips
/// kept before the owner chose another disk stay.
fn find(app: &App, name: &str) -> Option<PathBuf> {
    [folder(app), default_folder(app)]
        .into_iter()
        .map(|place| place.join(name))
        .find(|path| path.is_file())
}

/// The video of a kept clip, when it is there.
#[must_use]
pub fn video(app: &App, id: i64) -> Option<PathBuf> {
    find(app, &format!("{id}.mp4"))
}

/// The card's frame of a kept clip, when it was made.
#[must_use]
pub fn frame(app: &App, id: i64) -> Option<PathBuf> {
    find(app, &format!("{id}.jpg"))
}

/// Why clips cannot be kept on the disk chosen for them right now: the disk is not mounted (its
/// mount point would be an empty folder on the system disk) or it is short of free space.
fn kept_disk_problem(app: &App, min_free_gb: u32) -> Option<KeepRefusal> {
    if !disk_has_room(app, min_free_gb) {
        return Some(KeepRefusal::NoSpace);
    }
    let chosen = app.config.clips_dir.as_ref()?;
    if crate::storage::missing_disk(chosen).is_some() {
        return Some(KeepRefusal::DiskMissing);
    }
    crate::disk::free_bytes(chosen)
        .is_some_and(|free| free < u64::from(min_free_gb) * super::GB)
        .then_some(KeepRefusal::NoSpace)
}

/// Whether a title may be offered to the chat's checks: not empty, not too long.
fn title_fits(title: &str) -> bool {
    let length = title.trim().chars().count();
    (1..=TITLE_CHARS).contains(&length)
}

/// Keeps the ready clip `job` of `viewer` on the site under `title` and shows it in the chat.
/// Returns the kept clip's number.
///
/// # Errors
/// [`KeepRefusal`] says why the clip was not kept.
pub async fn keep(
    app: &Arc<App>,
    viewer: &Viewer,
    job: u64,
    title: &str,
) -> Result<i64, KeepRefusal> {
    if !title_fits(title) {
        return Err(KeepRefusal::Title);
    }
    let chosen = super::settings(app).await.map_err(KeepRefusal::Internal)?;
    if let Some(problem) = kept_disk_problem(app, chosen.min_free_gb) {
        return Err(problem);
    }
    let limited = !(viewer.is_owner() || viewer.can(Permission::DeleteMessages));
    if limited && chosen.clips_per_day > 0 {
        let shown = shown_since(app, &viewer.id, now_ms() - DAY_MS)
            .await
            .map_err(KeepRefusal::Internal)?;
        if shown >= u64::from(chosen.clips_per_day) {
            return Err(KeepRefusal::Quota(chosen.clips_per_day));
        }
    }
    let title = chat::clip_title(app, viewer, title)
        .await
        .map_err(KeepRefusal::Chat)?;
    let (source, bytes, seconds) =
        super::clips::mark_kept(app, job, &viewer.id).ok_or(KeepRefusal::NotReady)?;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a clip lasts a few minutes at most"
    )]
    let duration_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let person = viewer.id.clone();
    let stored_title = title.clone();
    let id = app
        .db
        .run(move |db| {
            db.execute(
                "INSERT INTO kept_clips (person_id, title, duration_ms, bytes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    person,
                    stored_title,
                    i64::try_from(duration_ms).unwrap_or(i64::MAX),
                    i64::try_from(bytes).unwrap_or(i64::MAX),
                    now_ms()
                ],
            )?;
            Ok(db.last_insert_rowid())
        })
        .await
        .map_err(|error| KeepRefusal::Internal(error.into()))?;
    let target = folder(app).join(format!("{id}.mp4"));
    let placed = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // The waiting clip stays for its download; a link costs no space on the same disk.
        std::fs::hard_link(&source, &target)
            .or_else(|_| std::fs::copy(&source, &target).map(|_| ()))
    })
    .await
    .unwrap_or_else(|_| Err(std::io::Error::other("the copy stopped")));
    if let Err(error) = placed {
        let _ = forget(app, id).await;
        return Err(KeepRefusal::Internal(error.into()));
    }
    if make_frame(app, id, seconds).await {
        app.db
            .run(move |db| {
                db.execute("UPDATE kept_clips SET has_frame = 1 WHERE id = ?1", [id])?;
                Ok(())
            })
            .await
            .map_err(|error| KeepRefusal::Internal(error.into()))?;
    }
    chat::publish_clip(
        app,
        viewer,
        ClipCard {
            id,
            title,
            duration_ms,
        },
    )
    .await
    .map_err(KeepRefusal::Internal)?;
    if let Err(error) = trim(app, u64::from(chosen.clips_gb) * super::GB).await {
        tracing::warn!(%error, "old kept clips could not be removed");
    }
    Ok(id)
}

/// Whether the disk of the data folder keeps at least `min_free_gb` free. Unknown free space
/// does not stop clips, as it does not stop recordings.
#[must_use]
pub fn disk_has_room(app: &App, min_free_gb: u32) -> bool {
    crate::disk::free_bytes(&app.config.data_dir)
        .is_none_or(|free| free >= u64::from(min_free_gb) * super::GB)
}

/// Clips `person` kept since `since_ms`.
async fn shown_since(app: &App, person: &str, since_ms: i64) -> Result<u64, AppError> {
    let person = person.to_owned();
    let count: i64 = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT COUNT(*) FROM kept_clips WHERE person_id = ?1 AND created_at >= ?2",
                params![person, since_ms],
                |row| row.get(0),
            )
        })
        .await?;
    Ok(u64::try_from(count).unwrap_or(0))
}

/// The clips kept on the site, for the owner's panel.
///
/// # Errors
/// Fails when the database fails.
pub async fn space(app: &App) -> Result<KeptSpace, AppError> {
    let (count, bytes): (i64, i64) = app
        .db
        .run(|db| {
            db.query_row(
                "SELECT COUNT(*), COALESCE(SUM(bytes), 0) FROM kept_clips",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
        })
        .await?;
    Ok(KeptSpace {
        count: u64::try_from(count).unwrap_or(0),
        bytes: u64::try_from(bytes).unwrap_or(0),
    })
}

/// A kept clip in the site's clips section (В-540).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GalleryClip {
    /// Its number, for `/api/v1/kept-clips/{id}/video` and `…/frame`.
    pub id: i64,
    /// The author's title.
    pub title: String,
    /// The author's name on the site now.
    pub author: String,
    /// Length.
    pub duration_ms: i64,
    /// When it was kept, Unix milliseconds.
    pub created_at: i64,
    /// A frame for the card exists.
    pub has_frame: bool,
}

/// Clips shown on one page of the section.
pub const GALLERY_PAGE: u32 = 30;

/// Kept clips for the clips section (В-540), newest first, older than `before` when given.
/// A clip whose chat card a moderator hid or deleted, or whose author is banned now, is left out,
/// as it is gone from the chat too.
///
/// # Errors
/// Fails when the database fails.
pub async fn gallery(app: &App, before: Option<i64>) -> Result<Vec<GalleryClip>, AppError> {
    listed(app, None, before, i64::from(GALLERY_PAGE)).await
}

/// One kept clip as its link shows it, under the same rules as the gallery.
///
/// # Errors
/// Fails when the database fails.
pub async fn one(app: &App, id: i64) -> Result<Option<GalleryClip>, AppError> {
    Ok(listed(app, Some(id), None, 1).await?.pop())
}

/// Clips anyone may see, newest first: not those whose chat card a moderator deleted, nor those of
/// a banned author.
async fn listed(
    app: &App,
    id: Option<i64>,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<GalleryClip>, AppError> {
    let now = now_ms();
    Ok(app
        .db
        .read(move |db| {
            let mut statement = db.prepare(
                "SELECT k.id, k.title, p.display_name, k.duration_ms, k.created_at, k.has_frame
                 FROM kept_clips k JOIN people p ON p.id = k.person_id
                 WHERE (?1 IS NULL OR k.id < ?1) AND (?4 IS NULL OR k.id = ?4)
                   AND NOT EXISTS (SELECT 1 FROM messages m
                                   WHERE m.clip IS NOT NULL AND json_extract(m.clip, '$.id') = k.id
                                     AND (m.deleted_at IS NOT NULL OR m.hidden = 1))
                   AND NOT EXISTS (SELECT 1 FROM sanctions s
                                   WHERE s.person_id = k.person_id AND s.kind = 'ban'
                                     AND s.lifted_at IS NULL
                                     AND (s.expires_at IS NULL OR s.expires_at > ?2))
                 ORDER BY k.id DESC LIMIT ?3",
            )?;
            let clips = statement
                .query_map(params![before, now, limit, id], |row| {
                    Ok(GalleryClip {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        author: row.get(2)?,
                        duration_ms: row.get(3)?,
                        created_at: row.get(4)?,
                        has_frame: row.get::<_, i64>(5)? != 0,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(clips)
        })
        .await?)
}

/// The clips past the space `budget`, given newest first as (id, bytes): the newest always stays.
fn over_budget(clips: &[(i64, u64)], budget: u64) -> Vec<i64> {
    let mut used = 0_u64;
    clips
        .iter()
        .enumerate()
        .filter_map(|(index, &(id, bytes))| {
            used = used.saturating_add(bytes);
            (index > 0 && used > budget).then_some(id)
        })
        .collect()
}

/// Removes the oldest kept clips while all of them take more than `budget` bytes. Their
/// messages stay; the cards say the clip is gone.
async fn trim(app: &App, budget: u64) -> Result<(), AppError> {
    let clips: Vec<(i64, u64)> = app
        .db
        .run(|db| {
            let mut statement =
                db.prepare("SELECT id, bytes FROM kept_clips ORDER BY created_at DESC, id DESC")?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                ))
            })?;
            rows.collect()
        })
        .await?;
    for id in over_budget(&clips, budget) {
        forget(app, id).await?;
    }
    Ok(())
}

/// Deletes the kept clip `id` and its message in the chat, for its author or a moderator.
///
/// # Errors
/// [`RemoveRefusal`] says why nothing was deleted.
pub async fn remove(app: &App, viewer: &Viewer, id: i64) -> Result<(), RemoveRefusal> {
    let author: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT person_id FROM kept_clips WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()
        })
        .await
        .map_err(|error| RemoveRefusal::Internal(error.into()))?;
    let author = author.ok_or(RemoveRefusal::NotFound)?;
    if author != viewer.id && !viewer.can(Permission::DeleteMessages) {
        return Err(RemoveRefusal::NotAllowed);
    }
    discard(app, id).await.map_err(RemoveRefusal::Internal)?;
    let messages: Vec<String> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT id FROM messages WHERE clip IS NOT NULL AND deleted_at IS NULL
                 AND json_extract(clip, '$.id') = ?1",
            )?;
            let rows = statement.query_map([id], |row| row.get(0))?;
            rows.collect()
        })
        .await
        .map_err(|error| RemoveRefusal::Internal(error.into()))?;
    for message in messages {
        crate::moderation::delete_message(app, &viewer.display_name, message)
            .await
            .map_err(RemoveRefusal::Internal)?;
    }
    Ok(())
}

/// Deletes the kept clip `id` without touching its message; nothing happens when it is gone
/// already. A moderator deleting the message calls this.
///
/// # Errors
/// Fails when the database fails.
pub async fn discard(app: &App, id: i64) -> Result<(), AppError> {
    forget(app, id).await
}

/// Removes a kept clip's row and files.
async fn forget(app: &App, id: i64) -> Result<(), AppError> {
    app.db
        .run(move |db| {
            db.execute("DELETE FROM kept_clips WHERE id = ?1", [id])?;
            Ok(())
        })
        .await?;
    for path in [video(app, id), frame(app, id)].into_iter().flatten() {
        let _ = tokio::fs::remove_file(path).await;
    }
    Ok(())
}

/// Makes the card's frame from the middle of the clip. A clip without a frame still shows its
/// card, with the title only.
async fn make_frame(app: &App, id: i64, seconds: f64) -> bool {
    let Some(input) = video(app, id) else {
        return false;
    };
    // Beside the video, on whichever disk it was kept.
    let output = input.with_extension("jpg");
    still(app, &input, seconds / 2.0, FRAME_HEIGHT, &output).await
}

/// Writes the picture at `at` seconds of a video as a JPEG at most `height` pixels high, at the
/// lowest priority. Returns whether the file is there.
pub(super) async fn still(app: &App, input: &Path, at: f64, height: u32, output: &Path) -> bool {
    let ffmpeg = &app.config.media.ffmpeg;
    let mut command = match low_priority() {
        Some(nice) => {
            let mut command = tokio::process::Command::new(nice);
            command.args(["-n", "19"]).arg(ffmpeg);
            command
        }
        None => tokio::process::Command::new(ffmpeg),
    };
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-ss"])
        .arg(format!("{:.3}", at.max(0.0)))
        .arg("-i")
        .arg(input)
        .args(["-frames:v", "1", "-vf"])
        .arg(format!("scale=-2:'min({height},ih)'"))
        .args(["-q:v", "5", "-y"])
        .arg(output)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let made = tokio::time::timeout(FRAME_TIMEOUT, command.status()).await;
    matches!(made, Ok(Ok(status)) if status.success()) && output.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_not_empty_and_not_too_long() {
        assert!(title_fits("Перемога в останню секунду"));
        assert!(!title_fits("   "));
        assert!(title_fits(&"я".repeat(TITLE_CHARS)));
        assert!(!title_fits(&"я".repeat(TITLE_CHARS + 1)));
    }

    #[test]
    fn the_oldest_clips_past_the_space_go_and_the_newest_always_stays() {
        // Newest first.
        let clips = [(5, 40), (4, 30), (3, 20), (2, 10)];
        assert!(over_budget(&clips, 100).is_empty());
        assert_eq!(over_budget(&clips, 99), vec![2]);
        assert_eq!(over_budget(&clips, 90), vec![2]);
        assert_eq!(over_budget(&clips, 89), vec![3, 2]);
        // A new clip larger than the whole space still stays; everything else goes.
        assert_eq!(over_budget(&clips, 10), vec![4, 3, 2]);
        assert!(over_budget(&[], 0).is_empty());
    }
}
