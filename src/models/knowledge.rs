//! Groups, document metadata, links and AI providers: the types shared by the REST routes, the
//! MCP tools and the queries in `db::groups`, `db::knowledge` and `db::ai`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::FromRow;
use ts_rs::TS;
use utoipa::ToSchema;
use uuid::Uuid;

/// Longest group or document name, in characters.
pub const MAX_NAME_CHARS: usize = 255;

/// Tells an absent field (`None`: leave alone) from an explicit null (`Some(None)`: clear).
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct DocumentGroup {
    pub id: Uuid,
    /// The group this one is nested in; null at the top level.
    pub parent_id: Option<Uuid>,
    pub name: String,
    /// Documents filed directly in this group, not counting nested groups.
    pub document_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct CreateGroup {
    pub name: String,
    #[ts(optional = nullable)]
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct UpdateGroup {
    pub name: Option<String>,
    /// The new parent; null moves the group to the top level, absent leaves it where it is.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    #[ts(optional = nullable, type = "string")]
    pub parent_id: Option<Option<Uuid>>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct GroupDocuments {
    pub document_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Person,
    Organization,
    Place,
    /// A number or code that names one thing: an invoice, contract, account or case number.
    Identifier,
    Topic,
}

impl EntityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Organization => "organization",
            Self::Place => "place",
            Self::Identifier => "identifier",
            Self::Topic => "topic",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct DocumentEntity {
    /// person, organization, place, identifier or topic
    pub kind: String,
    pub name: String,
    /// What a person or organisation is to the document: a role key of the party catalogue.
    pub role: Option<String>,
}

/// A link between two documents, seen from one of them.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct DocumentLink {
    pub id: Uuid,
    /// The document at the other end.
    pub document_id: Uuid,
    pub document_name: String,
    /// `user` when someone made the link, `auto` when analysis did.
    pub origin: String,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct CreateDocumentLink {
    pub target_id: Uuid,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct DocumentProfile {
    pub document_id: Uuid,
    /// The document's current name.
    pub name: String,
    /// The name the file arrived with, when it has been renamed since.
    pub source_filename: Option<String>,
    /// A name proposed by analysis.
    pub suggested_name: Option<String>,
    pub summary: Option<String>,
    pub document_type: Option<String>,
    /// Who sent or issued the document.
    pub correspondent: Option<String>,
    /// The document's own number, such as "2258/QĐ-TTg".
    pub document_number: Option<String>,
    /// The date the document itself carries.
    pub document_date: Option<NaiveDate>,
    /// By when it wants something done, or the day it runs out.
    pub due_date: Option<NaiveDate>,
    /// Who signed it.
    pub signer: Option<String>,
    pub language: Option<String>,
    /// Free-form key/value metadata.
    #[ts(type = "Record<string, unknown>")]
    pub custom_metadata: serde_json::Value,
    /// Fields set by hand, which analysis leaves alone.
    pub locked_fields: Vec<String>,
    pub ai_model: Option<String>,
    /// The text was longer than the provider's input limit, so only part of it was read.
    pub ai_input_truncated: bool,
    pub analyzed_at: Option<DateTime<Utc>>,
    /// pending, processing, completed or failed; null when never queued.
    pub analysis_status: Option<String>,
    pub analysis_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct DocumentKnowledge {
    pub profile: DocumentProfile,
    pub entities: Vec<DocumentEntity>,
    pub links: Vec<DocumentLink>,
    /// Every group holding a shortcut to the document.
    pub group_ids: Vec<Uuid>,
}

/// Changes to a document's name and metadata. Absent fields stay as they are; null clears one and
/// hands it back to analysis.
#[derive(Debug, Clone, Default, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct UpdateDocumentProfile {
    /// The new name. The file's extension is added when missing.
    pub name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    #[ts(optional = nullable, type = "string")]
    pub summary: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    #[ts(optional = nullable, type = "string")]
    pub document_type: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    #[ts(optional = nullable, type = "string")]
    pub correspondent: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    #[ts(optional = nullable, type = "string")]
    pub document_number: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    #[ts(optional = nullable, type = "string")]
    pub signer: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    #[ts(optional = nullable, type = "string")]
    pub document_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    #[ts(optional = nullable, type = "string")]
    pub due_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    #[ts(optional = nullable, type = "string")]
    pub language: Option<Option<String>>,
    /// Keys to set; a null value removes the key. Other keys are kept.
    #[schema(value_type = Option<Object>)]
    #[ts(optional, type = "Record<string, unknown>")]
    pub custom_metadata: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    /// A local or remote Ollama server.
    Ollama,
    /// Anything with an OpenAI-style `/chat/completions`: OpenAI, OpenRouter, Gemini, LM Studio,
    /// vLLM, llama.cpp.
    OpenaiCompatible,
    Anthropic,
}

impl AiProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::OpenaiCompatible => "openai_compatible",
            Self::Anthropic => "anthropic",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Ollama, Self::OpenaiCompatible, Self::Anthropic]
            .into_iter()
            .find(|k| k.as_str() == value)
    }

    /// Where the provider is reached when no base URL is configured.
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Ollama => "http://localhost:11434",
            Self::OpenaiCompatible => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com",
        }
    }
}

