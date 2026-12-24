//! Similar documents and papers stored twice. Same rules as `/api/documents/{id}/similar`.

use http::request::Parts;
use rmcp::{
    handler::server::{tool::Extension, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_router, ErrorData as McpError,
};
use serde::Deserialize;
use uuid::Uuid;

use super::knowledge::failure;
use crate::{
    mcp::{format, ReadurMcp},
    models::likeness::{DocumentBrief, PairDecision, SimilarDocument},
    services::likeness as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SimilarParams {
    /// ID of the document.
    pub document_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NearDuplicatesParams {
    /// Maximum number of pairs to return (default 25, max 100).
    pub limit: Option<u32>,
    /// Number of pairs to skip, for paging (default 0).
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecidePairParams {
    /// One document of the pair.
    pub first_id: Uuid,
    /// The other document of the pair.
    pub second_id: Uuid,
    /// same: one paper stored twice. different: two papers.
    pub decision: PairDecision,
}

fn brief(d: &DocumentBrief) -> String {
    let date = d.document_date.map(|day| day.to_string());
    let facts = [d.document_type.clone(), d.correspondent.clone(), date];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    match facts.is_empty() {
        true => format!("{} (ID: {})", d.name, d.id),
        false => format!("{} ({}, ID: {})", d.name, facts.join(", "), d.id),
    }
}

fn line(s: &SimilarDocument) -> String {
    format!("- {}, {:.0}% alike", brief(&s.document), s.likeness * 100.0)
}

#[tool_router(router = likeness_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "The ten documents most like one of yours by what they say, for \"show me others like this\". Also tells which documents may be the same paper, scanned or saved a second time. Documents already linked with it are left out.",
        annotations(
            title = "Find Similar Documents",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn find_similar_documents(
        &self,
        Parameters(p): Parameters<SimilarParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let found =
            service::similar(&self.state, user.id, p.document_id, service::MOST_SIMILAR).await;
        let found = match found {
            Ok(found) => found,
            Err(e) => return failure(e),
        };
        let mut text = Vec::new();
        if !found.same_paper.is_empty() {
            text.push("May be the same paper:".to_string());
            text.extend(found.same_paper.iter().map(line));
        }
        if !found.similar.is_empty() {
            text.push("Similar:".to_string());
            text.extend(found.similar.iter().map(line));
        }
        if !found.ready {
            text.push("The document has not been compared yet; try again in a while.".into());
        } else if text.is_empty() {
            text.push("No similar documents.".into());
        }
        format::text_and_json(text.join("\n"), &found)
    }

    #[tool(
        description = "Pairs of your documents that may be one paper stored twice: scanned again, or a scan and the file it came from. Nobody has decided on them yet. Bills or decisions of one form with other numbers are not listed.",
        annotations(
            title = "List Near Duplicates",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_near_duplicates(
        &self,
        Parameters(p): Parameters<NearDuplicatesParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let (limit, offset) = (p.limit.unwrap_or(25).clamp(1, 100), p.offset.unwrap_or(0));
        let found =
            service::near_duplicates(&self.state, user.id, limit.into(), offset.into()).await;
        let found = match found {
            Ok(found) => found,
            Err(e) => return failure(e),
        };
        let mut text = vec![format!("{} pairs.", found.total)];
        for pair in &found.pairs {
            text.push(format!(
                "- {}\n  {}",
                brief(&pair.first),
                brief(&pair.second)
            ));
        }
        if found.pending > 0 {
            text.push(format!(
                "{} documents are still to be compared.",
                found.pending
            ));
        }
        format::text_and_json(text.join("\n"), &found)
    }

    #[tool(
        description = "Remember what the user said of a pair from list_near_duplicates: the same paper, or two different ones. It is not asked about again. Nothing is deleted. Decide only what the user told you.",
        annotations(
            title = "Decide Near Duplicate",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn decide_near_duplicate(
        &self,
        Parameters(p): Parameters<DecidePairParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        let decided =
            service::decide(&self.state, user.id, p.first_id, p.second_id, p.decision).await;
        match decided {
            Ok(()) => format::text_and_json(
                format!("Remembered as {}.", p.decision.as_str()),
                &serde_json::json!({ "first_id": p.first_id, "second_id": p.second_id, "decision": p.decision }),
            ),
            Err(e) => failure(e),
        }
    }
}
