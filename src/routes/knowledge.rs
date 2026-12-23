//! `/api/knowledge`: document names, metadata, links and analysis, plus the AI providers that
//! do the analysing.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{delete, get, patch, post, put},
    Router,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    auth::{AdminUser, AuthUser},
    db::ai::NewProviderError,
    errors::ApiError,
    knowledge::{analysis, provider},
    models::knowledge::{
        AiProviderResponse, AiProviderTest, AnalysisStatus, CreateDocumentLink, DocumentKnowledge,
        QueuedAnalysis, SaveAiProvider, UpdateDocumentProfile,
    },
    services::knowledge::{apply_changes, bad_request, internal, link, load, queue_analysis},
    utils::{
        bounds::{check_text, clamp_page},
        outbound,
    },
    AppState,
};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/status", get(get_analysis_status))
        .route("/analyze", post(analyze_all))
        .route("/training-data", get(get_training_data))
        .route("/documents/{id}", get(get_document_knowledge))
        .route("/documents/{id}", patch(update_document_knowledge))
        .route("/documents/{id}/analyze", post(analyze_document))
        .route("/documents/{id}/links", post(create_document_link))
        .route("/links/{id}", delete(delete_document_link))
        .route("/providers", get(list_providers))
        .route("/providers", post(create_provider))
        .route("/providers/{id}", put(update_provider))
        .route("/providers/{id}", delete(delete_provider))
        .route("/providers/{id}/test", post(test_provider))
}

#[utoipa::path(get, path = "/api/knowledge/status", tag = "knowledge", security(("bearer_auth" = [])),
    responses((status = 200, description = "Active model and progress over the user's documents", body = AnalysisStatus)))]
pub async fn get_analysis_status(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<Json<AnalysisStatus>, ApiError> {
    let status = state.db.analysis_status(auth.user.id).await;
    status
        .map(Json)
        .map_err(|e| internal("read the analysis status", e))
}

#[utoipa::path(post, path = "/api/knowledge/analyze", tag = "knowledge", security(("bearer_auth" = [])),
    responses((status = 202, description = "Queued every document not analysed yet", body = QueuedAnalysis),
              (status = 409, description = "No AI provider is active")))]
pub async fn analyze_all(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
) -> Result<(StatusCode, Json<QueuedAnalysis>), ApiError> {
    let provider = state.db.active_ai_provider().await;
    if provider
        .map_err(|e| internal("load the AI provider", e))?
        .is_none()
    {
        return Err(ApiError::Conflict {
            message: "No AI provider is active".into(),
        });
    }
    let queued = state.db.enqueue_unanalyzed(auth.user.id).await;
    let queued = queued.map_err(|e| internal("queue the analysis", e))? as i64;
    Ok((StatusCode::ACCEPTED, Json(QueuedAnalysis { queued })))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct TrainingDataQuery {
    /// Examples per page, at most 200 (default 100)
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[utoipa::path(get, path = "/api/knowledge/training-data", tag = "knowledge", security(("bearer_auth" = [])),
    params(TrainingDataQuery),
    responses((status = 200, description = "The user's analysed documents: text, the model's answer and the corrected metadata, for fine-tuning a model", body = Vec<serde_json::Value>)))]
pub async fn get_training_data(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Query(query): Query<TrainingDataQuery>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    let (limit, offset) = clamp_page(query.limit, query.offset, 100, 200);
    let examples = state
        .db
        .training_examples(auth.user.id, limit, offset)
        .await;
    examples
        .map(Json)
        .map_err(|e| internal("export training data", e))
}

#[utoipa::path(get, path = "/api/knowledge/documents/{id}", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")),
    responses((status = 200, description = "Metadata, entities, links and groups", body = DocumentKnowledge),
              (status = 404, description = "Document not found")))]
