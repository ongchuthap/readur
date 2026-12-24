//! The model that learns the user's labels: what it knows, what it says of a document, and
//! learning itself in the background. Shared by the REST routes and the MCP tools.

pub mod worker;

use std::collections::HashMap;

use uuid::Uuid;

use super::knowledge::internal;
use crate::{
    db::Database,
    errors::ApiError,
    learning::{
        labels::{Tested, Trust, LEAST_EXAMPLES},
        model::{Judged, Model},
    },
    models::label_learning::{LabelLearning, LabelMode, LabelSuggestions, LearnedLabel},
    AppState,
};

/// What was learned from the user's labels and how well.
pub async fn status(state: &AppState, user_id: Uuid) -> Result<LabelLearning, ApiError> {
    let failed = |e| internal("load what was learned of your labels", e);
    let learned = state.db.label_learning(user_id).await.map_err(failed)?;
    let labels = state.db.label_examples(user_id).await.map_err(failed)?;
    let mut tested: HashMap<Uuid, Tested> = learned
        .as_ref()
        .and_then(|l| l.report.as_ref())
        .map(|report| report.iter().map(|t| (t.label_id, t.clone())).collect())
        .unwrap_or_default();
    let labels = labels.into_iter().map(|label| {
        let tested = tested.remove(&label.id);
        LearnedLabel {
            label_id: label.id,
            name: label.name,
            color: label.color,
            examples: label.examples,
            trust: tested.as_ref().map_or(Trust::TooFew, |t| t.trust),
            precision: tested.as_ref().and_then(|t| t.precision),
            recall: tested.as_ref().and_then(|t| t.recall),
            others: tested.map_or(0, |t| t.others),
        }
    });
    let labels = labels.collect();
    Ok(LabelLearning {
        mode: learned
            .as_ref()
            .map_or(LabelMode::Suggest, |l| LabelMode::parse(&l.mode)),
        learning: learned.as_ref().is_some_and(|l| l.learning),
        trained_at: learned.as_ref().and_then(|l| l.trained_at),
        documents: learned.as_ref().map_or(0, |l| l.documents),
        took_ms: learned.as_ref().and_then(|l| l.took_ms),
        least_examples: LEAST_EXAMPLES,
        labels,
    })
}

pub async fn set_mode(
    state: &AppState,
    user_id: Uuid,
    mode: LabelMode,
) -> Result<LabelLearning, ApiError> {
    let set = state.db.set_label_mode(user_id, mode).await;
    set.map_err(|e| internal("save how labels are suggested", e))?;
    status(state, user_id).await
}

/// Has the model learn again in the background.
pub async fn learn_again(state: &AppState, user_id: Uuid) -> Result<LabelLearning, ApiError> {
    let failed = |e| internal("start learning your labels", e);
    if state.db.label_mode(user_id).await.map_err(failed)? == LabelMode::Off {
        return Err(ApiError::Conflict {
            message: "Label suggestions are switched off".into(),
        });
    }
    state
        .db
        .want_label_learning(user_id)
        .await
        .map_err(failed)?;
    status(state, user_id).await
}

/// The labels the user has not decided on for one of their documents, or a 404.
pub async fn suggestions(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
) -> Result<LabelSuggestions, ApiError> {
    let failed = |e| internal("suggest labels", e);
    let owned = state.db.user_owns_document(document_id, user_id).await;
    if !owned.map_err(failed)? {
        return Err(ApiError::NotFound);
    }
    let mode = state.db.label_mode(user_id).await.map_err(failed)?;
    let judged = match mode {
        LabelMode::Off => Vec::new(),
        _ => judge(&state.db, user_id, document_id)
            .await
            .map_err(failed)?,
    };
    let open = state
        .db
        .open_label_suggestions(user_id, document_id, &judged)
        .await;
    Ok(LabelSuggestions {
        document_id,
        mode,
        suggestions: open.map_err(failed)?,
    })
}

/// Remembers that a label does not belong on a document.
pub async fn refuse(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
    label_id: Uuid,
) -> Result<(), ApiError> {
    let refused = state.db.refuse_label(user_id, document_id, label_id).await;
    match refused.map_err(|e| internal("refuse the label", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}

/// The labels the model would give a document. None when it has learned nothing yet or the
/// document has no text.
async fn judge(db: &Database, user_id: Uuid, document_id: Uuid) -> anyhow::Result<Vec<Judged>> {
    let Some(bytes) = db.label_model(user_id).await? else {
        return Ok(Vec::new());
    };
    let papers = db.label_papers(user_id, &[document_id]).await?;
    let Some((_, paper)) = papers.into_iter().next() else {
        return Ok(Vec::new());
    };
    let judged = tokio::task::spawn_blocking(move || {
        Model::from_bytes(&bytes).map_or_else(Vec::new, |model| model.suggest(&paper))
    });
    Ok(judged.await?)
}
