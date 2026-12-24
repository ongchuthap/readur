//! `/api/library`: whether every stored file is there and undamaged.

use std::sync::Arc;

use axum::{
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    auth::{AdminUser, AuthUser},
    errors::ApiError,
    models::library_check::{
        CheckRun, FindingKind, LibraryCheck, LibraryFindings, RemoveLeftOver, RemovedLeftOver,
        StartLibraryCheck,
    },
    services::{knowledge::bad_request, library_check as service},
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/check",
            get(get_library_check)
                .post(start_library_check)
                .delete(stop_library_check),
        )
        .route("/findings", get(list_findings))
        .route("/findings/{id}/file", post(replace_file))
        .route("/findings/{id}/accept", post(accept_file))
        .route("/left-over/remove", post(remove_left_over))
}

#[utoipa::path(get, path = "/api/library/check", tag = "library", security(("bearer_auth" = [])),
    responses((status = 200, description = "The last check and how much is wrong now, of the caller's documents or, for an admin, everyone's", body = LibraryCheck)))]
pub async fn get_library_check(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<LibraryCheck>, ApiError> {
    service::status(&state, &auth.user).await.map(Json)
}

#[utoipa::path(post, path = "/api/library/check", tag = "library", security(("bearer_auth" = [])),
    request_body(content = StartLibraryCheck, description = "Optional"),
    responses((status = 202, description = "The check runs in the background", body = CheckRun),
              (status = 403, description = "Admins only"),
              (status = 409, description = "A check is running already")))]
pub async fn start_library_check(
    _admin: AdminUser,
    State(state): State<Arc<AppState>>,
    body: Option<Json<StartLibraryCheck>>,
) -> Result<(StatusCode, Json<CheckRun>), ApiError> {
    let read_everything = body.is_some_and(|Json(body)| body.read_everything);
    let run = service::start(&state, read_everything).await?;
    Ok((StatusCode::ACCEPTED, Json(run)))
}

#[utoipa::path(delete, path = "/api/library/check", tag = "library", security(("bearer_auth" = [])),
    responses((status = 202, description = "The check stops within a second or two; what it found so far stays"),
              (status = 403, description = "Admins only"),
              (status = 404, description = "No check is running")))]
pub async fn stop_library_check(
    _admin: AdminUser,
    State(state): State<Arc<AppState>>,
) -> Result<StatusCode, ApiError> {
    service::stop(&state).await?;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct FindingsQuery {
    /// Only findings of this kind: missing, damaged or left_over
    #[param(value_type = Option<String>)]
    pub kind: Option<FindingKind>,
    /// Page size, 1 to 1000 (default 50)
    pub limit: Option<i64>,
    /// Number of findings to skip (default 0)
    pub offset: Option<i64>,
}

#[utoipa::path(get, path = "/api/library/findings", tag = "library", security(("bearer_auth" = [])),
    params(FindingsQuery),
    responses((status = 200, description = "What is wrong now: missing files first, then damaged ones, then files left over (admins only)", body = LibraryFindings)))]
pub async fn list_findings(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<FindingsQuery>,
) -> Result<Json<LibraryFindings>, ApiError> {
    let (limit, offset) = (query.limit.unwrap_or(50), query.offset.unwrap_or(0));
    let found = service::findings(&state, &auth.user, query.kind, limit, offset).await?;
    Ok(Json(found))
}

#[utoipa::path(post, path = "/api/library/findings/{id}/file", tag = "library", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Finding ID")),
    request_body(content = String, description = "The same file again, in the multipart field `file`", content_type = "multipart/form-data"),
    responses((status = 204, description = "The file is back in place"),
              (status = 400, description = "Another file: its content differs from what was received"),
              (status = 404, description = "No such finding about a document")))]
pub async fn replace_file(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    mut form: Multipart,
) -> Result<StatusCode, ApiError> {
    let unreadable = |_| bad_request("The file could not be read, or it is too large");
    while let Some(field) = form.next_field().await.map_err(unreadable)? {
        if field.name() == Some("file") {
            let data = field.bytes().await.map_err(unreadable)?;
            service::replace(&state, &auth.user, id, data.to_vec()).await?;
            return Ok(StatusCode::NO_CONTENT);
        }
    }
    Err(bad_request("Send the file in the field `file`"))
}

#[utoipa::path(post, path = "/api/library/findings/{id}/accept", tag = "library", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Finding ID")),
    responses((status = 204, description = "The file counts as undamaged as it is now"),
              (status = 400, description = "The file is missing or was not found damaged"),
              (status = 404, description = "No such finding about a document")))]
pub async fn accept_file(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    service::accept(&state, &auth.user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/library/left-over/remove", tag = "library", security(("bearer_auth" = [])),
    request_body = RemoveLeftOver,
    responses((status = 200, description = "How many were deleted, and how many kept because they are not left over any more", body = RemovedLeftOver),
              (status = 400, description = "No files named, or more than 1000"),
              (status = 403, description = "Admins only")))]
pub async fn remove_left_over(
    _admin: AdminUser,
    State(state): State<Arc<AppState>>,
    Json(body): Json<RemoveLeftOver>,
) -> Result<Json<RemovedLeftOver>, ApiError> {
    service::remove_left_over(&state, &body.ids).await.map(Json)
}
