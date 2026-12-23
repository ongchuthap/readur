//! `/api/groups`: nested groups of shortcuts to documents.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::{delete, get, post, put},
    Router,
};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::knowledge::{CreateGroup, DocumentGroup, GroupDocuments, UpdateGroup},
    services::knowledge::{bad_request, group_name, internal, saved_group},
    utils::bounds::MAX_BULK_IDS,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_groups))
        .route("/", post(create_group))
        .route("/{id}", put(update_group))
        .route("/{id}", delete(delete_group))
        .route("/{id}/documents", post(add_group_documents))
        .route(
            "/{id}/documents/{document_id}",
            delete(remove_group_document),
        )
}

#[utoipa::path(get, path = "/api/groups", tag = "groups", security(("bearer_auth" = [])),
    responses((status = 200, description = "Every group of the user, as a flat list", body = Vec<DocumentGroup>)))]
pub async fn list_groups(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<Vec<DocumentGroup>>, ApiError> {
    let groups = state.db.list_groups(auth.user.id).await;
    groups.map(Json).map_err(|e| internal("list groups", e))
}

#[utoipa::path(post, path = "/api/groups", tag = "groups", security(("bearer_auth" = [])),
    request_body = CreateGroup,
    responses((status = 201, description = "Group created", body = DocumentGroup),
              (status = 400, description = "Invalid name or parent"),
              (status = 409, description = "The parent already has a group with this name")))]
pub async fn create_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<CreateGroup>,
) -> Result<(StatusCode, Json<DocumentGroup>), ApiError> {
    let name = group_name(&body.name).map_err(bad_request)?;
    let outcome = state
        .db
        .create_group(auth.user.id, &name, body.parent_id)
        .await
        .map_err(|e| internal("create the group", e))?;
    Ok((StatusCode::CREATED, Json(saved_group(outcome)?)))
}

#[utoipa::path(put, path = "/api/groups/{id}", tag = "groups", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Group ID")), request_body = UpdateGroup,
    responses((status = 200, description = "Group renamed or moved", body = DocumentGroup),
              (status = 400, description = "Invalid name or parent"),
              (status = 404, description = "Group not found"),
              (status = 409, description = "The parent already has a group with this name")))]
pub async fn update_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateGroup>,
) -> Result<Json<DocumentGroup>, ApiError> {
    let name = body
        .name
        .as_deref()
        .map(group_name)
        .transpose()
        .map_err(bad_request)?;
    let outcome = state
        .db
        .update_group(auth.user.id, id, name.as_deref(), body.parent_id)
        .await
        .map_err(|e| internal("update the group", e))?;
    saved_group(outcome).map(Json)
}

#[utoipa::path(delete, path = "/api/groups/{id}", tag = "groups", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Group ID")),
    responses((status = 204, description = "Group and nested groups deleted; their documents are kept"),
              (status = 404, description = "Group not found")))]
pub async fn delete_group(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let deleted = state.db.delete_group(auth.user.id, id).await;
    match deleted.map_err(|e| internal("delete the group", e))? {
        true => Ok(StatusCode::NO_CONTENT),
        false => Err(ApiError::NotFound),
    }
}

#[utoipa::path(post, path = "/api/groups/{id}/documents", tag = "groups", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Group ID")), request_body = GroupDocuments,
    responses((status = 204, description = "Shortcuts added; ids that are not the user's documents are skipped"),
              (status = 400, description = "Too many documents"),
              (status = 404, description = "Group not found")))]
pub async fn add_group_documents(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<GroupDocuments>,
) -> Result<StatusCode, ApiError> {
    if body.document_ids.len() > MAX_BULK_IDS {
        return Err(bad_request(format!(
            "At most {MAX_BULK_IDS} documents at a time"
        )));
    }
    let added = state
        .db
        .add_documents_to_group(auth.user.id, id, &body.document_ids)
        .await
        .map_err(|e| internal("add documents to the group", e))?;
    added
        .map(|_| StatusCode::NO_CONTENT)
        .ok_or(ApiError::NotFound)
}

#[utoipa::path(delete, path = "/api/groups/{id}/documents/{document_id}", tag = "groups", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Group ID"), ("document_id" = Uuid, Path, description = "Document ID")),
    responses((status = 204, description = "Shortcut removed; the document is kept"),
              (status = 404, description = "The group has no such document")))]
pub async fn remove_group_document(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path((id, document_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let removed = state
        .db
        .remove_document_from_group(auth.user.id, id, document_id)
        .await
        .map_err(|e| internal("remove the document from the group", e))?;
    removed
        .then_some(StatusCode::NO_CONTENT)
        .ok_or(ApiError::NotFound)
}
