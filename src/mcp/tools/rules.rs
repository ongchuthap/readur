//! Rule tools: what is done by itself to documents that match a filter. Same rules as
//! `/api/rules`.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{groups::GroupIdParams, knowledge::failure};
use crate::{
    mcp::{format, ReadurMcp},
    models::{
        rule::{CreateRule, Rule, RuleActions, UpdateRule},
        saved_filter::SavedQuery,
    },
    services::rules as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveRuleParams {
    /// Change this rule (from list_rules). Omit to make a new one.
    pub id: Option<Uuid>,
    /// Name of the rule, unique. Required for a new one.
    pub name: Option<String>,
    /// The documents it is for. Required for a new one.
    pub query: Option<SavedQuery>,
    /// What it does to them. Required for a new one; replaces all actions of an existing one.
    pub actions: Option<RuleActions>,
    /// Also for documents added before the rule (default: only new ones).
    pub existing: Option<bool>,
    /// False switches it off.
    pub enabled: Option<bool>,
}

#[derive(Serialize)]
struct RuleList {
    rules: Vec<Rule>,
}

fn line(rule: &Rule) -> String {
    let state = match (rule.running, rule.enabled) {
        (true, _) => "running",
        (false, true) => "on",
        (false, false) => "off",
    };
    format!(
        "- {} ({state}, applied to {} documents, ID: {})",
        rule.name, rule.applied_count, rule.id
    )
}

#[tool_router(router = rules_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "List your rules with IDs: which documents each is for, what it does to them and how many it was applied to. A rule adds labels, files in groups, renames or notifies by itself, once for each document that matches.",
        annotations(title = "List Rules", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_rules(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let rules = self.state.db.list_rules(user.id).await;
        let rules = rules.map_err(|e| format::internal("list the rules", e))?;
        let mut text: Vec<String> = rules.iter().map(line).collect();
        if text.is_empty() {
            text.push("No rules yet.".into());
        }
        format::text_and_json(text.join("\n"), &RuleList { rules })
    }

    #[tool(
        description = "Make a rule, or change one that exists. Its query takes the same filters as save_filter; due_within_days with notify makes a reminder. It is applied in the background to each document that matches, once, after the document was read.",
        annotations(
            title = "Save Rule",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn save_rule(
        &self,
        Parameters(p): Parameters<SaveRuleParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let SaveRuleParams {
            id,
            name,
            query,
            actions,
            existing,
            enabled,
        } = p;
        let saved = match (id, name, query, actions) {
            (Some(id), name, query, actions) => {
                let change = UpdateRule {
                    name,
                    query,
                    actions,
                    existing,
                    enabled,
                };
                service::update(&self.state, user, id, change).await
            }
            (None, Some(name), Some(query), Some(actions)) => {
                let new = CreateRule {
                    name,
                    query,
                    actions,
                    existing,
                    enabled,
                };
                service::create(&self.state, user, new).await
            }
            _ => {
                return Ok(format::tool_error(
                    "A new rule needs a name, a query and actions",
                ))
            }
        };
        match saved {
            Ok(rule) => format::text_and_json(format!("Saved.\n{}", line(&rule)), &rule),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Have a rule go through every document that matches now, old ones and those it was already applied to included. Labels somebody took off and names somebody gave are kept.",
        annotations(
            title = "Run Rule",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn run_rule(
        &self,
        Parameters(p): Parameters<GroupIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::run_again(&self.state, user, p.id).await {
            Ok(rule) => format::text_and_json(
                format!(
                    "Going through the matching documents in the background.\n{}",
                    line(&rule)
                ),
                &rule,
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Forget a rule. What it did to documents stays.",
        annotations(
            title = "Delete Rule",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn delete_rule(
        &self,
        Parameters(p): Parameters<GroupIdParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let deleted = self.state.db.delete_rule(user.id, p.id).await;
        if deleted.map_err(|e| format::internal("delete the rule", e))? {
            format::text_and_json(
                "Rule deleted.".to_string(),
                &serde_json::json!({ "deleted": p.id }),
            )
        } else {
            Ok(format::tool_error(format!("Rule {} not found.", p.id)))
        }
    }
}
