//! What happens to everything a user has when the user goes.

use anyhow::Result;
use futures::StreamExt;
use tracing::{info, warn};
use uuid::Uuid;

use crate::AppState;

const FILES_AT_ONCE: usize = 8;

/// Deletes a user with their documents, stored files included. False when there is no such user.
pub async fn delete(state: &AppState, id: Uuid) -> Result<bool> {
    let files = state.db.stored_files_of(id).await?;
    if !state.db.delete_user(id).await? {
        return Ok(false);
    }
    let count = files.len();
    let service = state.file_service.clone();
    // On its own task: a client that stops waiting does not leave files behind.
    let removal = tokio::spawn(async move {
        let service = &service;
        futures::stream::iter(files)
            .for_each_concurrent(FILES_AT_ONCE, |(document_id, path)| async move {
                if let Err(e) = service.delete_files(id, document_id, &path).await {
                    warn!("Failed to delete files for document {document_id}: {e}");
                }
            })
            .await;
    });
    if let Err(e) = removal.await {
        warn!("Deleting the files of user {id} stopped: {e}");
    }
    info!("Deleted user {id} and {count} documents");
    Ok(true)
}
