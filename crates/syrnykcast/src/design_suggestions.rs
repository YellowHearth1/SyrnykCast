//! Designs viewers offer the streamer for the site's gallery (В-173).
//!
//! A signed-in viewer sends the design they made; it waits in a short queue that only people who
//! may change the site see. Adding one puts it into the gallery (`SiteSettings::design_gallery`);
//! turning it down removes it. Nothing reaches other viewers before the streamer's choice, and the
//! queue holds only a name, the design code and who sent it.

use crate::app::{App, AppError};
use crate::settings::{GalleryDesign, MAX_GALLERY_DESIGNS};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use syrnyk_bridge::now_ms;

/// Designs one person may have waiting at once.
pub const MAX_PER_PERSON: i64 = 3;
/// Designs waiting at once on the whole site.
pub const MAX_WAITING: i64 = 100;

/// What became of a viewer's offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Offered {
    /// It waits for the streamer.
    Queued,
    /// The same design is already in the gallery or waiting.
    AlreadyThere,
    /// The person already has as many waiting as allowed.
    TooMany,
    /// The queue is full.
    QueueFull,
    /// The name or the code is not usable.
    Unusable,
}

/// A design waiting for the streamer.
#[derive(Debug, Clone, Serialize)]
pub struct Waiting {
    /// Row id, used to add or turn it down.
    pub id: i64,
    /// The design's name.
    pub name: String,
    /// The design code, as after `#design=`.
    pub code: String,
    /// Who sent it, as their name shows on the site.
    pub from: String,
    /// When it was sent.
    pub created_at: i64,
}

/// Puts a viewer's design into the queue.
///
/// # Errors
/// Fails when the database fails.
pub async fn offer(
    app: &App,
    person_id: String,
    design: &GalleryDesign,
) -> Result<Offered, AppError> {
    let Some(design) = design.cleaned() else {
        return Ok(Offered::Unusable);
    };
    if app
        .site()
        .design_gallery
        .iter()
        .any(|kept| kept.code == design.code)
    {
        return Ok(Offered::AlreadyThere);
    }
    app.db
        .run(move |db| {
            let waiting_same: bool = db
                .query_row(
                    "SELECT 1 FROM design_suggestions WHERE code = ?1",
                    [&design.code],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if waiting_same {
                return Ok(Offered::AlreadyThere);
            }
            let mine: i64 = db.query_row(
                "SELECT count(*) FROM design_suggestions WHERE person_id = ?1",
                [&person_id],
                |row| row.get(0),
            )?;
            if mine >= MAX_PER_PERSON {
                return Ok(Offered::TooMany);
            }
            let all: i64 =
                db.query_row("SELECT count(*) FROM design_suggestions", [], |row| row.get(0))?;
            if all >= MAX_WAITING {
                return Ok(Offered::QueueFull);
            }
            db.execute(
                "INSERT INTO design_suggestions (person_id, name, code, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![person_id, design.name, design.code, now_ms()],
            )?;
            Ok(Offered::Queued)
        })
        .await
        .map_err(AppError::from)
}

/// The designs waiting, oldest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn waiting(app: &App) -> Result<Vec<Waiting>, AppError> {
    app.db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT s.id, s.name, s.code, p.display_name, s.created_at
                 FROM design_suggestions s JOIN people p ON p.id = s.person_id
                 ORDER BY s.created_at, s.id",
            )?;
            statement
                .query_map([], |row| {
                    Ok(Waiting {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        code: row.get(2)?,
                        from: row.get(3)?,
                        created_at: row.get(4)?,
                    })
                })?
                .collect()
        })
        .await
        .map_err(AppError::from)
}

/// Takes a design out of the queue and returns it, if it was there.
///
/// # Errors
/// Fails when the database fails.
pub async fn take(app: &App, id: i64) -> Result<Option<GalleryDesign>, AppError> {
    app.db
        .run(move |db| {
            let found = db
                .query_row(
                    "SELECT name, code FROM design_suggestions WHERE id = ?1",
                    [id],
                    |row| {
                        Ok(GalleryDesign {
                            name: row.get(0)?,
                            code: row.get(1)?,
                        })
                    },
                )
                .optional()?;
            db.execute("DELETE FROM design_suggestions WHERE id = ?1", [id])?;
            Ok(found)
        })
        .await
        .map_err(AppError::from)
}

/// Whether the gallery has room for one more design.
#[must_use]
pub fn gallery_has_room(app: &App) -> bool {
    app.site().design_gallery.len() < MAX_GALLERY_DESIGNS
}
