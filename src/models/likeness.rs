//! Documents that are alike, and documents that may be one paper read twice.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

/// What is shown of a document beside another.
#[derive(Debug, Clone, Serialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct DocumentBrief {
    pub id: Uuid,
    pub name: String,
    pub mime_type: String,
    #[ts(type = "number")]
    pub file_size: i64,
    pub document_type: Option<String>,
    pub correspondent: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct SimilarDocument {
    pub document: DocumentBrief,
    /// How much they have in common, 0 to 1
    pub likeness: f32,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct SimilarDocuments {
    /// False while the document has not been compared yet
    pub ready: bool,
    /// The most alike first. Documents linked with this one are left out
    pub similar: Vec<SimilarDocument>,
    /// Documents that may be this very paper, read a second time
    pub same_paper: Vec<SimilarDocument>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PairDecision {
    /// One paper: nothing is deleted by saying so
    Same,
    /// Two papers
    Different,
}

impl PairDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Different => "different",
        }
    }
}

#[derive(Debug, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct DecideNearDuplicate {
    pub first_id: Uuid,
    pub second_id: Uuid,
    pub decision: PairDecision,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NearDuplicate {
    /// The one that was stored first
    pub first: DocumentBrief,
    pub second: DocumentBrief,
    pub likeness: f32,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct NearDuplicates {
    /// Pairs the user has not decided on, the likeliest first
    pub pairs: Vec<NearDuplicate>,
    #[ts(type = "number")]
    pub total: i64,
    /// Documents still to be compared
    #[ts(type = "number")]
    pub pending: i64,
}
