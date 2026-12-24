use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::models::search::{
    deserialize_bar_separated, deserialize_comma_separated, deserialize_comma_separated_uuids,
    deserialize_file_types, FileType,
};
use crate::models::{DocumentFilters, DocumentSortField, SortOrder};

// Response types the document routes share with `services::documents`; they live in `models`.
pub use crate::models::{
    DocumentPaginationInfo, DocumentUploadResponse, PaginatedDocumentsResponse,
};

#[derive(Debug, Deserialize, ToSchema, TS, IntoParams)]
#[ts(export, optional_fields)]
pub struct PaginationQuery {
    /// Maximum number of documents to return (default: 25)
    pub limit: Option<i64>,
    /// Number of documents to skip (default: 0)
    pub offset: Option<i64>,
    /// Column to sort by (default: created_at)
    pub sort_by: Option<DocumentSortField>,
    /// Sort direction (default: desc)
    pub sort_order: Option<SortOrder>,
    /// Filter by OCR status: pending, processing, completed, failed
    pub ocr_status: Option<String>,
    /// Filter by MIME types (comma-separated, matches any)
    #[serde(default, deserialize_with = "deserialize_comma_separated")]
    #[ts(optional = nullable, type = "string")]
    pub mime_types: Option<Vec<String>>,
    /// Filter by label IDs (comma-separated UUIDs, matches any)
    #[serde(default, deserialize_with = "deserialize_comma_separated_uuids")]
    #[ts(optional = nullable, type = "string")]
    pub label_ids: Option<Vec<Uuid>>,
    /// Filter by label names (comma-separated, matches any)
    #[serde(default, deserialize_with = "deserialize_comma_separated")]
    #[ts(optional = nullable, type = "string")]
    pub tags: Option<Vec<String>>,
    /// Filter by group IDs (comma-separated UUIDs, matches any; nested groups are not included)
    #[serde(default, deserialize_with = "deserialize_comma_separated_uuids")]
    #[ts(optional = nullable, type = "string")]
    pub group_ids: Option<Vec<Uuid>>,
    /// Filter by source IDs (comma-separated UUIDs, matches any)
    #[serde(default, deserialize_with = "deserialize_comma_separated_uuids")]
    #[ts(optional = nullable, type = "string")]
    pub source_ids: Option<Vec<Uuid>>,
    /// Filter by source types (comma-separated); `direct_upload` also matches documents without a source
    #[serde(default, deserialize_with = "deserialize_comma_separated")]
    #[ts(optional = nullable, type = "string")]
    pub source_types: Option<Vec<String>>,
    /// Only documents created at or after this RFC 3339 timestamp
    pub created_from: Option<DateTime<Utc>>,
    /// Only documents created at or before this RFC 3339 timestamp
    pub created_to: Option<DateTime<Utc>>,
    /// Only documents added in the last this many days
    pub added_within_days: Option<i32>,
    /// Filter by families of formats: `pdf`, `image`, `office`, `text`, `other` (comma-separated,
    /// matches any)
    #[serde(default, deserialize_with = "deserialize_file_types")]
    #[ts(optional = nullable, type = "string")]
    pub file_types: Option<Vec<FileType>>,
    /// Filter by kind of paper as shown on the document, e.g. `Quyết định` (`|`-separated, matches
    /// any). Case does not count, nor do accents when the value has none.
    #[serde(default, deserialize_with = "deserialize_bar_separated")]
    #[ts(optional = nullable, type = "string")]
    pub document_types: Option<Vec<String>>,
    /// Filter by issuer (`|`-separated, since names contain commas; matches any)
    #[serde(default, deserialize_with = "deserialize_bar_separated")]
    #[ts(optional = nullable, type = "string")]
    pub correspondents: Option<Vec<String>>,
    /// Filter by who signed (`|`-separated, matches any)
    #[serde(default, deserialize_with = "deserialize_bar_separated")]
    #[ts(optional = nullable, type = "string")]
    pub signers: Option<Vec<String>>,
    /// Only documents whose number contains this, e.g. `1953/QĐ-TTg`. Case, accents and the marks
    /// between the parts do not count.
    pub document_number: Option<String>,
    /// Only documents whose file name contains every one of these words
    pub name: Option<String>,
    /// Only documents that carry this date (`YYYY-MM-DD`) or a later one
    pub dated_from: Option<NaiveDate>,
    /// Only documents that carry this date (`YYYY-MM-DD`) or an earlier one
    pub dated_to: Option<NaiveDate>,
    /// Only documents dated in the last this many days, up to today
    pub dated_within_days: Option<i32>,
    /// Only documents with a deadline in the next this many days, today included
    pub due_within_days: Option<i32>,
}

