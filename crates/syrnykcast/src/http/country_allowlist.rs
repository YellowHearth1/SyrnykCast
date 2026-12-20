//! «Дозволені» for the country refusal (В-664): pass codes from the refusal page that the owner or
//! an admin let in, and how the site's copy of the country database stands (В-659).

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use syrnyk_core::roles::Permission;

/// Whoever may change the site's settings manages the list.
const MANAGE: Permission = Permission::ManageSite;
/// Longest note an admin may keep next to a code, in characters.
const MAX_NOTE_CHARS: usize = 200;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/country-allowlist", get(list).post(add))
        .route("/api/v1/admin/country-allowlist/{code}", delete(remove))
}

/// The codes in «Дозволені», newest first, and the state of the country database.
async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    let codes = app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT code, note, added_at FROM country_allowlist ORDER BY added_at DESC, code",
            )?;
            statement
                .query_map([], |row| {
                    Ok(json!({
                        "code": row.get::<_, String>(0)?,
                        "note": row.get::<_, String>(1)?,
                        "added_at": row.get::<_, i64>(2)?,
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .await?;
    Ok(Json(json!({
        "codes": codes,
        "database": app.geo.status(),
        "blocked": app.config.geo.blocked,
    })))
}

#[derive(Deserialize)]
struct AddBody {
    code: String,
    #[serde(default)]
    note: String,
}

/// Adds a code. Adding one that is already there only replaces its note.
async fn add(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AddBody>,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    let code = crate::geo::clean_code(&body.code).ok_or_else(|| {
        ApiError::BadRequest(
            "Це не код зі сторінки відмови. Код має 12 знаків, наприклад 7K3M-Q9XA-2PRD.".into(),
        )
    })?;
    let note = body.note.split_whitespace().collect::<Vec<_>>().join(" ");
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(ApiError::BadRequest(format!(
            "Примітка — до {MAX_NOTE_CHARS} символів."
        )));
    }
    let added_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        });
    let stored = code.clone();
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO country_allowlist (code, note, added_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(code) DO UPDATE SET note = excluded.note",
                rusqlite::params![stored, note, added_at],
            )
        })
        .await?;
    Ok(Json(json!({ "code": code })))
}

/// Removes a code; the person is refused again on their next request.
async fn remove(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    let code = crate::geo::clean_code(&code).ok_or(ApiError::NotFound)?;
    let removed = app
        .db
        .run(move |db| db.execute("DELETE FROM country_allowlist WHERE code = ?1", [code]))
        .await?;
    if removed == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}
