//! Saved filter tools: groups that fill themselves. Same rules as `/api/saved-filters`.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{groups::GroupIdParams, knowledge::failure, search::format_results};
use crate::{
    mcp::{format, ReadurMcp},
    models::saved_filter::{CreateSavedFilter, SavedFilter, SavedQuery, UpdateSavedFilter},
    services::saved_filters as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveFilterParams {
    /// Change this saved filter (from list_saved_filters). Omit to save a new one.
    pub id: Option<Uuid>,
    /// Name of the filter, unique. Required for a new one.
    pub name: Option<String>,
    /// What it finds. Required for a new one; replaces the whole filter of an existing one.
    pub query: Option<SavedQuery>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenFilterParams {
    /// ID of the saved filter (from list_saved_filters).
    pub id: Uuid,
    /// Maximum number of documents to return (default 25, max 100).
    pub limit: Option<u32>,
    /// Number of documents to skip, for paging (default 0).
    pub offset: Option<u32>,
}

#[derive(Serialize)]
struct FilterList {
    saved_filters: Vec<SavedFilter>,
}

fn line(filter: &SavedFilter) -> String {
    let count = match filter.document_count {
        Some(count) => format!("{count} documents"),
        None => "not counted".to_string(),
    };
    format!("- {} ({count}, ID: {})", filter.name, filter.id)
}

#[tool_router(router = saved_filters_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "List your saved filters with IDs, what each finds and how many documents match now. A saved filter is a group that fills itself: a new document is in it as soon as it matches. Use open_saved_filter to see its documents.",
        annotations(
            title = "List Saved Filters",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_saved_filters(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let saved_filters = match service::list(&self.state, user).await {
            Ok(filters) => filters,
            Err(e) => return failure(e),
        };
        let mut text: Vec<String> = saved_filters.iter().map(line).collect();
        if text.is_empty() {
            text.push("No saved filters yet.".into());
        }
        format::text_and_json(text.join("\n"), &FilterList { saved_filters })
    }

    #[tool(
        description = "The documents a saved filter finds now, in the filter's order.",
        annotations(
            title = "Open Saved Filter",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn open_saved_filter(
        &self,
        Parameters(p): Parameters<OpenFilterParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let (limit, offset) = (p.limit.unwrap_or(25).clamp(1, 100), p.offset.unwrap_or(0));
        let found = service::documents(&self.state, user, p.id, limit.into(), offset.into()).await;
        match found {
            Ok((request, found)) => {
                format::text_and_json(format_results("Saved filter", &request, &found), &found)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Save a filter under a name, or rename or change one that exists. Its query takes the same filters as search_documents, plus text to search for, a sort order, and added_within_days and dated_within_days for a window that moves with today.",
        annotations(
            title = "Save Filter",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn save_filter(
        &self,
        Parameters(p): Parameters<SaveFilterParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let SaveFilterParams { id, name, query } = p;
        let saved = match (id, name, query) {
            (Some(id), name, query) => {
                service::update(&self.state, user, id, UpdateSavedFilter { name, query }).await
            }
            (None, Some(name), Some(query)) => {
                service::create(&self.state, user, CreateSavedFilter { name, query }).await
            }
            _ => return Ok(format::tool_error("A new filter needs a name and a query")),
        };
        match saved {
            Ok(filter) => format::text_and_json(format!("Saved.\n{}", line(&filter)), &filter),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Forget a saved filter. The documents it finds are not touched.",
        annotations(
            title = "Delete Saved Filter",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn delete_saved_filter(
        &self,
        Parameters(p): Parameters<GroupIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let deleted = self.state.db.delete_saved_filter(user.id, p.id).await;
        if deleted.map_err(|e| format::internal("delete the filter", e))? {
            format::text_and_json(
                "Saved filter deleted.".to_string(),
                &serde_json::json!({ "deleted": p.id }),
            )
        } else {
            Ok(format::tool_error(format!(
                "Saved filter {} not found.",
                p.id
            )))
        }
    }
}