impl PaginationQuery {
    /// Collects the filter parameters of this query.
    pub fn filters(&self) -> DocumentFilters {
        DocumentFilters {
            ocr_status: self.ocr_status.clone(),
            mime_types: self.mime_types.clone(),
            label_ids: self.label_ids.clone(),
            group_ids: self.group_ids.clone(),
            tags: self.tags.clone(),
            source_ids: self.source_ids.clone(),
            source_types: self.source_types.clone(),
            created_from: self.created_from,
            created_to: self.created_to,
            added_within_days: self.added_within_days,
            file_types: self.file_types.clone(),
            document_types: self.document_types.clone(),
            correspondents: self.correspondents.clone(),
            signers: self.signers.clone(),
            document_number: self.document_number.clone(),
            name: self.name.clone(),
            dated_from: self.dated_from,
            dated_to: self.dated_to,
            dated_within_days: self.dated_within_days,
            due_within_days: self.due_within_days,
        }
    }
}

#[derive(Deserialize, ToSchema, TS, IntoParams)]
#[ts(export, optional_fields)]
pub struct FailedDocumentsQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub stage: Option<String>,  // 'ocr', 'ingestion', 'validation', etc.
    pub reason: Option<String>, // 'duplicate_content', 'low_ocr_confidence', etc.
}

#[derive(Deserialize, Serialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct BulkDeleteRequest {
    pub document_ids: Vec<uuid::Uuid>,
}

#[derive(Deserialize, Serialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct DeleteLowConfidenceRequest {
    pub max_confidence: f32,
    pub preview_only: Option<bool>,
}

/// Body of a destructive DELETE: a misspelt field must be rejected rather
/// than ignored, or a mistyped preview flag would delete.
#[derive(Deserialize, Serialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct FailedOcrCleanupRequest {
    pub preview_only: Option<bool>,
}

#[derive(Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct RetryOcrRequest {
    pub language: Option<String>,
    pub languages: Option<Vec<String>>,
}

/// Answer to `POST /api/documents/{id}/ocr/retry`.
///
/// `success` is true whenever the request was handled; `queued` says whether
/// it added a new OCR job (true) or found the document already queued or in
/// progress, so it left the existing job alone (false).
#[derive(Debug, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RetryOcrResponse {
    pub success: bool,
    pub queued: bool,
    pub message: String,
}

impl From<crate::services::documents::OcrRetryOutcome> for RetryOcrResponse {
    fn from(outcome: crate::services::documents::OcrRetryOutcome) -> Self {
        Self {
            success: true,
            queued: outcome.queued,
            message: outcome.message,
        }
    }
}

/// Response for `POST /api/documents/{id}/ocr/stop`.
///
/// `success` is true whenever the request was handled; `cancelled` says
/// whether a queued or running OCR job was cancelled (true) or the document
/// had none (false). `document_status` is the document's `ocr_status`
/// afterwards: a cancelled document without OCR text is 'failed' (reason
/// 'cancelled') and can be retried; one whose earlier OCR had completed (a
/// re-OCR was cancelled) stays 'completed' and keeps its text.
#[derive(Debug, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct CancelOcrResponse {
    pub success: bool,
    pub cancelled: bool,
    /// True when a worker was already running the job; it is stopped and
    /// its result discarded.
    pub was_running: bool,
    /// The document's `ocr_status` after the request.
    pub document_status: Option<String>,
    pub message: String,
}

