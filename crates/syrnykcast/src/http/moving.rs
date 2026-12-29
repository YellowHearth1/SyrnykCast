//! Moving the site in the panel (В-471): download an archive of everything, and
//! upload an archive from another computer, which replaces the data on the next start. Only the
//! owner: the archive holds the key that opens every stored secret.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::moving::{
    self, CARRIED, CARRIED_FOLDERS, Contents, DATABASE, KEPT_ASIDE, MoveError, PENDING,
};
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// An upload that is being received.
const RECEIVING: &str = "import-upload.part";
/// Room the disk keeps besides an upload.
const SPARE_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/move", get(status).delete(cancel))
        .route("/api/v1/admin/move/export", get(export))
        .route(
            "/api/v1/admin/move/disk-speed",
            axum::routing::post(disk_speed),
        )
        .route(
            "/api/v1/admin/move/import",
            // A whole site may be large; the disk check below is the real limit.
            post(upload).layer(DefaultBodyLimit::disable()),
        )
}

impl From<MoveError> for ApiError {
    fn from(error: MoveError) -> Self {
        Self::BadRequest(error.to_string())
    }
}

/// Whether an archive waits for the next start, and the folders older imports left.
async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let data_dir = app.config.data_dir.clone();
    let (pending, kept, recordings) = tokio::task::spawn_blocking(move || {
        let pending = moving::verify(&data_dir.join(PENDING)).ok();
        let kept: Vec<String> = std::fs::read_dir(&data_dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| name.starts_with(KEPT_ASIDE))
                    .collect()
            })
            .unwrap_or_default();
        (pending, kept, moving::recordings_size(&data_dir))
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    Ok(Json(json!({
        "pending": pending.map(|manifest| json!({
            "site": manifest.site, "files": manifest.files.len(), "bytes": manifest.total_bytes(),
            "app_version": manifest.app_version, "created_at": manifest.created_at,
        })),
        "kept": kept,
        // What an archive carries, for the «Вручну» panel (В-757): the database and these files.
        "carried": std::iter::once(DATABASE).chain(CARRIED.iter().copied())
            .chain(CARRIED_FOLDERS.iter().copied()).collect::<Vec<_>>(),
        "recordings_bytes": recordings,
        "pending_file": PENDING,
        "site": app.config.origin(),
        "disk": {
            "data_dir": app.config.data_dir.display().to_string(),
            "free_bytes": crate::disk::free_bytes(&app.config.data_dir),
            "total_bytes": crate::disk::total_bytes(&app.config.data_dir),
        },
    })))
}

/// Measures how fast the disk with the site's data writes (requirement В-506), so a slow USB
/// stick or network share is noticed before it slows the site down.
async fn disk_speed(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(
        &app,
        "disk-speed",
        client_ip(&app, &headers, peer.0),
        3,
        60_000,
    )?;
    let data_dir = app.config.data_dir.clone();
    let speed = tokio::task::spawn_blocking(move || crate::disk::write_speed(&data_dir))
        .await
        .map_err(|_| ApiError::Internal)?
        .map_err(|_| {
            ApiError::BadRequest("Не вдалося записати пробний файл у теку даних.".into())
        })?;
    Ok(Json(json!({
        "mb_per_s": (speed * 10.0).round() / 10.0,
        "slow": speed < crate::disk::SLOW_MB_PER_S,
        "slow_below": crate::disk::SLOW_MB_PER_S,
    })))
}

#[derive(Deserialize)]
struct ExportQuery {
    /// The recordings of broadcasts too.
    #[serde(default)]
    recordings: bool,
}

