//! Documents like another, and papers that may be stored twice. Shared by the REST routes and
//! the MCP tools.

pub mod worker;

use uuid::Uuid;

use super::knowledge::{bad_request, internal};
use crate::{
    db::Database,
    errors::ApiError,
    learning::similar::{likeness, look_up},
    models::likeness::{NearDuplicates, PairDecision, SimilarDocuments},
    AppState,
};

/// The most similar documents listed.
pub const MOST_SIMILAR: usize = 10;
/// Less than this in common is a coincidence.
const LEAST_LIKENESS: f32 = 0.12;

/// The documents most like one of the user's, or a 404.
pub async fn similar(
    state: &AppState,
    user_id: Uuid,
    document_id: Uuid,
    limit: usize,
) -> Result<SimilarDocuments, ApiError> {
    let failed = |e| internal("find similar documents", e);
    let owned = state.db.user_owns_document(document_id, user_id).await;
    if !owned.map_err(failed)? {
        return Err(ApiError::NotFound);
    }
    let ranked = most_alike(&state.db, user_id, document_id, limit)
        .await
        .map_err(failed)?;
    let same_paper = state.db.same_papers(user_id, document_id).await;
    Ok(SimilarDocuments {
        ready: ranked.is_some(),
        similar: state
            .db
            .briefed(user_id, ranked.unwrap_or_default())
            .await
            .map_err(failed)?,
        same_paper: same_paper.map_err(failed)?,
    })
}

/// `None` while the document has not been looked at.
async fn most_alike(
    db: &Database,
    user_id: Uuid,
    document_id: Uuid,
    limit: usize,
) -> anyhow::Result<Option<Vec<(Uuid, f32)>>> {
    let Some(own) = db.telling_words(user_id, document_id).await? else {
        return Ok(None);
    };
    let frequencies = db.word_frequencies(user_id).await?;
    let rarity = frequencies.rarity();
    let own = own.weigh(&rarity);
    let words = look_up(&own, &frequencies);
    let others = db
        .documents_with_words(user_id, document_id, &words)
        .await?;
    let ranked = tokio::task::spawn_blocking(move || {
        let mut ranked: Vec<(Uuid, f32)> = others
            .iter()
            .map(|(id, other)| (*id, likeness(&own, &other.weigh(&rarity))))
            .filter(|(_, likeness)| *likeness >= LEAST_LIKENESS)
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked.truncate(limit);
        ranked
    });
    Ok(Some(ranked.await?))
}

/// Pairs that may be one paper stored twice.
pub async fn near_duplicates(
    state: &AppState,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<NearDuplicates, ApiError> {
    let failed = |e| internal("list papers that may be stored twice", e);
    let listed = state.db.near_duplicates(user_id, limit, offset).await;
    let (pairs, total) = listed.map_err(failed)?;
    let pending = state.db.likeness_due(user_id).await.map_err(failed)?;
    Ok(NearDuplicates {
        pairs,
        total,
        pending,
    })
}

/// Remembers whether two documents are one paper. Deletes nothing.
pub async fn decide(
    state: &AppState,
    user_id: Uuid,
    first_id: Uuid,
    second_id: Uuid,
    decision: PairDecision,
) -> Result<(), ApiError> {
    if first_id == second_id {
        return Err(bad_request("A pair is two different documents"));
    }
    let decided = state
        .db
        .decide_near_duplicate(user_id, first_id, second_id, decision)
        .await;
    match decided.map_err(|e| internal("save your answer", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}
