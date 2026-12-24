use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
};
use std::sync::Arc;
use tracing::{error, info};

use serde::Deserialize;

use super::types::{
    BulkDeleteRequest, BulkDeleteResponse, DeleteLowConfidenceRequest, FailedOcrCleanupRequest,
};
use crate::{auth::AuthUser, models::UserRole, services::trash, AppState};

#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct CleanupScopeQuery {
    /// Admins only: apply the cleanup to every user's documents.
    #[serde(default)]
    pub all_users: bool,
}

/// Cleanup endpoints act on the caller's own documents. Admins may opt in to
/// every user's documents with `?all_users=true`.
fn cleanup_scope_role(auth_user: &AuthUser, scope: &CleanupScopeQuery) -> UserRole {
    if scope.all_users && auth_user.user.role == UserRole::Admin {
        UserRole::Admin
    } else {
        UserRole::User
    }
}

/// Bulk delete multiple documents
#[utoipa::path(
    post,
    path = "/api/documents/bulk/delete",
    tag = "documents",
    security(
        ("bearer_auth" = [])
    ),
    request_body = BulkDeleteRequest,
    responses(
        (status = 200, description = "Bulk delete results", body = BulkDeleteResponse),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn bulk_delete_documents(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Json(request): Json<BulkDeleteRequest>,
) -> Result<Json<BulkDeleteResponse>, StatusCode> {
    if request.document_ids.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    if request.document_ids.len() > 1000 {
        return Err(StatusCode::BAD_REQUEST);
    }

    info!("Bulk deleting {} documents", request.document_ids.len());

    let deletion = trash::delete(
        &state,
        auth_user.user.id,
        auth_user.user.role,
        &request.document_ids,
        crate::db::ignored_files::REASON_DELETED_BY_USER,
    )
    .await
    .map_err(|e| {
        error!("Database error during bulk delete: {}", e);
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let response = BulkDeleteResponse {
        deleted_count: deletion.deleted.len() as i64,
        // IDs the caller has no document for are passed over without a word.
        failed_count: 0,
        in_trash: deletion.in_trash,
        deleted_documents: deletion.deleted,
        failed_documents: Vec::new(),
        total_files_deleted: deletion.files.deleted,
        total_files_failed: deletion.files.failed,
    };

    info!(
        "Bulk delete completed: {} deleted, {} failed",
        response.deleted_count, response.failed_count
    );

    Ok(Json(response))
}

/// Delete documents with low OCR confidence; photos are never among them
#[utoipa::path(
    delete,
    path = "/api/documents/cleanup/low/confidence",
    tag = "documents",
    security(
        ("bearer_auth" = [])
    ),
    params(CleanupScopeQuery),
    request_body = DeleteLowConfidenceRequest,
    responses(
        (status = 200, description = "Low confidence delete results", body = BulkDeleteResponse),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn delete_low_confidence_documents(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Query(scope): Query<CleanupScopeQuery>,
    Json(request): Json<DeleteLowConfidenceRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let scope_role = cleanup_scope_role(&auth_user, &scope);
    if request.max_confidence < 0.0 || request.max_confidence > 100.0 {
        return Err(StatusCode::BAD_REQUEST);
    }

    let preview_only = request.preview_only.unwrap_or(false);

    info!(
        "Finding documents with OCR confidence <= {}",
        request.max_confidence
    );

    // Find documents with low confidence
    let low_confidence_docs = state
        .db
        .find_documents_by_confidence_threshold(
            auth_user.user.id,
            scope_role,
            request.max_confidence,
            1000, // Limit to prevent excessive operations
            0,
        )
        .await
        .map_err(|e| {
            error!("Database error finding low confidence documents: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    if preview_only {
        let preview_docs: Vec<_> = low_confidence_docs
            .iter()
            .take(10) // Show max 10 in preview
            .map(|doc| {
                serde_json::json!({
                    "id": doc.id.to_string(),
                    "filename": doc.original_filename,
                    "ocr_confidence": doc.ocr_confidence,
                    "created_at": doc.created_at
                })
            })
            .collect();

        return Ok(Json(serde_json::json!({
            "preview": true,
            "total_found": low_confidence_docs.len(),
            "matched_count": low_confidence_docs.len(),
            "document_ids": low_confidence_docs.iter().map(|d| d.id.to_string()).collect::<Vec<_>>(),
            "documents": preview_docs,
            "message": format!("Found {} documents with OCR confidence <= {}",
                low_confidence_docs.len(), request.max_confidence)
        })));
    }

    // Perform actual deletion
    let document_ids: Vec<uuid::Uuid> = low_confidence_docs.iter().map(|d| d.id).collect();

    if document_ids.is_empty() {
        return Ok(Json(serde_json::json!({
            "deleted_count": 0,
            "failed_count": 0,
            "message": "No documents found with the specified confidence threshold"
        })));
    }

    let deletion = trash::delete(
        &state,
        auth_user.user.id,
        scope_role,
        &document_ids,
        crate::db::ignored_files::REASON_LOW_CONFIDENCE_CLEANUP,
    )
    .await
    .map_err(|e| {
        error!("Database error during low confidence bulk delete: {}", e);
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    info!(
        "Low confidence delete completed: {} deleted, {} failed",
        deletion.deleted.len(),
        deletion.failed.len()
    );

    Ok(Json(serde_json::json!({
        "deleted_count": deletion.deleted.len(),
        "failed_count": deletion.failed.len(),
        "in_trash": deletion.in_trash,
        "files_deleted": deletion.files.deleted,
        "files_failed": deletion.files.failed,
        "deleted_documents": deletion.deleted,
        "failed_documents": deletion.failed,
        "message": format!("Deleted {} documents with OCR confidence <= {}",
            deletion.deleted.len(), request.max_confidence)
    })))
}

/// Preview of a failed-OCR cleanup. Same layout as the low-confidence preview
/// (`ocr_confidence` is swapped for `file_size` and `ocr_status`); the intake
/// cleanup panels read `matched_count` and `document_ids`.
fn failed_ocr_preview(docs: &[crate::models::Document]) -> serde_json::Value {
    let preview_docs: Vec<_> = docs
        .iter()
        .take(10) // Show max 10 in preview
        .map(|doc| {
            serde_json::json!({
                "id": doc.id.to_string(),
                "filename": doc.original_filename,
                "file_size": doc.file_size,
                "ocr_status": doc.ocr_status,
                "created_at": doc.created_at
            })
        })
        .collect();

    serde_json::json!({
        "preview": true,
        "total_found": docs.len(),
        "matched_count": docs.len(),
        "document_ids": docs.iter().map(|d| d.id.to_string()).collect::<Vec<_>>(),
        "documents": preview_docs,
        "message": format!("Found {} documents with failed OCR", docs.len())
    })
}

/// Delete documents with failed OCR; photos are never among them
#[utoipa::path(
    delete,
    path = "/api/documents/cleanup/failed/ocr",
    tag = "documents",
    security(
        ("bearer_auth" = [])
    ),
    params(CleanupScopeQuery),
    request_body(content = FailedOcrCleanupRequest, description = "Optional; omit to delete"),
    responses(
        (status = 200, description = "Failed OCR delete results, or the preview when `preview_only` is true"),
        (status = 400, description = "Body is not valid JSON"),
        (status = 401, description = "Unauthorized"),
        (status = 422, description = "Body has a field other than `preview_only`"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn delete_failed_ocr_documents(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Query(scope): Query<CleanupScopeQuery>,
    request: Option<Json<FailedOcrCleanupRequest>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let scope_role = cleanup_scope_role(&auth_user, &scope);
    let preview_only = request.and_then(|Json(r)| r.preview_only).unwrap_or(false);
    info!("Finding documents with failed OCR");

    // Find documents with failed OCR
    let failed_ocr_docs = state
        .db
        .find_failed_ocr_documents(
            auth_user.user.id,
            scope_role,
            1000, // Limit to prevent excessive operations
            0,
        )
        .await
        .map_err(|e| {
            error!("Database error finding failed OCR documents: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    if preview_only {
        return Ok(Json(failed_ocr_preview(&failed_ocr_docs)));
    }

    if failed_ocr_docs.is_empty() {
        return Ok(Json(serde_json::json!({
            "deleted_count": 0,
            "message": "No documents found with failed OCR status"
        })));
    }

    // Perform deletion
    let document_ids: Vec<uuid::Uuid> = failed_ocr_docs.iter().map(|d| d.id).collect();

    let deletion = trash::delete(
        &state,
        auth_user.user.id,
        scope_role,
        &document_ids,
        crate::db::ignored_files::REASON_FAILED_OCR_CLEANUP,
    )
    .await
    .map_err(|e| {
        error!("Database error during failed OCR bulk delete: {}", e);
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    info!(
        "Failed OCR delete completed: {} deleted, {} failed",
        deletion.deleted.len(),
        deletion.failed.len()
    );

    Ok(Json(serde_json::json!({
        "deleted_count": deletion.deleted.len(),
        "failed_count": deletion.failed.len(),
        "in_trash": deletion.in_trash,
        "files_deleted": deletion.files.deleted,
        "files_failed": deletion.files.failed,
        "deleted_documents": deletion.deleted,
        "failed_documents": deletion.failed,
        "message": format!("Deleted {} documents with failed OCR", deletion.deleted.len())
    })))
}

/// Get documents marked for deletion (cleanup preview)
pub async fn get_cleanup_preview(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let scope = CleanupScopeQuery {
        all_users: params.get("all_users").is_some_and(|v| v == "true"),
    };
    let scope_role = cleanup_scope_role(&auth_user, &scope);
    let max_confidence = params
        .get("max_confidence")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(30.0);

    let include_failed = params
        .get("include_failed")
        .and_then(|s| s.parse::<bool>().ok())
        .unwrap_or(true);

    let mut cleanup_candidates = Vec::new();
    let mut total_size = 0i64;

    // Get low confidence documents
    let low_confidence_docs = state
        .db
        .find_documents_by_confidence_threshold(
            auth_user.user.id,
            scope_role,
            max_confidence,
            100,
            0,
        )
        .await
        .map_err(|e| {
            error!("Database error finding low confidence documents: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    for doc in low_confidence_docs {
        total_size += doc.file_size;
        cleanup_candidates.push(serde_json::json!({
            "id": doc.id.to_string(),
            "filename": doc.original_filename,
            "file_size": doc.file_size,
            "ocr_confidence": doc.ocr_confidence,
            "reason": "low_confidence",
            "created_at": doc.created_at
        }));
    }

    // Get failed OCR documents if requested
    if include_failed {
        let failed_docs = state
            .db
            .find_failed_ocr_documents(auth_user.user.id, scope_role, 100, 0)
            .await
            .map_err(|e| {
                error!("Database error finding failed OCR documents: {}", e);
                StatusCode::INTERNAL_SERVER_ERROR
            })?;

        for doc in failed_docs {
            total_size += doc.file_size;
            cleanup_candidates.push(serde_json::json!({
                "id": doc.id.to_string(),
                "filename": doc.original_filename,
                "file_size": doc.file_size,
                "ocr_status": doc.ocr_status,
                "reason": "failed_ocr",
                "created_at": doc.created_at
            }));
        }
    }

    Ok(Json(serde_json::json!({
        "total_candidates": cleanup_candidates.len(),
        "total_size_bytes": total_size,
        "total_size_mb": (total_size as f64 / 1024.0 / 1024.0).round(),
        "candidates": cleanup_candidates,
        "criteria": {
            "max_confidence": max_confidence,
            "include_failed_ocr": include_failed
        }
    })))
}
