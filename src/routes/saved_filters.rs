//! `/api/saved-filters`: filters kept under a name, groups that fill themselves.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, put},
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::{
        saved_filter::{CreateSavedFilter, SavedFilter, UpdateSavedFilter},
        SearchResponse,
    },
    services::{knowledge::internal, saved_filters as service},
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_saved_filters).post(create_saved_filter))
        .route(
            "/{id}",
            put(update_saved_filter).delete(delete_saved_filter),
        )
        .route("/{id}/documents", get(saved_filter_documents))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct PageQuery {
    /// Page size, 1 to 1000 (default 25)
    pub limit: Option<i64>,
    /// Number of documents to skip (default 0)
    pub offset: Option<i64>,
}

#[utoipa::path(get, path = "/api/saved-filters", tag = "saved filters", security(("bearer_auth" = [])),
    responses((status = 200, description = "The user's saved filters by name, each with how many documents match it now", body = Vec<SavedFilter>)))]
pub async fn list_saved_filters(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<Vec<SavedFilter>>, ApiError> {
    service::list(&state, &auth.user).await.map(Json)
}

#[utoipa::path(post, path = "/api/saved-filters", tag = "saved filters", security(("bearer_auth" = [])),
    request_body = CreateSavedFilter,
    responses((status = 201, description = "Filter saved", body = SavedFilter),
              (status = 400, description = "Invalid name or filter"),
              (status = 409, description = "A saved filter with this name already exists")))]
pub async fn create_saved_filter(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<CreateSavedFilter>,
) -> Result<(StatusCode, Json<SavedFilter>), ApiError> {
    let filter = service::create(&state, &auth.user, body).await?;
    Ok((StatusCode::CREATED, Json(filter)))
}

#[utoipa::path(put, path = "/api/saved-filters/{id}", tag = "saved filters", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Saved filter ID")), request_body = UpdateSavedFilter,
    responses((status = 200, description = "Filter renamed or changed", body = SavedFilter),
              (status = 400, description = "Invalid name or filter"),
              (status = 404, description = "Saved filter not found"),
              (status = 409, description = "A saved filter with this name already exists")))]
pub async fn update_saved_filter(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateSavedFilter>,
) -> Result<Json<SavedFilter>, ApiError> {
    service::update(&state, &auth.user, id, body)
        .await
        .map(Json)
}

#[utoipa::path(delete, path = "/api/saved-filters/{id}", tag = "saved filters", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Saved filter ID")),
    responses((status = 204, description = "Filter forgotten; its documents are untouched"),
              (status = 404, description = "Saved filter not found")))]
pub async fn delete_saved_filter(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let deleted = state.db.delete_saved_filter(auth.user.id, id).await;
    if deleted.map_err(|e| internal("delete the filter", e))? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NotFound)
    }
}

#[utoipa::path(get, path = "/api/saved-filters/{id}/documents", tag = "saved filters", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Saved filter ID"), PageQuery),
    responses((status = 200, description = "The documents that match now, in the filter's order", body = SearchResponse),
              (status = 400, description = "Invalid page"),
              (status = 404, description = "Saved filter not found")))]
pub async fn saved_filter_documents(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Query(page): Query<PageQuery>,
) -> Result<Json<SearchResponse>, ApiError> {
    let (limit, offset) = (page.limit.unwrap_or(25), page.offset.unwrap_or(0));
    let (_, found) = service::documents(&state, &auth.user, id, limit, offset).await?;
    Ok(Json(found))
}