/// A provider as stored, API key included. Never serialised; see [`AiProviderResponse`].
#[derive(Clone, PartialEq, FromRow)]
pub struct AiProvider {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: String,
    pub is_active: bool,
    pub auto_analyze: bool,
    pub auto_rename: bool,
    pub create_labels: bool,
    /// Ask what each document says about the people and organisations in it.
    pub extract_facts: bool,
    /// Send identity, health and bank papers even to a provider outside the local network.
    pub send_private: bool,
    pub max_input_chars: i32,
    pub concurrency: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct AiProviderResponse {
    pub id: Uuid,
    pub name: String,
    pub kind: AiProviderKind,
    pub base_url: Option<String>,
    /// Whether an API key is stored. The key itself is never returned.
    pub has_api_key: bool,
    pub model: String,
    pub is_active: bool,
    pub auto_analyze: bool,
    pub auto_rename: bool,
    pub create_labels: bool,
    /// Ask what each document says about the people and organisations in it.
    pub extract_facts: bool,
    /// Send identity, health and bank papers even to a provider outside the local network.
    pub send_private: bool,
    pub max_input_chars: i32,
    pub concurrency: i32,
}

impl From<AiProvider> for AiProviderResponse {
    fn from(p: AiProvider) -> Self {
        Self {
            id: p.id,
            name: p.name,
            // The column is constrained to the known kinds.
            kind: AiProviderKind::parse(&p.kind).unwrap_or(AiProviderKind::OpenaiCompatible),
            base_url: p.base_url,
            has_api_key: p.api_key.is_some_and(|k| !k.is_empty()),
            model: p.model,
            is_active: p.is_active,
            auto_analyze: p.auto_analyze,
            auto_rename: p.auto_rename,
            create_labels: p.create_labels,
            extract_facts: p.extract_facts,
            send_private: p.send_private,
            max_input_chars: p.max_input_chars,
            concurrency: p.concurrency,
        }
    }
}

/// A provider's settings, for creating or replacing one.
#[derive(Clone, Deserialize, ToSchema, TS)]
#[ts(export, optional_fields)]
pub struct SaveAiProvider {
    pub name: String,
    pub kind: AiProviderKind,
    pub base_url: Option<String>,
    /// Absent keeps the stored key; an empty string removes it.
    pub api_key: Option<String>,
    pub model: String,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default = "yes")]
    pub auto_analyze: bool,
    #[serde(default)]
    pub auto_rename: bool,
    #[serde(default = "yes")]
    pub create_labels: bool,
    #[serde(default = "yes")]
    pub extract_facts: bool,
    #[serde(default)]
    pub send_private: bool,
    pub max_input_chars: Option<i32>,
    pub concurrency: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct AiProviderTest {
    pub ok: bool,
    pub message: String,
}

/// Whether documents are being analysed, and how far along the caller's are.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema, TS)]
#[ts(export)]
pub struct AnalysisStatus {
    /// Name of the active provider's model; null when analysis is off.
    pub model: Option<String>,
    pub auto_analyze: bool,
    pub pending: i64,
    pub processing: i64,
    pub completed: i64,
    pub failed: i64,
    /// Documents with extracted text that were never analysed.
    pub never_analyzed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct QueuedAnalysis {
    pub queued: i64,
}

fn yes() -> bool {
    true
}
