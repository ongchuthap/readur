//! Names in documents and who has to do with whom, shared by the REST routes, the MCP tools and
//! the command line.

mod diagrams;
mod names;
pub mod worker;

use uuid::Uuid;

pub use diagrams::{around, around_document, clusters, connection, evidence, family};
pub use names::{mentions, names_in_text, resolve};

use super::knowledge::{bad_request, internal};
use crate::{
    errors::ApiError,
    models::linking::{LinkingState, NetworkParty, SelfParty},
    AppState,
};

/// One of the user's records, tentative or not, by its id or that of one merged into it.
async fn party(state: &AppState, user_id: Uuid, id: Uuid) -> Result<NetworkParty, ApiError> {
    let found = state.db.network_parties(user_id, &[id]).await;
    let mut found = found.map_err(|e| internal("load the record", e))?;
    found.remove(&id).ok_or(ApiError::NotFound)
}

pub async fn state_of(state: &AppState, user_id: Uuid) -> Result<LinkingState, ApiError> {
    let failed = |e| internal("load the state of linking", e);
    Ok(LinkingState {
        enabled: state.db.linking_enabled(user_id).await.map_err(failed)?,
        pending: state.db.readings_due(user_id).await.map_err(failed)?,
    })
}

/// Switches linking on or off. Off takes away what was found and nobody confirmed; on reads
/// every document again in the background.
pub async fn set_enabled(
    state: &AppState,
    user_id: Uuid,
    enabled: bool,
) -> Result<LinkingState, ApiError> {
    let set = state.db.set_linking_enabled(user_id, enabled).await;
    set.map_err(|e| internal("switch linking", e))?;
    state_of(state, user_id).await
}

pub async fn myself(state: &AppState, user_id: Uuid) -> Result<SelfParty, ApiError> {
    let id = state.db.self_party(user_id).await;
    let party = match id.map_err(|e| internal("load your record", e))? {
        Some(id) => Some(party(state, user_id, id).await?),
        None => None,
    };
    Ok(SelfParty { party })
}

/// Says which record is the user's own.
pub async fn set_myself(
    state: &AppState,
    user_id: Uuid,
    id: Option<Uuid>,
) -> Result<SelfParty, ApiError> {
    let id = match id {
        Some(id) => Some(party(state, user_id, id).await?.id),
        None => None,
    };
    let set = state.db.set_self_party(user_id, id).await;
    if !set.map_err(|e| internal("save your record", e))? {
        return Err(bad_request("Only the record of a person can be yours"));
    }
    myself(state, user_id).await
}

/// Leaves a record out of every diagram, or puts it back.
pub async fn set_off_diagram(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    off: bool,
) -> Result<(), ApiError> {
    let id = party(state, user_id, id).await?.id;
    let set = state.db.set_off_diagram(user_id, id, off).await;
    match set.map_err(|e| internal("save the record", e))? {
        true => Ok(()),
        false => Err(ApiError::NotFound),
    }
}
