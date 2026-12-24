//! Deleting documents, restoring them, and deleting them for good. Shared by the REST routes, the
//! MCP tools and the background task.

use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, Utc};
use futures::{stream, StreamExt};
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::{
    db::trash::{Purge, Purged, Restored, TrashRow},
    errors::ApiError,
    models::{
        trash::{NotRestored, RestoreResult, RestoredDocument, Trash, TrashedDocument},
        User, UserRole,
    },
    services::{
        file_service::FileService,
        knowledge::{bad_request, internal},
    },
    AppState,
};

const PURGE_EVERY: Duration = Duration::from_secs(60 * 60);
/// The most documents one request may name.
pub const MAX_SELECTED: usize = 1000;
const PURGED_AT_ONCE: i64 = 500;
const FILES_AT_ONCE: usize = 8;

/// Stored files of documents that were deleted for good. A file that could not be deleted is only
/// wasted space.
#[derive(Debug, Default)]
pub struct Files {
    pub deleted: i64,
    pub failed: i64,
}

#[derive(Debug)]
pub struct Deletion {
    pub deleted: Vec<Uuid>,
    /// No such documents, or not the caller's.
    pub failed: Vec<Uuid>,
    pub in_trash: bool,
    pub files: Files,
}

/// Deletes documents as a user asks for it: they go to the trash, or for good when the server
/// keeps none (`TRASH_DAYS=0`).
pub async fn delete(
    state: &AppState,
    user_id: Uuid,
    role: UserRole,
    ids: &[Uuid],
    reason: &str,
) -> Result<Deletion> {
    let (deleted, failed) = state
        .db
        .bulk_delete_documents(ids, user_id, role, reason)
        .await?;
    let in_trash = state.config.library.trash_days > 0;
    let mut files = Files::default();
    if !in_trash && !deleted.is_empty() {
        files = purge_all(state, Purge::These(&deleted), user_id, role).await?;
    }
    info!("Deleted {} documents ({reason})", deleted.len());
    Ok(Deletion {
        deleted,
        failed,
        in_trash,
        files,
    })
}

/// Deletes for good, in steps, so that no step holds many rows.
async fn purge_all(
    state: &AppState,
    which: Purge<'_>,
    user_id: Uuid,
    role: UserRole,
) -> Result<Files> {
    let mut files = Files::default();
    loop {
        let gone = state
            .db
            .purge_trash(which, user_id, role, PURGED_AT_ONCE)
            .await?;
        if gone.is_empty() {
            return Ok(files);
        }
        let step = remove_files(state.file_service.as_ref().clone(), gone).await;
        files.deleted += step.deleted;
        files.failed += step.failed;
    }
}

/// On a task of its own: a client that stops waiting does not leave files behind.
async fn remove_files(service: FileService, gone: Vec<Purged>) -> Files {
    let removal = tokio::spawn(async move {
        let service = &service;
        let outcomes: Vec<bool> = stream::iter(gone)
            .map(|purged| async move {
                let owner = purged.user_id.unwrap_or_default();
                let removed = service
                    .delete_files(owner, purged.id, &purged.file_path)
                    .await;
                if let Err(e) = &removed {
                    warn!("Failed to delete files for document {}: {e}", purged.id);
                }
                removed.is_ok()
            })
            .buffer_unordered(FILES_AT_ONCE)
            .collect()
            .await;
        let deleted = outcomes.iter().filter(|ok| **ok).count() as i64;
        Files {
            deleted,
            failed: outcomes.len() as i64 - deleted,
        }
    });
    removal.await.unwrap_or_else(|e| {
        warn!("Deleting stored files stopped: {e}");
        Files::default()
    })
}

/// The trash is the caller's own; an admin may ask for everyone's.
fn scope(user: &User, all_users: bool) -> UserRole {
    if all_users && user.role == UserRole::Admin {
        UserRole::Admin
    } else {
        UserRole::User
    }
}

pub async fn list(
    state: &AppState,
    user: &User,
    all_users: bool,
    limit: i64,
    offset: i64,
) -> Result<Trash, ApiError> {
    let role = scope(user, all_users);
    let keep_days = state.config.library.trash_days;
    let (total, total_size) = state
        .db
        .trash_size(user.id, role)
        .await
        .map_err(|e| internal("count the trash", e))?;
    let rows = state
        .db
        .list_trash(user.id, role, limit.clamp(1, 1000), offset.max(0))
        .await
        .map_err(|e| internal("list the trash", e))?;
    Ok(Trash {
        documents: rows.into_iter().map(|row| shown(row, keep_days)).collect(),
        total,
        total_size,
        keep_days,
    })
}

