//! Rules: what is done by itself to documents that match a filter.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

use super::saved_filter::SavedQuery;

/// What a rule does to a document, once: the first time the document matches.
#[derive(
    Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema, TS, schemars::JsonSchema,
)]
#[serde(default, deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct RuleActions {
    /// Labels to add; one that somebody took off the document is not put back
    #[ts(optional = nullable)]
    pub label_ids: Vec<Uuid>,
    /// Groups to file the document in
    #[ts(optional = nullable)]
    pub group_ids: Vec<Uuid>,
    /// Name to give the document, from {date} {year} {month} {due} {type} {number} {issuer}
    /// {signer} {subject} {name}; what is not known is left out. A name set by hand is kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename: Option<String>,
    /// Send a notification
    #[ts(optional = nullable)]
    pub notify: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct Rule {
    pub id: Uuid,
    pub name: String,
    /// The documents it is for
    pub query: SavedQuery,
    pub actions: RuleActions,
    pub enabled: bool,
    /// Whether it is also for documents added before the rule
    pub existing: bool,
    /// Whether it is going through all matching documents again now
    pub running: bool,
    /// How many documents it was applied to
    #[ts(type = "number")]
    pub applied_count: i64,
    pub last_applied_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct CreateRule {
    /// Unique among the user's rules; capitals do not count
    pub name: String,
    pub query: SavedQuery,
    pub actions: RuleActions,
    /// Also for documents added before; without it only for new ones
    pub existing: Option<bool>,
    /// On unless false
    pub enabled: Option<bool>,
}

#[derive(Debug, Default, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct UpdateRule {
    pub name: Option<String>,
    pub query: Option<SavedQuery>,
    /// Replaces all actions
    pub actions: Option<RuleActions>,
    pub existing: Option<bool>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct PreviewRule {
    pub query: SavedQuery,
    /// A name template to try out
    pub rename: Option<String>,
}

/// What a rule would do now.
#[derive(Debug, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct RulePreview {
    /// How many documents match
    #[ts(type = "number")]
    pub document_count: i64,
    /// Some of them, the newest first
    pub examples: Vec<RuleExample>,
}

#[derive(Debug, Serialize, ToSchema, TS)]
#[ts(export)]
pub struct RuleExample {
    pub document_id: Uuid,
    pub name: String,
    /// The name the template gives it; null without a template, or when the name stays
    pub new_name: Option<String>,
}
