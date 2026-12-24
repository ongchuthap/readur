//! Tools for document names, metadata, links and analysis. They run the checks of
//! `services/knowledge.rs`, as `/api/knowledge` does.

use chrono::NaiveDate;
use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    errors::{ApiError, AppError},
    mcp::{format, when, ReadurMcp},
    models::knowledge::{DocumentKnowledge, UpdateDocumentProfile},
    services::knowledge as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeDocumentParams {
    /// ID of the document.
    pub document_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMetadataParams {
    /// ID of the document.
    pub document_id: Uuid,
    /// New file name. The extension is kept, so it may be left out.
    pub name: Option<String>,
    /// What the document says, in a few sentences. "" clears it, as for every text field here.
    pub summary: Option<String>,
    /// Kind of document, e.g. "invoice" or "contract".
    pub document_type: Option<String>,
    /// Person or organisation that issued the document.
    pub correspondent: Option<String>,
    /// The document's own number, e.g. "2258/QĐ-TTg" or an invoice number.
    pub document_number: Option<String>,
    /// Person who signed the document.
    pub signer: Option<String>,
    /// The date the document carries, as YYYY-MM-DD.
    #[serde(default, deserialize_with = "when::day")]
    #[schemars(with = "Option<String>")]
    pub document_date: Option<NaiveDate>,
    /// By when it wants something done, or the day it runs out, as YYYY-MM-DD.
    #[serde(default, deserialize_with = "when::day")]
    #[schemars(with = "Option<String>")]
    pub due_date: Option<NaiveDate>,
    /// ISO 639-1 code of the main language, e.g. "vi".
    pub language: Option<String>,
    /// Your own key/value metadata to add or change; a null value removes the key.
    pub custom_metadata: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkParams {
    /// ID of one document.
    pub document_id: Uuid,
    /// ID of the other document.
    pub target_id: Uuid,
    /// Why they belong together, e.g. "payment for this invoice".
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnlinkParams {
    /// ID of the link (from get_document_knowledge), not of a document.
    pub link_id: Uuid,
}

/// A refused request as the tool result: the caller's mistakes go to the model, server faults
/// stay in the log.
pub(crate) fn failure(error: ApiError) -> Result<CallToolResult, McpError> {
    match error {
        ApiError::InternalServerError { message } => Err(McpError::internal_error(message, None)),
        ApiError::NotFound => Ok(format::tool_error(
            "Not found among your documents, groups, people or organisations.",
        )),
        other => Ok(format::tool_error(other.user_message())),
    }
}

fn describe(k: &DocumentKnowledge) -> String {
    let p = &k.profile;
    let mut out = format!("{} (ID: {})", p.name, p.document_id);
    let mut line = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            out.push_str(&format!("\n{label}: {value}"));
        }
    };
    line("Original file name", p.source_filename.clone());
    line(
        "Suggested name",
        p.suggested_name.clone().filter(|n| *n != p.name),
    );
    line("Type", p.document_type.clone());
    line("From", p.correspondent.clone());
    line("Number", p.document_number.clone());
    line("Date", p.document_date.map(|d| d.to_string()));
    line("Due", p.due_date.map(|d| d.to_string()));
    line("Signed by", p.signer.clone());
    line("Language", p.language.clone());
    line("Summary", p.summary.clone());
    let has_custom = p.custom_metadata.as_object().is_some_and(|m| !m.is_empty());
    line(
        "Custom metadata",
        has_custom.then(|| p.custom_metadata.to_string()),
    );
    let entities: Vec<String> = k
        .entities
        .iter()
        .map(|e| format!("{} ({})", e.name, e.kind))
        .collect();
    line(
        "Mentions",
        (!entities.is_empty()).then(|| entities.join(", ")),
    );
    line("Analysis", p.analysis_status.clone());
    for l in &k.links {
        let reason = l
            .reason
            .as_deref()
            .map(|r| format!(" — {r}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "\nLinked: {} (document {}, link {}){reason}",
            l.document_name, l.document_id, l.id
        ));
    }
    out
}

#[tool_router(router = knowledge_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Get what is known about one of your documents beyond its text: name, summary, type, issuer, number, date, deadline, signer, language, custom metadata, the people, organisations and reference numbers it mentions, the documents linked to it, and the groups it is in.",
        annotations(
            title = "Get Document Knowledge",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_document_knowledge(
        &self,
        Parameters(p): Parameters<KnowledgeDocumentParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::load(&self.state, p.document_id, user.id).await {
            Ok(k) => format::text_and_json(describe(&k), &k),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Rename one of your documents or change its metadata. Only the fields you pass change, and automatic analysis will not overwrite them afterwards.",
        annotations(
            title = "Update Document Metadata",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn update_document_metadata(
        &self,
        Parameters(p): Parameters<UpdateMetadataParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let changes = UpdateDocumentProfile {
            name: p.name,
            summary: p.summary.map(Some),
            document_type: p.document_type.map(Some),
            correspondent: p.correspondent.map(Some),
            document_number: p.document_number.map(Some),
            signer: p.signer.map(Some),
            document_date: p.document_date.map(Some),
            due_date: p.due_date.map(Some),
            language: p.language.map(Some),
            custom_metadata: p.custom_metadata,
        };
        match service::apply_changes(&self.state, p.document_id, user.id, changes).await {
            Ok(k) => format::text_and_json(format!("Updated.\n\n{}", describe(&k)), &k),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Queue one of your documents for analysis by the server's AI provider, which fills in its metadata, tags and links. Runs in the background; check analysis_status with get_document_knowledge. Not needed if you can read the document yourself and call update_document_metadata.",
        annotations(
            title = "Analyze Document",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn analyze_document(
        &self,
        Parameters(p): Parameters<KnowledgeDocumentParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::queue_analysis(&self.state, p.document_id, user.id).await {
            Ok(()) => format::text_and_json(
                "Analysis queued.",
                &serde_json::json!({ "document_id": p.document_id, "status": "pending" }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Link two of your documents that belong together. The link shows on both. Linking a linked pair again updates the reason.",
        annotations(
            title = "Link Documents",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn link_documents(
        &self,
        Parameters(p): Parameters<LinkParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let reason = p.reason.as_deref();
        match service::link(&self.state, user.id, p.document_id, p.target_id, reason).await {
            Ok(id) => format::text_and_json(
                format!("Documents linked (link ID: {id})."),
                &serde_json::json!({ "link_id": id }),
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Remove a link between two documents. Automatic analysis will not link that pair again.",
        annotations(
            title = "Unlink Documents",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn unlink_documents(
        &self,
        Parameters(p): Parameters<UnlinkParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let removed = self.state.db.unlink_documents(user.id, p.link_id).await;
        if !removed.map_err(|e| format::internal("unlink documents", e))? {
            return Ok(format::tool_error(format!("Link {} not found.", p.link_id)));
        }
        format::text_and_json(
            "Link removed.",
            &serde_json::json!({ "link_id": p.link_id, "removed": true }),
        )
    }
}
