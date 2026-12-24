//! Checking the stored files of the whole library.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FindingKind {
    /// The file of a document is not there
    Missing,
    /// It is there, but not as it was received, or it cannot be read
    Damaged,
    /// It belongs to no document, neither in the library nor in the trash
    LeftOver,
}

impl FindingKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FindingKind::Missing => "missing",
            FindingKind::Damaged => "damaged",
            FindingKind::LeftOver => "left_over",
        }
    }

    pub fn from_db(kind: &str) -> Self {
        match kind {
            "missing" => FindingKind::Missing,
            "damaged" => FindingKind::Damaged,
            _ => FindingKind::LeftOver,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS, sqlx::FromRow)]
#[ts(export)]
pub struct CheckRun {
    pub id: Uuid,
    /// `running`, `finished`, `stopped` by someone, or `failed` when the storage or the server
    /// went away
    #[ts(type = "\"running\" | \"finished\" | \"stopped\" | \"failed\"")]
    pub state: String,
    /// Whether files in a bucket were read too, not only looked up
    pub read_everything: bool,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    #[ts(type = "number")]
    pub files_total: i64,
    #[ts(type = "number")]
    pub files_checked: i64,
    /// Files the storage gave no answer about
    #[ts(type = "number")]
    pub files_skipped: i64,
    #[ts(type = "number")]
    pub bytes_read: i64,
    /// Missing thumbnails that were made again
    #[ts(type = "number")]
    pub pictures_made: i64,
}

/// The last check, and how much is wrong now.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct LibraryCheck {
    /// The check that is running, or the last one; null when there was none
    pub run: Option<CheckRun>,
    /// Documents whose file is missing: the caller's, or everyone's for an admin
    #[ts(type = "number")]
    pub missing: i64,
    #[ts(type = "number")]
    pub damaged: i64,
    /// Files that belong to no document; only admins are told
    #[ts(type = "number")]
    pub left_over: i64,
    /// How many bytes those take
    #[ts(type = "number")]
    pub left_over_size: i64,
    /// Days between checks; 0 when they run only on demand
    pub every_days: u16,
    /// Whether the documents are kept in a bucket
    pub remote_storage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct LibraryFinding {
    pub id: Uuid,
    pub kind: FindingKind,
    /// The document whose file it is; null for a file left over
    pub document_id: Option<Uuid>,
    /// The document's name, or where a file left over is below the upload directory
    pub name: String,
    /// The user the document belongs to
    pub owner: Option<String>,
    /// How many bytes the file should have
    #[ts(type = "number | null")]
    pub expected_size: Option<i64>,
    /// How many it has; null when it is missing or cannot be read
    #[ts(type = "number | null")]
    pub found_size: Option<i64>,
    pub found_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct LibraryFindings {
    pub findings: Vec<LibraryFinding>,
    #[ts(type = "number")]
    pub total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct StartLibraryCheck {
    /// Also read files kept in a bucket instead of only looking them up. It transfers the whole
    /// library. Files on the server's disk are always read.
    pub read_everything: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RemoveLeftOver {
    /// Findings of the kind `left_over`, at most 1000
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct RemovedLeftOver {
    #[ts(type = "number")]
    pub removed: i64,
    /// Files that were kept because they belong to a document after all, are younger than a day
    /// or could not be deleted
    #[ts(type = "number")]
    pub kept: i64,
}
