//! Tools for accounts with services: Zalo, Facebook, banks, public services.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use super::{knowledge::failure, parties::describe_fact};
use crate::{
    mcp::{format, ReadurMcp},
    models::parties::PartyFact,
    parties::services as known,
    services::parties as service,
};

/// Services listed without a query; the rest are found by name.
const MAX_SERVICES: usize = 60;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FindServicesParams {
    /// Part of a service's name, e.g. "vietcom" or "điện". Without it, the common ones.
    pub query: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecogniseAccountParams {
    /// A link, the text of a payment code, or a service's name beside a number or user name.
    pub text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountsOfContactParams {
    /// Fact ID of the phone number or email.
    pub fact_id: Uuid,
    /// Show hidden accounts too. Only when the task needs them.
    #[serde(default)]
    pub reveal: bool,
}

/// What an account says beside its value: the service, the plain identifier, its page, its
/// details and what opens it.
pub(super) fn account_parts(f: &PartyFact) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(service) = f.service.as_deref().and_then(known::service) {
        parts.push(format!("service {}", service.name));
    }
    let identifier = f.identifier.as_ref().filter(|i| **i != f.value);
    parts.extend(identifier.map(|i| format!("known as {i}")));
    parts.extend(f.url.clone().filter(|url| *url != f.value));
    let details = f.details.as_ref().map(serde_json::to_value);
    if let Some(Ok(serde_json::Value::Object(details))) = details {
        let said = details
            .iter()
            .filter_map(|(name, value)| Some((name.replace('_', " "), value.as_str()?)));
        parts.extend(said.map(|(name, value)| format!("{name}: {value}")));
    }
    parts.extend(f.logins.iter().map(|l| {
        let role = l.role.as_str().replace('_', " ");
        format!("{role} with {} (fact ID: {})", l.value, l.fact_id)
    }));
    parts
}

#[tool_router(router = accounts_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Services an account of a person or organisation can be with, with their keys: messaging, social networks, banks, public services, electricity, schools. Without a query, the common ones.",
        annotations(
            title = "Find Account Services",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn find_account_services(
        &self,
        Parameters(p): Parameters<FindServicesParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        Self::caller(&parts)?;
        let asked = p.query.as_deref().is_some_and(|q| !q.trim().is_empty());
        let mut found = service::services(p.query.as_deref()).services;
        found.retain(|s| asked || s.common);
        let total = found.len();
        found.truncate(MAX_SERVICES);
        let mut out = format!("{total} services");
        for s in &found {
            let closed = if s.closed { ", no longer runs" } else { "" };
            out.push_str(&format!(
                "\n- {}: {} ({}{closed}); {}",
                s.key, s.name, s.category, s.hint
            ));
        }
        format::text_and_json(
            out,
            &serde_json::json!({ "total": total, "services": found }),
        )
    }

    #[tool(
        description = "Read a pasted link, payment code (VietQR text) or line such as \"Zalo 0900 000 001\": which service and account it is. Nothing is stored and no link is opened.",
        annotations(
            title = "Recognise Account",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn recognise_account(
        &self,
        Parameters(p): Parameters<RecogniseAccountParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        Self::caller(&parts)?;
        match service::recognise(&p.text) {
            Ok(r) => {
                let out = match (&r.service, &r.identifier) {
                    (Some(service), Some(identifier)) => format!("{service}: {identifier}"),
                    (Some(service), None) => format!("{service}, but no account in it"),
                    (None, _) => "No service is recognised".to_string(),
                };
                format::text_and_json(out, &r)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Every account that is opened with a recorded phone number or email, or known by it: what to move before a SIM card or mailbox is given up. Hidden accounts are only counted unless reveal is true.",
        annotations(
            title = "List Accounts of a Phone or Email",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_accounts_of_contact(
        &self,
        Parameters(p): Parameters<AccountsOfContactParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::accounts_opened_with(&self.state, user.id, p.fact_id, p.reveal).await {
            Ok(found) => {
                let mut out = format!("{} accounts", found.accounts.len());
                for a in &found.accounts {
                    out.push_str(&format!(
                        "\n- {}: {}",
                        a.account.party.name,
                        describe_fact(&a.account)
                    ));
                }
                if found.hidden > 0 {
                    out.push_str(&format!("\n{} more are hidden", found.hidden));
                }
                format::text_and_json(out, &found)
            }
            Err(e) => failure(e),
        }
    }
}