/// Builds the archive and sends it as a download; the file on the server is gone as soon as the
/// download has it open.
async fn export(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(chosen): Query<ExportQuery>,
) -> ApiResult<Response> {
    let owner = require_owner(&app, &headers).await?;
    let data_dir = app.config.data_dir.clone();
    let id = crate::crypto::random_id()?;
    let copy = data_dir.join(format!("export-{id}.db"));
    let out = data_dir.join(format!("export-{id}.tar"));
    let site = app.config.origin();
    let contents = Contents {
        clips_dir: app.config.clips_dir.clone(),
        recordings: chosen.recordings,
    };
    let (copy_path, out_path) = (copy.clone(), out.clone());
    let built = tokio::task::spawn_blocking(move || {
        let result = moving::snapshot(&data_dir.join("syrnykcast.db"), &copy_path).and_then(|()| {
            moving::write_archive(&data_dir, &copy_path, &site, &contents, &out_path)
        });
        let _ = std::fs::remove_file(&copy_path);
        result
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    let manifest = match built {
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = tokio::fs::remove_file(&out).await;
            return Err(error.into());
        }
    };
    let file = tokio::fs::File::open(&out)
        .await
        .map_err(|_| ApiError::Internal)?;
    // The open file stays readable after its name is removed, so no copy of the keys lingers.
    tokio::fs::remove_file(&out)
        .await
        .map_err(|_| ApiError::Internal)?;
    app.audit(
        &owner.display_name,
        "site.exported",
        "",
        &manifest.total_bytes().to_string(),
    )
    .await?;
    download(
        file,
        &format!("syrnykcast-move-{}.tar", day_of(syrnyk_bridge::now_ms())),
    )
}

/// Sends an archive as a file to save.
pub(super) fn download(file: tokio::fs::File, name: &str) -> ApiResult<Response> {
    // `fuse` lets the server poll the finished stream again without a panic (found in a browser).
    let body = Body::from_stream(
        futures_util::stream::unfold(file, |mut file| async move {
            let mut buffer = vec![0_u8; 256 * 1024];
            match file.read(&mut buffer).await {
                Ok(0) => None,
                Ok(read) => {
                    buffer.truncate(read);
                    Some((Ok::<Bytes, std::io::Error>(Bytes::from(buffer)), file))
                }
                Err(error) => Some((Err(error), file)),
            }
        })
        .fuse(),
    );
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-tar"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{name}\""))
            .map_err(|_| ApiError::Internal)?,
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// The day of a moment as `2026-11-20`, for a file name.
pub(super) fn day_of(at: i64) -> String {
    let days = at.div_euclid(86_400_000);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Receives an archive from another computer, checks it byte for byte and leaves it for the next
/// start, when it takes the place of the data before anything opens the database.
async fn upload(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let data_dir = app.config.data_dir.clone();
    let free = crate::disk::free_bytes(&data_dir).unwrap_or(u64::MAX);
    let declared: u64 = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    // The archive is kept once as it arrives and unpacked once on the next start.
    let room = free.saturating_sub(SPARE_BYTES) / 2;
    if declared > room {
        return Err(MoveError::Space {
            need: declared
                .saturating_mul(2)
                .saturating_add(SPARE_BYTES)
                .div_ceil(1024 * 1024),
            free: free / (1024 * 1024),
        }
        .into());
    }
    let receiving = data_dir.join(RECEIVING);
    let mut file = tokio::fs::File::create(&receiving)
        .await
        .map_err(|_| ApiError::Internal)?;
    let mut stream = body.into_data_stream();
    let mut size = 0_u64;
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else {
            let _ = tokio::fs::remove_file(&receiving).await;
            return Err(ApiError::BadRequest(
                "Завантаження обірвалося. Спробуйте ще раз.".into(),
            ));
        };
        size += chunk.len() as u64;
        if size > room {
            let _ = tokio::fs::remove_file(&receiving).await;
            return Err(MoveError::Space {
                need: (size * 2 + SPARE_BYTES).div_ceil(1024 * 1024),
                free: free / (1024 * 1024),
            }
            .into());
        }
        if file.write_all(&chunk).await.is_err() {
            let _ = tokio::fs::remove_file(&receiving).await;
            return Err(ApiError::Internal);
        }
    }
    file.flush().await.map_err(|_| ApiError::Internal)?;
    file.sync_all().await.map_err(|_| ApiError::Internal)?;
    drop(file);
    let checked = receiving.clone();
    let verdict = tokio::task::spawn_blocking(move || moving::verify(&checked))
        .await
        .map_err(|_| ApiError::Internal)?;
    let manifest = match verdict {
        Ok(manifest) if manifest.schema > crate::db::schema_version() => {
            let _ = tokio::fs::remove_file(&receiving).await;
            return Err(MoveError::Newer {
                archive: manifest.schema,
                known: crate::db::schema_version(),
            }
            .into());
        }
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = tokio::fs::remove_file(&receiving).await;
            return Err(error.into());
        }
    };
    tokio::fs::rename(&receiving, data_dir.join(PENDING))
        .await
        .map_err(|_| ApiError::Internal)?;
    app.audit(
        &owner.display_name,
        "site.import_staged",
        &manifest.site,
        "",
    )
    .await?;
    Ok(Json(json!({
        "site": manifest.site,
        "files": manifest.files.len(),
        "bytes": manifest.total_bytes(),
    })))
}

/// Drops an archive waiting for the next start.
async fn cancel(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    match tokio::fs::remove_file(app.config.data_dir.join(PENDING)).await {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err(_) => Err(ApiError::NotFound),
    }
}
