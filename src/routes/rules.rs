//! `/api/rules`: what is done by itself to documents that match a filter.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::{get, post, put},
    Router,
};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::rule::{CreateRule, PreviewRule, Rule, RulePreview, UpdateRule},
    services::{knowledge::internal, rules as service},
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_rules).post(create_rule))
        .route("/preview", post(preview_rule))
        .route("/{id}", put(update_rule).delete(delete_rule))
        .route("/{id}/run", post(run_rule))
}

#[utoipa::path(get, path = "/api/rules", tag = "rules", security(("bearer_auth" = [])),
    responses((status = 200, description = "The user's rules in the order they are applied, each with how many documents it was applied to", body = Vec<Rule>)))]
pub async fn list_rules(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<Vec<Rule>>, ApiError> {
    let rules = state.db.list_rules(auth.user.id).await;
    rules.map(Json).map_err(|e| internal("list the rules", e))
}

#[utoipa::path(post, path = "/api/rules", tag = "rules", security(("bearer_auth" = [])),
    request_body = CreateRule,
    responses((status = 201, description = "Rule saved; it is applied in the background", body = Rule),
              (status = 400, description = "Invalid name, filter or actions"),
              (status = 409, description = "A rule with this name already exists")))]
pub async fn create_rule(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<CreateRule>,
) -> Result<(StatusCode, Json<Rule>), ApiError> {
    let rule = service::create(&state, &auth.user, body).await?;
    Ok((StatusCode::CREATED, Json(rule)))
}

#[utoipa::path(post, path = "/api/rules/preview", tag = "rules", security(("bearer_auth" = [])),
    request_body = PreviewRule,
    responses((status = 200, description = "What a rule would find now and the names it would give; nothing is changed", body = RulePreview),
              (status = 400, description = "Invalid filter or name template")))]
pub async fn preview_rule(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<PreviewRule>,
) -> Result<Json<RulePreview>, ApiError> {
    service::preview(&state, &auth.user, body).await.map(Json)
}

#[utoipa::path(put, path = "/api/rules/{id}", tag = "rules", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Rule ID")), request_body = UpdateRule,
    responses((status = 200, description = "Rule changed; documents it was applied to are not gone through again", body = Rule),
              (status = 400, description = "Invalid name, filter or actions"),
              (status = 404, description = "Rule not found"),
              (status = 409, description = "A rule with this name already exists")))]
pub async fn update_rule(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateRule>,
) -> Result<Json<Rule>, ApiError> {
    service::update(&state, &auth.user, id, body)
        .await
        .map(Json)
}

#[utoipa::path(delete, path = "/api/rules/{id}", tag = "rules", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Rule ID")),
    responses((status = 204, description = "Rule forgotten; what it did stays"),
              (status = 404, description = "Rule not found")))]
pub async fn delete_rule(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let deleted = state.db.delete_rule(auth.user.id, id).await;
    if deleted.map_err(|e| internal("delete the rule", e))? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NotFound)
    }
}

#[utoipa::path(post, path = "/api/rules/{id}/run", tag = "rules", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Rule ID")),
    responses((status = 202, description = "The rule is going through every document that matches now, in the background", body = Rule),
              (status = 404, description = "Rule not found")))]
pub async fn run_rule(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<Rule>), ApiError> {
    let rule = service::run_again(&state, &auth.user, id).await?;
    Ok((StatusCode::ACCEPTED, Json(rule)))
}