fn shown(row: TrashRow, keep_days: u16) -> TrashedDocument {
    TrashedDocument {
        id: row.id,
        name: row.name,
        file_size: row.file_size,
        mime_type: row.mime_type,
        deleted_at: row.deleted_at,
        purge_at: row.deleted_at + chrono::Duration::days(keep_days.into()),
        reason: row.reason,
        owner: row.owner,
    }
}

/// Brings one document back, or says why not: 404, or 409 when the same file is in the library.
pub async fn restore(
    state: &AppState,
    user: &User,
    id: Uuid,
) -> Result<RestoredDocument, ApiError> {
    match try_restore(state, user, id).await? {
        Ok(restored) => Ok(restored),
        Err(refused) if refused.existing_document_id.is_some() => Err(ApiError::Conflict {
            message: refused.message,
        }),
        Err(_) => Err(ApiError::NotFound),
    }
}

/// Brings back as many of these documents as can be.
pub async fn restore_many(
    state: &AppState,
    user: &User,
    ids: &[Uuid],
) -> Result<RestoreResult, ApiError> {
    check_selection(ids)?;
    let mut result = RestoreResult::default();
    for id in ids {
        match try_restore(state, user, *id).await? {
            Ok(restored) => result.restored.push(restored),
            Err(refused) => result.failed.push(refused),
        }
    }
    Ok(result)
}

async fn try_restore(
    state: &AppState,
    user: &User,
    id: Uuid,
) -> Result<Result<RestoredDocument, NotRestored>, ApiError> {
    let outcome = state.db.restore_document(id, user.id, user.role).await;
    Ok(
        match outcome.map_err(|e| internal("restore the document", e))? {
            Restored::Done { name, left_out } => {
                info!("Restored document {id} from the trash");
                Ok(RestoredDocument { id, name, left_out })
            }
            Restored::NotFound => Err(NotRestored {
                id,
                message: "This document is not in the trash".into(),
                existing_document_id: None,
            }),
            Restored::Twin {
                name,
                live_id,
                live_name,
            } => Err(NotRestored {
                id,
                message: format!(
                    "\"{name}\" was not restored: the library has the same file as \"{live_name}\" ({live_id})"
                ),
                existing_document_id: Some(live_id),
            }),
        },
    )
}

fn check_selection(ids: &[Uuid]) -> Result<(), ApiError> {
    if ids.is_empty() || ids.len() > MAX_SELECTED {
        return Err(bad_request(format!(
            "Name between 1 and {MAX_SELECTED} documents"
        )));
    }
    Ok(())
}

/// Deletes these documents in the trash for good and returns how many there were.
pub async fn purge(state: &AppState, user: &User, ids: &[Uuid]) -> Result<i64, ApiError> {
    check_selection(ids)?;
    purged(purge_all(state, Purge::These(ids), user.id, user.role).await)
}

/// Deletes everything for good that is in the trash now.
pub async fn empty(state: &AppState, user: &User, all_users: bool) -> Result<i64, ApiError> {
    let role = scope(user, all_users);
    let now = Purge::DeletedBefore(Utc::now());
    purged(purge_all(state, now, user.id, role).await)
}

fn purged(files: Result<Files>) -> Result<i64, ApiError> {
    let files = files.map_err(|e| internal("delete from the trash", e))?;
    let count = files.deleted + files.failed;
    info!("Deleted {count} documents in the trash for good");
    Ok(count)
}

/// Deletes for good what has been in the trash for longer than the server keeps it.
pub async fn purge_expired(state: &AppState, now: DateTime<Utc>) -> Result<i64> {
    let kept = chrono::Duration::days(state.config.library.trash_days.into());
    let expired = Purge::DeletedBefore(now - kept);
    let files = purge_all(state, expired, Uuid::nil(), UserRole::Admin).await?;
    Ok(files.deleted + files.failed)
}

pub async fn run(state: std::sync::Arc<AppState>) {
    loop {
        match purge_expired(&state, Utc::now()).await {
            Ok(0) => {}
            Ok(count) => info!("The trash kept {count} documents long enough; they are gone now"),
            Err(e) => error!("Could not tidy the trash: {e:#}"),
        }
        tokio::time::sleep(PURGE_EVERY).await;
    }
}
