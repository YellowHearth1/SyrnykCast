//! Getting into the chat: what a viewer has to pass, their answers, the moderators' queue and
//! the owner's «ask everyone again» (requirements В-611…В-616).

use super::admin::store_settings;
use super::{
    ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_permission, require_viewer,
};
use crate::app::App;
use crate::chat_admission::{self, Decision, Submission, SubmitError};
use crate::moderation::{self, Target};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::chat_admission::{self as rules, AdmissionMode};
use syrnyk_core::roles::Permission;

/// Submissions one address may send per minute; a test with no pause can still not be guessed
/// by a script.
const SUBMISSIONS_PER_MINUTE: usize = 6;
const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/chat/admission", get(what_to_pass).post(submit))
        .route("/api/v1/mod/admission", get(queue))
        .route("/api/v1/mod/admission/{person_id}", post(decide))
        .route(
            "/api/v1/admin/chat-admission/reset",
            post(ask_everyone_again),
        )
}

/// Everything the viewer's window needs: the way, where they stand, and the questions or rule
/// points. The test's right answers never leave the server.
async fn what_to_pass(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let gate = chat_admission::gate(&app, &viewer).await?;
    let site = app.site();
    let admission = &site.chat_admission;
    let questions = match admission.mode {
        AdmissionMode::Form => rules::shown_form(&admission.form),
        AdmissionMode::Quiz => rules::shown_quiz(&admission.quiz),
        AdmissionMode::Rules | AdmissionMode::RulePoints => Vec::new(),
    };
    let points = match admission.mode {
        AdmissionMode::RulePoints => rules::rule_points(&site.chat_rules),
        _ => Vec::new(),
    };
    Ok(Json(json!({
        "mode": admission.mode,
        "gate": gate,
        "version": chat_admission::content_version(&site),
        "rules": site.chat_rules,
        "rules_version": site.rules_version(),
        "points": points,
        "questions": questions,
        "allowed_mistakes": admission.allowed_mistakes,
        "on_quiz_failure": admission.on_quiz_failure,
        "retry_minutes": admission.retry_minutes,
    })))
}

async fn submit(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Submission>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "chat_admission",
        client_ip(&app, &headers, peer.0),
        SUBMISSIONS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    match chat_admission::submit(&app, &viewer, body).await {
        Ok(done) => Ok(Json(serde_json::to_value(done)?)),
        Err(SubmitError::Internal(error)) => Err(error.into()),
        Err(refusal) => Err(ApiError::BadRequest(refusal.to_string())),
    }
}

#[derive(Deserialize)]
struct QueueQuery {
    #[serde(default)]
    all: bool,
}

async fn queue(
    State(app): State<Arc<App>>,
    Query(query): Query<QueueQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let items = chat_admission::list(&app, query.all).await?;
    let open = chat_admission::open_count(&app).await?;
    Ok(Json(json!({ "open": open, "items": items })))
}

#[derive(Deserialize)]
struct DecisionBody {
    decision: Decision,
}

async fn decide(
    State(app): State<Arc<App>>,
    Path(person_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<DecisionBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    // Keeping someone out works like a ban: never against oneself, the owner or a fellow moderator.
    let target = Target::Person {
        id: person_id.clone(),
    };
    if body.decision == Decision::Refuse && !moderation::may_target(&app, &actor, &target).await? {
        return Err(ApiError::BadRequest(
            "Цій особі не можна відмовити в допуску.".into(),
        ));
    }
    if !chat_admission::decide(&app, &actor.display_name, person_id, body.decision).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

/// The owner's «Попросити всіх пройти знову»: everyone who was let in passes the current way
/// once more. People who were kept out stay out.
async fn ask_everyone_again(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let mut settings = (*app.site()).clone();
    settings.chat_admission.epoch = settings.chat_admission.epoch.wrapping_add(1).max(1);
    app.save_setting("site", &settings).await?;
    let epoch = settings.chat_admission.epoch;
    store_settings(&app, settings);
    app.audit(
        &owner.display_name,
        "chat_admission_reset",
        "site",
        &epoch.to_string(),
    )
    .await?;
    Ok(Json(json!({ "epoch": epoch })))
}