pub async fn get_document_knowledge(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<DocumentKnowledge>, ApiError> {
    load(&state, id, auth.user.id).await.map(Json)
}

#[utoipa::path(patch, path = "/api/knowledge/documents/{id}", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")), request_body = UpdateDocumentProfile,
    responses((status = 200, description = "Document renamed or metadata changed", body = DocumentKnowledge),
              (status = 400, description = "Invalid value"), (status = 404, description = "Document not found")))]
pub async fn update_document_knowledge(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateDocumentProfile>,
) -> Result<Json<DocumentKnowledge>, ApiError> {
    apply_changes(&state, id, auth.user.id, body)
        .await
        .map(Json)
}

#[utoipa::path(post, path = "/api/knowledge/documents/{id}/analyze", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")),
    responses((status = 202, description = "Analysis queued"), (status = 404, description = "Document not found"),
              (status = 409, description = "No active provider, no text yet, or already running")))]
pub async fn analyze_document(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    queue_analysis(&state, id, auth.user.id).await?;
    Ok(StatusCode::ACCEPTED)
}

#[utoipa::path(post, path = "/api/knowledge/documents/{id}/links", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Document ID")), request_body = CreateDocumentLink,
    responses((status = 200, description = "Documents linked", body = DocumentKnowledge),
              (status = 400, description = "Invalid link"), (status = 404, description = "Document not found")))]
pub async fn create_document_link(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<CreateDocumentLink>,
) -> Result<Json<DocumentKnowledge>, ApiError> {
    link(
        &state,
        auth.user.id,
        id,
        body.target_id,
        body.reason.as_deref(),
    )
    .await?;
    load(&state, id, auth.user.id).await.map(Json)
}

#[utoipa::path(delete, path = "/api/knowledge/links/{id}", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Link ID")),
    responses((status = 204, description = "Link removed; analysis will not make it again"),
              (status = 404, description = "Link not found")))]
pub async fn delete_document_link(
    State(state): State<Arc<AppState>>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let removed = state.db.unlink_documents(auth.user.id, id).await;
    removed
        .map_err(|e| internal("remove the link", e))?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or(ApiError::NotFound)
}

#[utoipa::path(get, path = "/api/knowledge/providers", tag = "knowledge", security(("bearer_auth" = [])),
    responses((status = 200, description = "AI providers; API keys are never returned", body = Vec<AiProviderResponse>),
              (status = 403, description = "Admin access required")))]
pub async fn list_providers(
    State(state): State<Arc<AppState>>,
    _admin: AdminUser,
) -> Result<Json<Vec<AiProviderResponse>>, ApiError> {
    let providers = state.db.list_ai_providers().await;
    let providers = providers.map_err(|e| internal("list AI providers", e))?;
    Ok(Json(providers.into_iter().map(Into::into).collect()))
}

/// Trims and checks a provider's settings.
async fn checked(mut p: SaveAiProvider) -> Result<SaveAiProvider, ApiError> {
    p.name = p.name.trim().to_string();
    p.model = p.model.trim().to_string();
    p.api_key = p.api_key.map(|k| k.trim().to_string());
    p.base_url = p
        .base_url
        .map(|u| u.trim().trim_end_matches('/').to_string())
        .filter(|u| !u.is_empty());
    if p.name.is_empty() || !check_text(&p.name, 100) {
        return Err(bad_request(
            "The provider needs a name of at most 100 characters",
        ));
    }
    if p.model.is_empty() || !check_text(&p.model, 200) {
        return Err(bad_request("The provider needs a model"));
    }
    if !(1000..=400_000).contains(&p.max_input_chars.unwrap_or(12_000)) {
        return Err(bad_request(
            "max_input_chars must be between 1000 and 400000",
        ));
    }
    if !(1..=8).contains(&p.concurrency.unwrap_or(1)) {
        return Err(bad_request("concurrency must be between 1 and 8"));
    }
    if let Some(url) = &p.base_url {
        outbound::validate_outbound_url_for_config(url)
            .await
            .map_err(|e| bad_request(format!("base_url: {e}")))?;
    }
    Ok(p)
}

