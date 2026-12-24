//! `/api/labels/learning` and the labels suggested for a document: the model that learns which
//! labels the user gives.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::{delete, get, post},
    Router,
};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    errors::ApiError,
    models::label_learning::{LabelLearning, LabelSuggestions, SetLabelMode},
    services::label_learning as service,
    AppState,
};

/// Part of the router of `/api/labels`.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/learning", get(get_label_learning).put(set_label_learning))
        .route("/learning/train", post(learn_labels_again))
        .route(
            "/documents/{document_id}/suggestions",
            get(get_label_suggestions),
        )
        .route(
            "/documents/{document_id}/suggestions/{label_id}",
            delete(refuse_label_suggestion),
        )
}

#[utoipa::path(get, path = "/api/labels/learning", tag = "labels", security(("bearer_auth" = [])),
    responses((status = 200, description = "What was learned from the user's labels, and how sure it is of each", body = LabelLearning)))]
pub async fn get_label_learning(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<LabelLearning>, ApiError> {
    service::status(&state, auth.user.id).await.map(Json)
}

#[utoipa::path(put, path = "/api/labels/learning", tag = "labels", security(("bearer_auth" = [])),
    request_body = SetLabelMode,
    responses((status = 200, description = "Suggestions switched off or on, or labels given without asking", body = LabelLearning)))]
pub async fn set_label_learning(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Json(body): Json<SetLabelMode>,
) -> Result<Json<LabelLearning>, ApiError> {
    service::set_mode(&state, auth.user.id, body.mode)
        .await
        .map(Json)
}

#[utoipa::path(post, path = "/api/labels/learning/train", tag = "labels", security(("bearer_auth" = [])),
    responses((status = 202, description = "It learns again in the background", body = LabelLearning),
              (status = 409, description = "Suggestions are switched off")))]
pub async fn learn_labels_again(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<(StatusCode, Json<LabelLearning>), ApiError> {
    let status = service::learn_again(&state, auth.user.id).await?;
    Ok((StatusCode::ACCEPTED, Json(status)))
}

#[utoipa::path(get, path = "/api/labels/documents/{document_id}/suggestions", tag = "labels", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "Labels the user would probably give the document, and those a machine gave it that nobody confirmed. To accept one, add it to the document", body = LabelSuggestions),
              (status = 404, description = "Document not found")))]
pub async fn get_label_suggestions(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(document_id): Path<Uuid>,
) -> Result<Json<LabelSuggestions>, ApiError> {
    service::suggestions(&state, auth.user.id, document_id)
        .await
        .map(Json)
}

#[utoipa::path(delete, path = "/api/labels/documents/{document_id}/suggestions/{label_id}", tag = "labels", security(("bearer_auth" = [])),
    params(("document_id" = Uuid, Path, description = "Document ID"), ("label_id" = Uuid, Path, description = "Label ID")),
    responses((status = 204, description = "Refused: the label is off the document and never suggested for it again"),
              (status = 404, description = "Document or label not found")))]
pub async fn refuse_label_suggestion(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path((document_id, label_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    service::refuse(&state, auth.user.id, document_id, label_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
