//! Rules for groups, document metadata, links and analysis, shared by the REST routes and the
//! MCP tools.

use uuid::Uuid;

use crate::{
    db::{groups::GroupWrite, knowledge::LinkOutcome},
    errors::ApiError,
    knowledge::naming,
    models::knowledge::{DocumentGroup, DocumentKnowledge, UpdateDocumentProfile, MAX_NAME_CHARS},
    utils::bounds::check_text,
    AppState,
};

const MAX_FIELD_CHARS: usize = 500;
const MAX_SUMMARY_CHARS: usize = 10_000;
/// Largest custom metadata of one document, as JSON.
const MAX_CUSTOM_BYTES: usize = 64 * 1024;

pub fn internal(action: &str, error: impl std::fmt::Display) -> ApiError {
    tracing::error!("Failed to {action}: {error:#}");
    ApiError::InternalServerError {
        message: format!("failed to {action}"),
    }
}

pub fn bad_request(message: impl Into<String>) -> ApiError {
    ApiError::BadRequest {
        message: message.into(),
    }
}

/// A group name as stored: trimmed, not blank, on one line.
pub fn group_name(name: &str) -> Result<String, String> {
    one_line_name(name, "group")
}

/// The name of a `thing` as stored: trimmed, not blank, on one line.
pub fn one_line_name(name: &str, thing: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("The {thing} needs a name"));
    }
    if !check_text(name, MAX_NAME_CHARS) || name.contains(['\n', '\r', '\t']) {
        return Err(format!(
            "A {thing} name is one line of at most {MAX_NAME_CHARS} characters"
        ));
    }
    Ok(name.to_string())
}

/// Why a group was not saved, in words for the caller; `Ok` holds the saved group.
pub fn saved_group(outcome: GroupWrite) -> Result<DocumentGroup, ApiError> {
    match outcome {
        GroupWrite::Saved(group) => Ok(group),
        GroupWrite::GroupNotFound => Err(ApiError::NotFound),
        GroupWrite::ParentNotFound => Err(bad_request("The parent group does not exist")),
        GroupWrite::NameTaken => Err(ApiError::Conflict {
            message: "A group with this name already exists here".into(),
        }),
        GroupWrite::WouldLoop => Err(bad_request("A group cannot be moved into itself")),
        GroupWrite::TooDeep => Err(bad_request("Groups are nested too deeply")),
    }
}

/// Everything known about the user's document, or a 404.
pub async fn load(
    state: &AppState,
    document_id: Uuid,
    user_id: Uuid,
) -> Result<DocumentKnowledge, ApiError> {
    let found = state.db.document_knowledge(document_id, user_id).await;
    found
        .map_err(|e| internal("load the document's metadata", e))?
        .ok_or(ApiError::NotFound)
}

/// Checks and applies hand-made changes to a document's name and metadata.
pub async fn apply_changes(
    state: &AppState,
    document_id: Uuid,
    user_id: Uuid,
    mut changes: UpdateDocumentProfile,
) -> Result<DocumentKnowledge, ApiError> {
    let current = load(state, document_id, user_id).await?;
    let fields = [
        ("summary", &mut changes.summary, MAX_SUMMARY_CHARS),
        ("document_type", &mut changes.document_type, MAX_FIELD_CHARS),
        ("correspondent", &mut changes.correspondent, MAX_FIELD_CHARS),
        ("language", &mut changes.language, MAX_FIELD_CHARS),
        (
            "document_number",
            &mut changes.document_number,
            MAX_FIELD_CHARS,
        ),
        ("signer", &mut changes.signer, MAX_FIELD_CHARS),
    ];
    for (field, change, max) in fields {
        let Some(value) = change else { continue };
        // A blank value clears the field, as null does.
        *value = value
            .take()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        if value.as_deref().is_some_and(|v| !check_text(v, max)) {
            return Err(bad_request(format!(
                "{field} is longer than {max} characters"
            )));
        }
    }
    if let Some(custom) = &changes.custom_metadata {
        check_custom_metadata(&current.profile.custom_metadata, custom)?;
    }
    let name = match changes.name.as_deref() {
        Some(wanted) => Some(
            naming::document_name(wanted, &current.profile.name)
                .ok_or_else(|| bad_request("The document needs a name"))?,
        ),
        None => None,
    };
    state
        .db
        .update_document_profile(document_id, user_id, name.as_deref(), &changes)
        .await
        .map_err(|e| internal("save the document's metadata", e))?;
    load(state, document_id, user_id).await
}

fn check_custom_metadata(
    current: &serde_json::Value,
    added: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), ApiError> {
    let text = serde_json::Value::Object(added.clone()).to_string();
    if text.contains("\\u0000") {
        return Err(bad_request("Custom metadata cannot hold NUL characters"));
    }
    if text.len() + current.to_string().len() > MAX_CUSTOM_BYTES {
        return Err(bad_request(
            "Custom metadata is limited to 64 KiB per document",
        ));
    }
    Ok(())
}

/// Queues the user's document for analysis.
pub async fn queue_analysis(
    state: &AppState,
    document_id: Uuid,
    user_id: Uuid,
) -> Result<(), ApiError> {
    let conflict = |message: &str| ApiError::Conflict {
        message: message.into(),
    };
    let provider = state.db.active_ai_provider().await;
    if provider
        .map_err(|e| internal("load the AI provider", e))?
        .is_none()
    {
        return Err(conflict(
            "No AI provider is active; an admin can set one up in Settings",
        ));
    }
    load(state, document_id, user_id).await?;
    let queued = state.db.enqueue_analysis(document_id, user_id).await;
    if queued.map_err(|e| internal("queue the analysis", e))? {
        return Ok(());
    }
    Err(conflict(
        "The document has no text yet, or is being analysed right now",
    ))
}

/// Links two of the user's documents.
pub async fn link(
    state: &AppState,
    user_id: Uuid,
    source_id: Uuid,
    target_id: Uuid,
    reason: Option<&str>,
) -> Result<Uuid, ApiError> {
    if source_id == target_id {
        return Err(bad_request("A document cannot be linked to itself"));
    }
    let reason = reason.map(str::trim).filter(|r| !r.is_empty());
    if reason.is_some_and(|r| !check_text(r, MAX_FIELD_CHARS)) {
        return Err(bad_request(format!(
            "The reason is longer than {MAX_FIELD_CHARS} characters"
        )));
    }
    let outcome = state
        .db
        .link_documents(user_id, source_id, target_id, reason)
        .await;
    match outcome.map_err(|e| internal("link the documents", e))? {
        LinkOutcome::Linked(id) => Ok(id),
        LinkOutcome::DocumentNotFound => Err(ApiError::NotFound),
    }
}
