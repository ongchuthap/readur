//! Filters kept under a name.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use super::search::{DocumentFilters, DocumentSortField, SearchMode, SearchRequest, SortOrder};

/// What a saved filter finds, and in which order.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct SavedQuery {
    /// Words to search for; empty when the filters alone narrow the list
    #[ts(optional = nullable)]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_mode: Option<SearchMode>,
    /// Without it, newest first
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_by: Option<DocumentSortField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<SortOrder>,
    pub filters: DocumentFilters,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct SavedFilter {
    pub id: Uuid,
    pub name: String,
    pub query: SavedQuery,
    /// How many documents match now; null when they could not be counted
    #[ts(type = "number | null")]
    pub document_count: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct CreateSavedFilter {
    /// Unique among the user's saved filters; capitals do not count
    pub name: String,
    pub query: SavedQuery,
}

#[derive(Debug, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct UpdateSavedFilter {
    pub name: Option<String>,
    pub query: Option<SavedQuery>,
}

impl SavedQuery {
    /// The search this filter stands for.
    pub fn request(&self, limit: i64, offset: i64) -> SearchRequest {
        let DocumentFilters {
            ocr_status,
            mime_types,
            file_types,
            label_ids,
            group_ids,
            tags,
            source_ids,
            source_types,
            created_from,
            created_to,
            added_within_days,
            document_types,
            correspondents,
            signers,
            document_number,
            name,
            dated_from,
            dated_to,
            dated_within_days,
            due_within_days,
        } = self.filters.clone();
        SearchRequest {
            query: self.text.clone(),
            tags,
            mime_types,
            limit: Some(limit),
            offset: Some(offset),
            include_snippets: Some(false),
            snippet_length: None,
            search_mode: self.search_mode,
            sort_by: Some(self.sort_by.unwrap_or(DocumentSortField::CreatedAt)),
            sort_order: self.sort_order,
            ocr_status,
            file_types,
            label_ids,
            group_ids,
            source_ids,
            source_types,
            created_from,
            created_to,
            added_within_days,
            document_types,
            correspondents,
            signers,
            document_number,
            name,
            dated_from,
            dated_to,
            dated_within_days,
            due_within_days,
        }
    }
}
