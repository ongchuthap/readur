//! What was learned from the user's labels. Same rules as `/api/labels/learning`.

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
    learning::labels::Trust,
    mcp::{format, ReadurMcp},
    models::label_learning::{LabelLearning, LabelMode, LabelSuggestion, LearnedLabel},
    services::label_learning as service,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SuggestLabelsParams {
    /// ID of the document.
    pub document_id: Uuid,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LearnLabelsParams {
    /// off, suggest (the user decides) or apply (new documents get the labels it is sure of).
    /// Omit to leave it as it is.
    pub mode: Option<LabelMode>,
}

fn suggestion_line(s: &LabelSuggestion) -> String {
    let state = match (s.given_by.as_deref(), s.sure) {
        (Some(by), _) => format!("already on it, given by {by}, not confirmed"),
        (None, true) => "sure".to_string(),
        (None, false) => "likely".to_string(),
    };
    let because = match s.because.is_empty() {
        true => String::new(),
        false => format!(", because of: {}", s.because.join(", ")),
    };
    format!("- {} ({state}{because}, label ID: {})", s.name, s.label_id)
}

fn learned_line(l: &LearnedLabel) -> String {
    let state = match l.trust {
        Trust::TooFew => "too few to learn from",
        Trust::Silent => "no pattern found",
        Trust::Suggests => "suggests",
        Trust::Sure => "sure enough to act",
    };
    let right = l
        .precision
        .map(|p| format!(", {:.0}% right when tested", p * 100.0));
    format!(
        "- {}: {} examples, {state}{}",
        l.name,
        l.examples,
        right.unwrap_or_default()
    )
}

fn described(status: &LabelLearning) -> String {
    let when = match (status.learning, status.trained_at) {
        (true, _) => "Learning now.".to_string(),
        (false, Some(at)) => format!("Learned from {} documents on {at}.", status.documents),
        (false, None) => "Nothing learned yet.".to_string(),
    };
    let mode = format!("Mode: {}. {when}", status.mode.as_str());
    let labels = status.labels.iter().map(learned_line);
    std::iter::once(mode)
        .chain(labels)
        .collect::<Vec<_>>()
        .join("\n")
}

#[tool_router(router = label_learning_router, vis = "pub(crate)")]
impl ReadurMcp {
    #[tool(
        description = "Labels the user would probably give a document, learned from the labels they gave others, with the words that say so. Also lists labels a machine put on the document that nobody confirmed. Give one with add_document_label. Only the user can confirm a label, in Readur itself; until then nothing is learned from it.",
        annotations(
            title = "Suggest Labels",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn suggest_labels(
        &self,
        Parameters(p): Parameters<SuggestLabelsParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::suggestions(&self.state, user.id, p.document_id).await {
            Ok(found) => {
                let mut text: Vec<String> = found.suggestions.iter().map(suggestion_line).collect();
                if text.is_empty() {
                    text.push("No labels to suggest.".into());
                }
                format::text_and_json(text.join("\n"), &found)
            }
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "How label suggestions are set and what was learned from the user's labels: examples of each label and how often the model was right when tested.",
        annotations(
            title = "Get Label Learning",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_label_learning(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        match service::status(&self.state, user.id).await {
            Ok(status) => format::text_and_json(described(&status), &status),
            Err(e) => failure(e),
        }
    }

    #[tool(
        description = "Learn the user's labels again now, in the background, and optionally change what is done with them. It also learns by itself when labels change. Takes up to a minute; get_label_learning tells when it is done.",
        annotations(
            title = "Learn Labels",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn learn_labels(
        &self,
        Parameters(p): Parameters<LearnLabelsParams>,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        let user = Self::caller(&parts)?;
        if let Some(mode) = p.mode {
            let set = service::set_mode(&self.state, user.id, mode).await;
            match set {
                Ok(status) if mode == LabelMode::Off => {
                    return format::text_and_json(described(&status), &status)
                }
                Ok(_) => {}
                Err(e) => return failure(e),
            }
        }
        match service::learn_again(&self.state, user.id).await {
            Ok(status) => format::text_and_json(described(&status), &status),
            Err(e) => failure(e),
        }
    }
}
