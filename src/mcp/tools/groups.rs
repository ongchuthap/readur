//! Group tools: the tree of groups and the shortcuts to documents in it. Same rules as
//! `/api/groups`.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::knowledge::failure;
use crate::{
    mcp::{format, ReadurMcp},
    models::knowledge::DocumentGroup,
    services::knowledge::{group_name, saved_group},
    utils::bounds::MAX_BULK_IDS,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateGroupParams {
    /// Name of the group, unique among its siblings.
    pub name: String,
    /// ID of the group to nest it in. Omit for a top-level group.
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateGroupParams {
    /// ID of the group (from list_groups).
    pub id: Uuid,
    /// New name.
    pub name: Option<String>,
    /// ID of the group to move it into.
    pub parent_id: Option<Uuid>,
    /// Move the group to the top level. Cannot be combined with parent_id.
    #[serde(default)]
    pub move_to_top_level: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupIdParams {
    /// ID of the group (from list_groups).
    pub id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddToGroupParams {
    /// ID of the group (from list_groups).
    pub group_id: Uuid,
    /// IDs of the documents to file there, at most 1000.
    pub document_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveFromGroupParams {
    /// ID of the group.
    pub group_id: Uuid,
    /// ID of the document.
    pub document_id: Uuid,
}

#[derive(Serialize)]
struct GroupList {
    groups: Vec<DocumentGroup>,
}

/// The groups as an indented tree, one per line.
fn tree(groups: &[DocumentGroup], parent: Option<Uuid>, depth: usize, out: &mut String) {
    for g in groups.iter().filter(|g| g.parent_id == parent) {
        let indent = "  ".repeat(depth);
        out.push_str(&format!(
            "{indent}- {} ({} documents, ID: {})\n",
            g.name, g.document_count, g.id
        ));
        tree(groups, Some(g.id), depth + 1, out);
    }
}

#[tool_router(router = groups_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "List all your groups as a tree, with IDs and how many documents each holds directly. A group holds shortcuts: the same document can be in several groups while existing only once. To see a group's documents, call enhanced_search or search_documents with an empty query and group_ids.",
        annotations(title = "List Groups", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_groups(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let groups = self.state.db.list_groups(user.id).await;
        let groups = groups.map_err(|e| format::internal("list groups", e))?;
        let mut text = String::new();
        tree(&groups, None, 0, &mut text);
        if text.is_empty() {
            text.push_str("No groups yet.");
        }
        format::text_and_json(text, &GroupList { groups })
    }

    #[tool(
        description = "Create a group to file documents in, at the top level or nested in another group.",
        annotations(
            title = "Create Group",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_group(
        &self,
        Parameters(p): Parameters<CreateGroupParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let name = match group_name(&p.name) {
            Ok(name) => name,
            Err(why) => return Ok(format::tool_error(why)),
        };
        let outcome = self
            .state
            .db
            .create_group(user.id, &name, p.parent_id)
            .await;
        match saved_group(outcome.map_err(|e| format::internal("create group", e))?) {
            Ok(g) => format::text_and_json(format!("Group {} created (ID: {}).", g.name, g.id), &g),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Rename a group and/or move it, with everything nested in it, into another group or to the top level.",
        annotations(
            title = "Update Group",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn update_group(
        &self,
        Parameters(p): Parameters<UpdateGroupParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let name = match p.name.as_deref().map(group_name).transpose() {
            Ok(name) => name,
            Err(why) => return Ok(format::tool_error(why)),
        };
        let parent = match (p.parent_id, p.move_to_top_level) {
            (Some(_), true) => {
                return Ok(format::tool_error(
                    "Pass either parent_id or move_to_top_level, not both.",
                ))
            }
            (Some(id), false) => Some(Some(id)),
            (None, true) => Some(None),
            (None, false) => None,
        };
        let outcome = self
            .state
            .db
            .update_group(user.id, p.id, name.as_deref(), parent)
            .await;
        match saved_group(outcome.map_err(|e| format::internal("update group", e))?) {
            Ok(g) => format::text_and_json(format!("Group {} updated (ID: {}).", g.name, g.id), &g),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Delete a group and every group nested in it. The documents filed there are kept; only their shortcuts go.",
        annotations(
            title = "Delete Group",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn delete_group(
        &self,
        Parameters(p): Parameters<GroupIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let deleted = self.state.db.delete_group(user.id, p.id).await;
        if !deleted.map_err(|e| format::internal("delete group", e))? {
            return Ok(format::tool_error(format!("Group {} not found.", p.id)));
        }
        format::text_and_json(
            format!("Group {} deleted; its documents are kept.", p.id),
            &serde_json::json!({ "id": p.id, "deleted": true }),
        )
    }

    #[tool(
        description = "File documents in a group by adding shortcuts to them. The documents are not copied or moved, and stay in any other group they are in.",
        annotations(
            title = "Add Documents to Group",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn add_documents_to_group(
        &self,
        Parameters(p): Parameters<AddToGroupParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        if p.document_ids.len() > MAX_BULK_IDS {
            return Ok(format::tool_error(format!(
                "At most {MAX_BULK_IDS} documents at a time."
            )));
        }
        let added = self
            .state
            .db
            .add_documents_to_group(user.id, p.group_id, &p.document_ids)
            .await;
        let Some(added) = added.map_err(|e| format::internal("add documents to group", e))? else {
            return Ok(format::tool_error(format!(
                "Group {} not found.",
                p.group_id
            )));
        };
        format::text_and_json(
            format!(
                "{added} of {} documents added to the group; the rest were already there or do not exist.",
                p.document_ids.len()
            ),
            &serde_json::json!({ "group_id": p.group_id, "added": added }),
        )
    }

    #[tool(
        description = "Take a document out of a group. Only the shortcut is removed; the document and its other shortcuts stay.",
        annotations(
            title = "Remove Document from Group",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn remove_document_from_group(
        &self,
        Parameters(p): Parameters<RemoveFromGroupParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let removed = self
            .state
            .db
            .remove_document_from_group(user.id, p.group_id, p.document_id)
            .await;
        if !removed.map_err(|e| format::internal("remove document from group", e))? {
            return Ok(format::tool_error("The group does not hold that document."));
        }
        format::text_and_json(
            format!("Document {} removed from the group.", p.document_id),
            &serde_json::json!({ "group_id": p.group_id, "document_id": p.document_id, "removed": true }),
        )
    }
}
