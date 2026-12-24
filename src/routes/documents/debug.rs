use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
#[cfg(feature = "ocr")]
use axum::{
    http::header,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use std::sync::Arc;
use tracing::{debug, error, info, warn};
use utoipa::{IntoParams, ToSchema};

use super::types::DocumentDebugInfo;
use crate::{auth::AuthUser, models::UserRole, AppState};
#[cfg(feature = "ocr")]
use crate::{
    models::Document,
    services::{file_service::FileService, page_picture},
};

/// Get comprehensive debug information for a document
#[utoipa::path(
    get,
    path = "/api/documents/{id}/debug",
    tag = "documents",
    security(
        ("bearer_auth" = [])
    ),
    params(
        ("id" = uuid::Uuid, Path, description = "Document ID")
    ),
    responses(
        (status = 200, description = "Document debug information", body = DocumentDebugInfo),
        (status = 404, description = "Document not found"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_document_debug_info(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Path(document_id): Path<uuid::Uuid>,
) -> Result<Json<DocumentDebugInfo>, StatusCode> {
    let document = state
        .db
        .get_document_by_id(document_id, auth_user.user.id, auth_user.user.role)
        .await
        .map_err(|e| {
            error!("Database error getting document {}: {}", document_id, e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::NOT_FOUND)?;

    let file_service = &state.file_service;

    // Check file existence and readability
    let file_exists = tokio::fs::metadata(&document.file_path).await.is_ok();
    let readable = if file_exists {
        file_service.read_file(&document.file_path).await.is_ok()
    } else {
        false
    };

    // Get file permissions (simplified)
    let permissions = if file_exists {
        Some("readable".to_string()) // This could be expanded with actual file permissions
    } else {
        None
    };

    // Get user settings
    let user_settings = state
        .db
        .get_user_settings(auth_user.user.id)
        .await
        .map_err(|e| {
            error!("Database error getting user settings: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .map(|settings| settings.into());

    // Construct processing steps based on document state
    let mut processing_steps = vec!["uploaded".to_string()];

    if document.content.is_some() {
        processing_steps.push("content_extracted".to_string());
    }

    match document.ocr_status.as_deref() {
        Some("pending") => processing_steps.push("ocr_queued".to_string()),
        Some("processing") => processing_steps.push("ocr_in_progress".to_string()),
        Some("completed") => processing_steps.push("ocr_completed".to_string()),
        Some("failed") => processing_steps.push("ocr_failed".to_string()),
        _ => {}
    }

    if document.ocr_text.is_some() {
        processing_steps.push("ocr_text_available".to_string());
    }

    let debug_info = DocumentDebugInfo {
        document_id: document.id,
        filename: document.original_filename,
        // The absolute server path is an admin concern; owners see everything else.
        file_path: (auth_user.user.role == UserRole::Admin).then_some(document.file_path),
        file_size: document.file_size,
        mime_type: document.mime_type,
        created_at: document.created_at,
        ocr_status: document.ocr_status,
        ocr_confidence: document.ocr_confidence,
        ocr_word_count: document.ocr_word_count,
        processing_steps,
        file_exists,
        readable,
        permissions,
        user_settings,
    };

    debug!("Debug info generated for document: {}", document_id);
    Ok(Json(debug_info))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThumbnailSize {
    /// 200 pixels, a coloured tile when the format has no picture.
    #[default]
    Small,
    /// The first page or the picture, 720 pixels on its long side. Not found when there is none.
    Page,
}

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ThumbnailQuery {
    #[serde(default)]
    #[param(inline)]
    pub size: ThumbnailSize,
}

/// Most formats have no page to show, so a missing one is not an error worth a log line.
#[cfg(feature = "ocr")]
async fn page_picture_response(
    files: &FileService,
    document: &Document,
) -> Result<Response, StatusCode> {
    if !page_picture::exists_for(&document.mime_type) {
        return Err(StatusCode::NOT_FOUND);
    }
    let page = page_picture::load(files, document.id, &document.file_path)
        .await
        .map_err(|e| {
            debug!("No page picture for document {}: {}", document.id, e);
            StatusCode::NOT_FOUND
        })?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        page,
    )
        .into_response())
}

/// Get thumbnail for a document (if available)
#[utoipa::path(
    get,
    path = "/api/documents/{id}/thumbnail",
    tag = "documents",
    security(
        ("bearer_auth" = [])
    ),
    params(
        ("id" = uuid::Uuid, Path, description = "Document ID"),
        ThumbnailQuery
    ),
    responses(
        (status = 200, description = "Document thumbnail", content_type = "image/jpeg"),
        (status = 404, description = "Document or thumbnail not found, or no page to show"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_document_thumbnail(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Path(document_id): Path<uuid::Uuid>,
    Query(query): Query<ThumbnailQuery>,
) -> Result<axum::response::Response, StatusCode> {
    let document = state
        .db
        .get_document_by_id(document_id, auth_user.user.id, auth_user.user.role)
        .await
        .map_err(|e| {
            error!("Database error getting document {}: {}", document_id, e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::NOT_FOUND)?;

    let file_service = &state.file_service;

    #[cfg(feature = "ocr")]
    if query.size == ThumbnailSize::Page {
        return page_picture_response(file_service, &document).await;
    }

    // Use the FileService to get or generate thumbnail
    #[cfg(feature = "ocr")]
    match file_service
        .get_or_generate_thumbnail(&document.file_path, &document.original_filename)
        .await
    {
        Ok(data) => {
            let response = axum::response::Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "image/jpeg")
                .header("Content-Length", data.len().to_string())
                .header("Cache-Control", "private, max-age=3600")
                .body(axum::body::Body::from(data))
                .map_err(|e| {
                    error!("Failed to build thumbnail response: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;

            debug!("Thumbnail served for document: {}", document_id);
            Ok(response)
        }
        Err(e) => {
            error!(
                "Failed to get or generate thumbnail for document {}: {}",
                document_id, e
            );
            Err(StatusCode::NOT_FOUND)
        }
    }

    #[cfg(not(feature = "ocr"))]
    {
        error!("Thumbnail generation requires OCR feature to be enabled");
        Err(StatusCode::NOT_FOUND)
    }
}

/// Get processed image for a document (if available)
#[utoipa::path(
    get,
    path = "/api/documents/{id}/processed/image",
    tag = "documents",
    security(
        ("bearer_auth" = [])
    ),
    params(
        ("id" = uuid::Uuid, Path, description = "Document ID")
    ),
    responses(
        (status = 200, description = "Processed image", content_type = "image/png"),
        (status = 404, description = "Document or processed image not found"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_processed_image(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Path(document_id): Path<uuid::Uuid>,
) -> Result<axum::response::Response, StatusCode> {
    let document = state
        .db
        .get_document_by_id(document_id, auth_user.user.id, auth_user.user.role)
        .await
        .map_err(|e| {
            error!("Database error getting document {}: {}", document_id, e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::NOT_FOUND)?;

    // Check if this is an image document
    if !document.mime_type.starts_with("image/") {
        return Err(StatusCode::BAD_REQUEST);
    }

    let file_service = &state.file_service;

    // Try to read processed image from the processed directory
    let processed_path = format!("{}/processed/{}.png", state.config.upload_path, document.id);
    match file_service.read_file(&processed_path).await {
        Ok(image_data) => {
            let response = axum::response::Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "image/png")
                .header("Content-Length", image_data.len().to_string())
                .header("Cache-Control", "private, max-age=3600")
                .body(axum::body::Body::from(image_data))
                .map_err(|e| {
                    error!("Failed to build processed image response: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;

            debug!("Processed image served for document: {}", document_id);
            Ok(response)
        }
        Err(_) => Err(StatusCode::NOT_FOUND),
    }
}

/// Get system-wide document statistics
pub async fn get_document_statistics(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
) -> Result<Json<serde_json::Value>, StatusCode> {
    // Get OCR statistics
    let (total, pending, completed, failed) = state
        .db
        .count_documents_by_ocr_status(auth_user.user.id, auth_user.user.role)
        .await
        .map_err(|e| {
            error!("Database error getting OCR stats: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    // Get MIME type distribution
    let mime_type_facets = state
        .db
        .get_mime_type_facets(auth_user.user.id, auth_user.user.role)
        .await
        .map_err(|e| {
            error!("Database error getting MIME type facets: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    // Get recent upload activity (simplified)
    let recent_documents = state
        .db
        .get_documents_by_user_with_role(auth_user.user.id, auth_user.user.role, 10, 0)
        .await
        .map_err(|e| {
            error!("Database error getting recent documents: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    let total_file_size: i64 = recent_documents.iter().map(|d| d.file_size).sum();

    Ok(Json(serde_json::json!({
        "document_counts": {
            "total": total,
            "pending_ocr": pending,
            "completed_ocr": completed,
            "failed_ocr": failed
        },
        "mime_types": mime_type_facets,
        "storage": {
            "recent_documents_size": total_file_size,
            "recent_documents_count": recent_documents.len()
        },
        "activity": {
            "recent_uploads": recent_documents.len(),
            "last_upload": recent_documents.first().map(|d| d.created_at)
        }
    })))
}

/// Integrity issue for an unreadable file. The read error names the server
/// path, so only admins get its detail.
fn read_failure_issue(is_admin: bool, e: &impl std::fmt::Display) -> String {
    if is_admin {
        format!("Cannot read file: {}", e)
    } else {
        "Cannot read file".to_string()
    }
}

/// What is wrong with the stored file, found as the library check finds it.
async fn file_issues(
    state: &AppState,
    document: &crate::models::Document,
    is_admin: bool,
) -> Vec<String> {
    use crate::services::library_check::{expected, files, Watch};

    let inspected = async {
        let stored = state.db.stored_file(document.id).await?;
        let stored = stored.ok_or_else(|| anyhow::anyhow!("the document is gone"))?;
        let (path, watch) = (&stored.file_path, Watch::default());
        files::inspect(&state.file_service, path, &expected(&stored), true, &watch).await
    };
    match inspected.await {
        Ok(files::FileState::Good) => Vec::new(),
        Ok(files::FileState::Missing) => vec![
            "File does not exist on disk".to_string(),
            read_failure_issue(
                is_admin,
                &format!("File not found: {}", document.file_path),
            ),
        ],
        Ok(files::FileState::Damaged { size: None }) => vec!["Cannot read file".to_string()],
        Ok(files::FileState::Damaged { size: Some(size) }) => {
            vec![if i64::try_from(size) == Ok(document.file_size) {
                "File content differs from what was received".to_string()
            } else {
                format!(
                    "File size mismatch: database={}, actual={}",
                    document.file_size, size
                )
            }]
        }
        Err(e) => {
            // The error names the server path, so only admins see it.
            warn!(
                "Integrity check cannot read document {}: {}",
                document.id, e
            );
            vec![read_failure_issue(is_admin, &e)]
        }
    }
}

/// OCR status/text and confidence consistency issues for a document.
fn ocr_consistency_issues(document: &crate::models::Document) -> Vec<String> {
    let mut issues = Vec::new();
    let completed = document.ocr_status.as_deref() == Some("completed");
    if document.ocr_text.is_some() && !completed {
        issues.push("OCR text exists but status is not 'completed'".to_string());
    }
    if document.ocr_text.is_none() && completed {
        issues.push("OCR status is 'completed' but no OCR text available".to_string());
    }
    if let Some(confidence) = document.ocr_confidence {
        if !(0.0..=100.0).contains(&confidence) {
            issues.push(format!("Invalid OCR confidence value: {}", confidence));
        }
    }
    issues
}

/// Validate document integrity
pub async fn validate_document_integrity(
    State(state): State<Arc<AppState>>,
    auth_user: AuthUser,
    Path(document_id): Path<uuid::Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let document = state
        .db
        .get_document_by_id(document_id, auth_user.user.id, auth_user.user.role)
        .await
        .map_err(|e| {
            error!("Database error getting document {}: {}", document_id, e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::NOT_FOUND)?;

    let is_admin = auth_user.user.role == UserRole::Admin;
    let mut checks = vec![
        "file_existence".to_string(),
        "file_readability".to_string(),
        "file_content".to_string(),
    ];
    let mut issues = file_issues(&state, &document, is_admin).await;

    // Check OCR and confidence consistency
    checks.push("ocr_consistency".to_string());
    checks.push("confidence_consistency".to_string());
    issues.extend(ocr_consistency_issues(&document));

    let is_valid = issues.is_empty();

    info!(
        "Document {} integrity check: {} issues found",
        document_id,
        issues.len()
    );

    Ok(Json(serde_json::json!({
        "document_id": document_id,
        "is_valid": is_valid,
        "checks_performed": checks,
        "issues": issues,
        "summary": if is_valid {
            "Document integrity is good".to_string()
        } else {
            format!("Found {} integrity issues", issues.len())
        }
    })))
}
