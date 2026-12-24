//! Documents like another, and papers that may be stored twice: part of `/api/documents`.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::get,
    Router,
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::likeness::{DecideNearDuplicate, NearDuplicates, SimilarDocuments},
    services::likeness as service,
    utils::bounds::clamp_page,
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/{id}/similar", get(get_similar_documents))
        .route(
            "/duplicates/near",
            get(list_near_duplicates).put(decide_near_duplicate),
        )
}

#[utoipa::path(get, path = "/api/documents/{id}/similar", tag = "documents", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "The ten documents most like it, and those that may be the same paper", body = SimilarDocuments),
              (status = 404, description = "Document not found, or not yours")))]
pub async fn get_similar_documents(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<SimilarDocuments>, ApiError> {
    service::similar(&state, auth.user.id, id, service::MOST_SIMILAR)
        .await
        .map(Json)
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct NearDuplicatesQuery {
    /// Pairs per page, at most 100 (default 25)
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[utoipa::path(get, path = "/api/documents/duplicates/near", tag = "documents", security(("bearer_auth" = [])),
    params(NearDuplicatesQuery),
    responses((status = 200, description = "Pairs of documents that may be one paper read twice and that the user has not decided on", body = NearDuplicates)))]
pub async fn list_near_duplicates(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<NearDuplicatesQuery>,
) -> Result<Json<NearDuplicates>, ApiError> {
    let (limit, offset) = clamp_page(query.limit, query.offset, 25, 100);
    service::near_duplicates(&state, auth.user.id, limit, offset)
        .await
        .map(Json)
}

#[utoipa::path(put, path = "/api/documents/duplicates/near", tag = "documents", security(("bearer_auth" = [])),
    request_body = DecideNearDuplicate,
    responses((status = 204, description = "Remembered: the pair is not asked about again. Nothing is deleted"),
              (status = 400, description = "The two are one document"),
              (status = 404, description = "No such pair of yours")))]
pub async fn decide_near_duplicate(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<DecideNearDuplicate>,
) -> Result<StatusCode, ApiError> {
    let DecideNearDuplicate {
        first_id,
        second_id,
        decision,
    } = body;
    service::decide(&state, auth.user.id, first_id, second_id, decision).await?;
    Ok(StatusCode::NO_CONTENT)
}