impl From<crate::services::documents::OcrCancelOutcome> for CancelOcrResponse {
    fn from(outcome: crate::services::documents::OcrCancelOutcome) -> Self {
        Self {
            success: true,
            cancelled: outcome.cancelled,
            was_running: outcome.was_running,
            document_status: outcome.document_status,
            message: outcome.message,
        }
    }
}

#[derive(Serialize, ToSchema, TS)]
#[ts(export)]
pub struct BulkDeleteResponse {
    pub deleted_count: i64,
    pub failed_count: i64,
    pub deleted_documents: Vec<uuid::Uuid>,
    pub failed_documents: Vec<uuid::Uuid>,
    /// Whether the deleted documents can be restored from the trash
    pub in_trash: bool,
    /// Stored files deleted; none while the documents are in the trash
    pub total_files_deleted: i64,
    pub total_files_failed: i64,
}

#[derive(Serialize, ToSchema, TS)]
#[ts(export)]
pub struct DocumentDebugInfo {
    pub document_id: uuid::Uuid,
    pub filename: String,
    /// The stored file's path on the server; sent to admins only and null for
    /// everyone else.
    pub file_path: Option<String>,
    pub file_size: i64,
    pub mime_type: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub ocr_status: Option<String>,
    pub ocr_confidence: Option<f32>,
    pub ocr_word_count: Option<i32>,
    pub processing_steps: Vec<String>,
    pub file_exists: bool,
    pub readable: bool,
    pub permissions: Option<String>,
    pub user_settings: Option<crate::models::SettingsResponse>,
}

impl Default for PaginationQuery {
    fn default() -> Self {
        Self {
            limit: Some(25),
            offset: Some(0),
            sort_by: None,
            sort_order: None,
            ocr_status: None,
            mime_types: None,
            label_ids: None,
            group_ids: None,
            tags: None,
            source_ids: None,
            source_types: None,
            created_from: None,
            created_to: None,
            added_within_days: None,
            file_types: None,
            document_types: None,
            correspondents: None,
            signers: None,
            document_number: None,
            name: None,
            dated_from: None,
            dated_to: None,
            dated_within_days: None,
            due_within_days: None,
        }
    }
}

impl Default for FailedDocumentsQuery {
    fn default() -> Self {
        Self {
            limit: Some(25),
            offset: Some(0),
            stage: None,
            reason: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Query;
    use axum::http::Uri;

    fn parse(qs: &str) -> Result<PaginationQuery, String> {
        let uri: Uri = format!("/api/documents?{}", qs).parse().unwrap();
        Query::<PaginationQuery>::try_from_uri(&uri)
            .map(|q| q.0)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn parses_sort_and_filters() {
        let label = Uuid::new_v4();
        let q = parse(&format!(
            "limit=2&offset=4&sort_by=filename&sort_order=asc&label_ids={}&source_types=direct_upload&ocr_status=failed",
            label
        ))
        .unwrap();
        assert_eq!(q.limit, Some(2));
        assert_eq!(q.offset, Some(4));
        assert_eq!(q.sort_by, Some(DocumentSortField::Filename));
        assert_eq!(q.sort_order, Some(SortOrder::Asc));
        let filters = q.filters();
        assert_eq!(filters.label_ids, Some(vec![label]));
        assert_eq!(
            filters.source_types,
            Some(vec!["direct_upload".to_string()])
        );
        assert!(filters.validate().is_ok());
    }

    #[test]
    fn rejects_unknown_sort_values_and_bad_uuids() {
        assert!(parse("sort_by=file_path").is_err());
        assert!(parse("sort_by=id").is_err());
        assert!(parse("sort_order=up").is_err());
        assert!(parse("label_ids=nope").is_err());
        assert!(parse("source_ids=00000000-0000-0000-0000-00000000000g").is_err());
    }

    #[test]
    fn plain_pagination_still_parses() {
        let q = parse("limit=10&offset=0").unwrap();
        assert!(!q.filters().is_active());
        assert_eq!(q.sort_by, None);
    }
}
