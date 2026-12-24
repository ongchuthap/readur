//! `/api/trash`: deleted documents, which can be restored for a while.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{delete, get, post},
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::trash::{PurgeResult, RestoreResult, RestoredDocument, Trash, TrashSelection},
    services::trash as service,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_trash).delete(empty_trash))
        .route("/restore", post(restore_documents))
        .route("/purge", post(purge_documents))
        .route("/{id}", delete(purge_document))
        .route("/{id}/restore", post(restore_document))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct TrashQuery {
    /// Page size, 1 to 1000 (default 50)
    pub limit: Option<i64>,
    /// Number of documents to skip (default 0)
    pub offset: Option<i64>,
    /// Admins only: everyone's trash
    #[serde(default)]
    pub all_users: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct EmptyTrashQuery {
    /// Admins only: everyone's trash
    #[serde(default)]
    pub all_users: bool,
}

#[utoipa::path(get, path = "/api/trash", tag = "trash", security(("bearer_auth" = [])),
    params(TrashQuery),
    responses((status = 200, description = "Deleted documents that can be restored, last deleted first", body = Trash)))]
pub async fn list_trash(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<TrashQuery>,
) -> Result<Json<Trash>, ApiError> {
    let (limit, offset) = (query.limit.unwrap_or(50), query.offset.unwrap_or(0));
    let trash = service::list(&state, &auth.user, query.all_users, limit, offset).await?;
    Ok(Json(trash))
}

#[utoipa::path(post, path = "/api/trash/{id}/restore", tag = "trash", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "The document is back as it was", body = RestoredDocument),
              (status = 404, description = "Not in the trash"),
              (status = 409, description = "The same file is in the library; the message names it")))]
pub async fn restore_document(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<RestoredDocument>, ApiError> {
    service::restore(&state, &auth.user, id).await.map(Json)
}

#[utoipa::path(post, path = "/api/trash/restore", tag = "trash", security(("bearer_auth" = [])),
    request_body = TrashSelection,
    responses((status = 200, description = "What came back, and what did not and why", body = RestoreResult),
              (status = 400, description = "No documents named, or more than 1000")))]
pub async fn restore_documents(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(selection): Json<TrashSelection>,
) -> Result<Json<RestoreResult>, ApiError> {
    let result = service::restore_many(&state, &auth.user, &selection.ids).await?;
    Ok(Json(result))
}

#[utoipa::path(delete, path = "/api/trash/{id}", tag = "trash", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")),
    responses((status = 204, description = "Deleted for good, files included"),
              (status = 404, description = "Not in the trash")))]
pub async fn purge_document(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    match service::purge(&state, &auth.user, &[id]).await? {
        0 => Err(ApiError::NotFound),
        _ => Ok(StatusCode::NO_CONTENT),
    }
}

#[utoipa::path(post, path = "/api/trash/purge", tag = "trash", security(("bearer_auth" = [])),
    request_body = TrashSelection,
    responses((status = 200, description = "Deleted for good, files included", body = PurgeResult),
              (status = 400, description = "No documents named, or more than 1000")))]
pub async fn purge_documents(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(selection): Json<TrashSelection>,
) -> Result<Json<PurgeResult>, ApiError> {
    let purged = service::purge(&state, &auth.user, &selection.ids).await?;
    Ok(Json(PurgeResult { purged }))
}

#[utoipa::path(delete, path = "/api/trash", tag = "trash", security(("bearer_auth" = [])),
    params(EmptyTrashQuery),
    responses((status = 200, description = "Everything in the trash deleted for good, files included", body = PurgeResult)))]
pub async fn empty_trash(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<EmptyTrashQuery>,
) -> Result<Json<PurgeResult>, ApiError> {
    let purged = service::empty(&state, &auth.user, query.all_users).await?;
    Ok(Json(PurgeResult { purged }))
}
