//! Trash tools: see what was deleted, bring it back, and delete it for good. Same rules as
//! `/api/trash`.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use super::{documents::DocumentIdParams, knowledge::failure};
use crate::{
    mcp::{format, ReadurMcp},
    models::trash::TrashedDocument,
    services::trash as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListTrashParams {
    /// Maximum number of documents to return (default 25, max 100).
    pub limit: Option<u32>,
    /// Number of documents to skip, for paging (default 0).
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PurgeTrashParams {
    /// IDs of the documents in the trash to delete for good (from list_trash), at most 1000.
    pub ids: Option<Vec<Uuid>>,
    /// Delete everything in your trash. Only without ids.
    pub everything: Option<bool>,
}

fn line(document: &TrashedDocument) -> String {
    format!(
        "- {} ({}, deleted {}, gone for good {}, ID: {})",
        document.name,
        format::file_size(document.file_size),
        format::date(document.deleted_at),
        format::date(document.purge_at),
        document.id
    )
}

#[tool_router(router = trash_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "List your deleted documents that can still be restored, last deleted first, with when each is deleted for good.",
        annotations(title = "List Trash", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_trash(
        &self,
        Parameters(p): Parameters<ListTrashParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let (limit, offset) = (p.limit.unwrap_or(25).clamp(1, 100), p.offset.unwrap_or(0));
        let trash = service::list(&self.state, user, false, limit.into(), offset.into()).await;
        let trash = match trash {
            Ok(trash) => trash,
            Err(e) => return failure(e),
        };
        let mut text = vec![format!("{} documents in the trash.", trash.total)];
        text.extend(trash.documents.iter().map(line));
        format::text_and_json(text.join("\n"), &trash)
    }

    #[tool(
        description = "Bring a deleted document back from the trash as it was, with its name, labels, groups, people, links and notes. Fails when the same file was added again meanwhile.",
        annotations(
            title = "Restore Document",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn restore_document(
        &self,
        Parameters(p): Parameters<DocumentIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::restore(&self.state, user, p.id).await {
            Ok(restored) => {
                format::text_and_json(format!("\"{}\" was restored.", restored.name), &restored)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Delete documents in the trash for good, with their stored files: those with the given ids, or everything in your trash. This cannot be undone.",
        annotations(
            title = "Purge Trash",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn purge_trash(
        &self,
        Parameters(p): Parameters<PurgeTrashParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let purged = match (p.ids, p.everything) {
            (Some(ids), None | Some(false)) => service::purge(&self.state, user, &ids).await,
            (None, Some(true)) => service::empty(&self.state, user, false).await,
            _ => return Ok(format::tool_error("Give either ids or everything: true")),
        };
        match purged {
            Ok(purged) => format::text_and_json(
                format!("{purged} documents were deleted for good."),
                &serde_json::json!({ "purged": purged }),
            ),
            Err(e) => failure(e),
        }
    }
}
