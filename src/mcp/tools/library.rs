//! Library check tools: whether every stored file is there and undamaged. Same rules as
//! `/api/library`.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::{Deserialize, Serialize};

use super::knowledge::failure;
use crate::{
    mcp::{format, ReadurMcp},
    models::{
        library_check::{FindingKind, LibraryCheck, LibraryFinding, LibraryFindings},
        UserRole,
    },
    services::library_check as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckLibraryParams {
    /// Also read files kept in a bucket instead of only looking them up; it transfers the whole
    /// library. Files on the server's disk are always read.
    pub read_everything: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetLibraryCheckParams {
    /// List only findings of this kind.
    pub kind: Option<FindingKind>,
    /// Maximum number of findings to return (default 25, max 100).
    pub limit: Option<u32>,
    /// Number of findings to skip, for paging (default 0).
    pub offset: Option<u32>,
}

#[derive(Serialize)]
struct CheckAndFindings {
    #[serde(flatten)]
    check: LibraryCheck,
    #[serde(flatten)]
    found: LibraryFindings,
}

fn line(finding: &LibraryFinding) -> String {
    let document = match finding.document_id {
        Some(id) => format!(", document ID: {id}"),
        None => String::new(),
    };
    format!("- {}: {}{document}", finding.kind.as_str(), finding.name)
}

fn summary(check: &LibraryCheck) -> String {
    let run = match &check.run {
        None => "The library was never checked.".to_string(),
        Some(run) if run.state == "running" => format!(
            "A check is running: {} of {} files.",
            run.files_checked, run.files_total
        ),
        Some(run) => format!(
            "The last check, of {} files, {} (started {}).",
            run.files_checked,
            run.state,
            format::date(run.started_at)
        ),
    };
    format!(
        "{run} Missing files: {}. Damaged: {}. Left over: {}.",
        check.missing, check.damaged, check.left_over
    )
}

#[tool_router(router = library_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Start a check of every stored file: whether it is there and undamaged, and which files belong to no document. It runs in the background, changes no documents and can take hours; get_library_check tells how far it is and what it found. Admins only.",
        annotations(
            title = "Check Library",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn check_library(
        &self,
        Parameters(p): Parameters<CheckLibraryParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        if user.role != UserRole::Admin {
            return Ok(format::tool_error("Only an admin can check the library."));
        }
        match service::start(&self.state, p.read_everything.unwrap_or(false)).await {
            Ok(run) => format::text_and_json(
                format!("Checking {} files in the background.", run.files_total),
                &run,
            ),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "The last check of the stored files, or the one running, and the files that are missing or damaged now, with their documents. Admins also see files left over that belong to no document.",
        annotations(
            title = "Get Library Check",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_library_check(
        &self,
        Parameters(p): Parameters<GetLibraryCheckParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let (limit, offset) = (p.limit.unwrap_or(25).clamp(1, 100), p.offset.unwrap_or(0));
        let check = match service::status(&self.state, user).await {
            Ok(check) => check,
            Err(e) => return failure(e),
        };
        let found = service::findings(&self.state, user, p.kind, limit.into(), offset.into()).await;
        let found = match found {
            Ok(found) => found,
            Err(e) => return failure(e),
        };
        let mut text = vec![summary(&check)];
        text.extend(found.findings.iter().map(line));
        format::text_and_json(text.join("\n"), &CheckAndFindings { check, found })
    }
}