async fn save(
    state: &AppState,
    id: Option<Uuid>,
    body: SaveAiProvider,
) -> Result<Json<AiProviderResponse>, ApiError> {
    let provider = checked(body).await?;
    match state.db.save_ai_provider(id, &provider).await {
        Ok(Some(saved)) => Ok(Json(saved.into())),
        Ok(None) => Err(ApiError::NotFound),
        Err(NewProviderError::NameTaken) => Err(ApiError::Conflict {
            message: "A provider with this name already exists".into(),
        }),
        Err(NewProviderError::Other(e)) => Err(internal("save the AI provider", e)),
    }
}

#[utoipa::path(post, path = "/api/knowledge/providers", tag = "knowledge", security(("bearer_auth" = [])),
    request_body = SaveAiProvider,
    responses((status = 201, description = "Provider created", body = AiProviderResponse),
              (status = 400, description = "Invalid settings"), (status = 403, description = "Admin access required"),
              (status = 409, description = "The name is taken")))]
pub async fn create_provider(
    State(state): State<Arc<AppState>>,
    _admin: AdminUser,
    Json(body): Json<SaveAiProvider>,
) -> Result<(StatusCode, Json<AiProviderResponse>), ApiError> {
    Ok((StatusCode::CREATED, save(&state, None, body).await?))
}

#[utoipa::path(put, path = "/api/knowledge/providers/{id}", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Provider ID")), request_body = SaveAiProvider,
    responses((status = 200, description = "Settings replaced; an absent api_key keeps the stored one unless the address changed", body = AiProviderResponse),
              (status = 400, description = "Invalid settings"), (status = 403, description = "Admin access required"),
              (status = 404, description = "Provider not found")))]
pub async fn update_provider(
    State(state): State<Arc<AppState>>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
    Json(body): Json<SaveAiProvider>,
) -> Result<Json<AiProviderResponse>, ApiError> {
    save(&state, Some(id), body).await
}

#[utoipa::path(delete, path = "/api/knowledge/providers/{id}", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Provider ID")),
    responses((status = 204, description = "Provider deleted"), (status = 403, description = "Admin access required"),
              (status = 404, description = "Provider not found")))]
pub async fn delete_provider(
    State(state): State<Arc<AppState>>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let deleted = state.db.delete_ai_provider(id).await;
    deleted
        .map_err(|e| internal("delete the AI provider", e))?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or(ApiError::NotFound)
}

const SAMPLE: &str = "CÔNG TY ĐIỆN LỰC MẪU\nHÓA ĐƠN TIỀN ĐIỆN số TEST-0001\nNgày 15/03/2026\n\
     Khách hàng: Nguyễn Văn A\nTổng cộng: 1.250.000 đ";

#[utoipa::path(post, path = "/api/knowledge/providers/{id}/test", tag = "knowledge", security(("bearer_auth" = [])),
    params(("id" = Uuid, Path, description = "Provider ID")),
    responses((status = 200, description = "Outcome of analysing a short sample text", body = AiProviderTest),
              (status = 403, description = "Admin access required"), (status = 404, description = "Provider not found")))]
pub async fn test_provider(
    State(state): State<Arc<AppState>>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> Result<Json<AiProviderTest>, ApiError> {
    let found = state.db.get_ai_provider(id).await;
    let chosen = found
        .map_err(|e| internal("load the AI provider", e))?
        .ok_or(ApiError::NotFound)?;
    let answer = provider::ask(&chosen, &analysis::prompt("scan.pdf", SAMPLE, &[])).await;
    Ok(Json(match answer.and_then(|a| analysis::read_answer(&a)) {
        Ok(read) => AiProviderTest {
            ok: true,
            message: read.title.or(read.summary).unwrap_or_default(),
        },
        Err(e) => AiProviderTest {
            ok: false,
            message: e.to_string(),
        },
    }))
}
