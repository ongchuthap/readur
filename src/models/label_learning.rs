//! What the model that learns the user's labels has learned, and what it says of a document.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::learning::labels::Trust;

/// What is done with what was learned.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum LabelMode {
    /// Nothing is learned or suggested
    Off,
    /// Labels are suggested; the user decides
    Suggest,
    /// Labels it is sure of are given to new documents, the others suggested
    Apply,
}

impl LabelMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Suggest => "suggest",
            Self::Apply => "apply",
        }
    }

    /// The mode stored under this name; the usual one for a name it does not know.
    pub fn parse(name: &str) -> Self {
        match name {
            "off" => Self::Off,
            "apply" => Self::Apply,
            _ => Self::Suggest,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SetLabelMode {
    pub mode: LabelMode,
}

/// How well one label is known.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LearnedLabel {
    pub label_id: Uuid,
    pub name: String,
    pub color: String,
    /// Documents the user gave the label or confirmed it on
    #[ts(type = "number")]
    pub examples: i64,
    /// `too_few` examples, `silent` (learned, but wrong too often), `suggests`, or `sure` enough
    /// to act by itself
    #[schema(value_type = String)]
    #[ts(type = "'too_few' | 'silent' | 'suggests' | 'sure'")]
    pub trust: Trust,
    /// Of the documents it would label, the part it got right when tested, 0 to 1
    pub precision: Option<f32>,
    /// Of the documents that have the label, the part it found when tested, 0 to 1
    pub recall: Option<f32>,
    /// Documents without any label of the user's that it would suggest the label for
    #[ts(type = "number")]
    pub others: usize,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LabelLearning {
    pub mode: LabelMode,
    /// It is learning now, or about to
    pub learning: bool,
    pub trained_at: Option<DateTime<Utc>>,
    /// How many documents it learned from
    pub documents: i32,
    pub took_ms: Option<i32>,
    /// Fewer examples of a label are not learned from
    #[ts(type = "number")]
    pub least_examples: usize,
    /// The labels the user has given at least once, those with the most examples first
    pub labels: Vec<LearnedLabel>,
}

/// A label for a document that the user has not decided on.
#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LabelSuggestion {
    pub label_id: Uuid,
    pub name: String,
    pub color: String,
    pub background_color: Option<String>,
    pub icon: Option<String>,
    /// Who already put it on the document: `model` (learned from the user's labels) or `ai`
    /// (a language model). Null when it is only suggested.
    pub given_by: Option<String>,
    /// Right often enough to be given without asking
    pub sure: bool,
    /// The words of the document that spoke most for it
    pub because: Vec<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct LabelSuggestions {
    pub document_id: Uuid,
    pub mode: LabelMode,
    /// The surest first, those already on the document last
    pub suggestions: Vec<LabelSuggestion>,
}
