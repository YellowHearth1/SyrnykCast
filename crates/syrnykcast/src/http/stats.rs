//! Statistics for the streamer and ratings for viewers (В-537, В-538).

use super::{ApiResult, require_owner, require_viewer};
use crate::app::App;
use crate::stats::{self, Period};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/stats", get(channel))
        .route("/api/v1/admin/stats/streams.csv", get(streams_csv))
        .route("/api/v1/admin/ratings", put(show_ratings))
        .route("/api/v1/ratings", get(ratings))
        .route("/api/v1/me/ratings", get(my_choice).put(hide_me))
}

#[derive(Deserialize)]
struct PeriodQuery {
    #[serde(default)]
    period: String,
}

/// Streams, chat, rewards, gifts and follows for the period; the owner only.
async fn channel(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let mut answer =
        serde_json::to_value(stats::channel(&app, Period::parse(&query.period)).await?)?;
    answer["ratings_shown"] = json!(stats::shown(&app).await?);
    Ok(Json(answer))
}

/// The period's streams as a CSV file (В-57); the owner only.
async fn streams_csv(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<axum::response::Response> {
    use axum::response::IntoResponse;
    require_owner(&app, &headers).await?;
    let csv = stats::streams_csv(&app, Period::parse(&query.period)).await?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"syrnykcast-streams.csv\"",
            ),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}

#[derive(Deserialize)]
struct Shown {
    shown: bool,
}

async fn show_ratings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Shown>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    stats::show(&app, body.shown).await?;
    app.audit(
        &owner.display_name,
        "ratings_shown",
        if body.shown { "on" } else { "off" },
        "",
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

/// The ratings for everybody; open, like the rest of the channel page.
async fn ratings(
    State(app): State<Arc<App>>,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(
        stats::ratings(&app, Period::parse(&query.period)).await?,
    )?))
}

async fn my_choice(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    Ok(Json(
        json!({ "hidden": stats::person_hidden(&app, viewer.id).await? }),
    ))
}

#[derive(Deserialize)]
struct Hidden {
    hidden: bool,
}

/// A viewer's own choice to stay out of the ratings.
async fn hide_me(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Hidden>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    stats::hide_person(&app, viewer.id, body.hidden).await?;
    Ok(Json(json!({ "ok": true })))
}
