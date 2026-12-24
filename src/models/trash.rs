//! Deleted documents that can still be restored.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct TrashedDocument {
    pub id: Uuid,
    pub name: String,
    #[ts(type = "number")]
    pub file_size: i64,
    pub mime_type: String,
    pub deleted_at: DateTime<Utc>,
    /// When it is deleted for good
    pub purge_at: DateTime<Utc>,
    /// Why it was deleted, e.g. `deleted by user`
    pub reason: String,
    /// The user it belongs to; null when it belongs to nobody
    pub owner: Option<String>,
}

/// One page of the trash, last deleted first.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct Trash {
    pub documents: Vec<TrashedDocument>,
    /// How many documents are in the trash
    #[ts(type = "number")]
    pub total: i64,
    /// How many bytes their files have together
    #[ts(type = "number")]
    pub total_size: i64,
    /// How many days a deleted document stays; 0 when documents are deleted for good at once
    pub keep_days: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RestoredDocument {
    pub id: Uuid,
    pub name: String,
    /// How many things could not come back because what they belong to is gone, such as a label
    /// that was deleted meanwhile
    #[ts(type = "number")]
    pub left_out: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct NotRestored {
    pub id: Uuid,
    /// Why, in words for the user
    pub message: String,
    /// The document in the library that has the same content
    #[ts(optional = nullable)]
    pub existing_document_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RestoreResult {
    pub restored: Vec<RestoredDocument>,
    pub failed: Vec<NotRestored>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct TrashSelection {
    /// Documents in the trash, at most 1000
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct PurgeResult {
    /// How many documents were deleted for good
    #[ts(type = "number")]
    pub purged: i64,
}
