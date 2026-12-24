//! The trash: deleted documents that can still be restored.

mod capture;
mod restore;
mod schema;

use anyhow::Result;
use chrono::{DateTime, Utc};
use sqlx::{AssertSqlSafe, Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::documents::helpers::apply_role_based_filter;
use super::{faces, Database};
use crate::models::UserRole;
pub use restore::Restored;

#[derive(Debug, sqlx::FromRow)]
pub struct TrashRow {
    pub id: Uuid,
    pub name: String,
    pub file_size: i64,
    pub mime_type: String,
    pub reason: String,
    pub deleted_at: DateTime<Utc>,
    pub owner: Option<String>,
}

/// The stored file of a document that is gone for good.
#[derive(Debug, sqlx::FromRow)]
pub struct Purged {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub file_path: String,
}

/// Which documents in the trash are deleted for good.
#[derive(Debug, Clone, Copy)]
pub enum Purge<'a> {
    These(&'a [Uuid]),
    DeletedBefore(DateTime<Utc>),
}

/// One change of an owner's trash at a time: two documents that are linked and restored together
/// would each hand the link to the other. It is the lock of their faces, which move along.
async fn lock_owners(
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    document_ids: &[Uuid],
) -> Result<()> {
    let sql = format!(
        "SELECT DISTINCT user_id FROM {table}
         WHERE id = ANY($1) AND user_id IS NOT NULL ORDER BY user_id"
    );
    let owners: Vec<Uuid> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(document_ids)
        .fetch_all(&mut **tx)
        .await?;
    for owner in owners {
        faces::lock(tx, owner).await?;
    }
    Ok(())
}

/// Follows two groups of faces that became one, so that a restored photo knows who is in it.
pub(super) async fn move_trashed_faces(
    tx: &mut Transaction<'_, Postgres>,
    kept: Uuid,
    gone: Uuid,
) -> Result<()> {
    sqlx::query(
        "UPDATE trashed_rows SET data = data || jsonb_build_object('group_id', $1::uuid)
         WHERE table_name = 'faces' AND data->>'group_id' = $2::uuid::text",
    )
    .bind(kept)
    .bind(gone)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Deletes what was read from faces in the trash too; a restored photo counts as not looked at.
pub(super) async fn forget_trashed_faces(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<()> {
    sqlx::query(
        "DELETE FROM trashed_rows t USING trashed_documents d
         WHERE d.id = t.document_id AND d.user_id = $1 AND t.table_name = 'faces'",
    )
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE trashed_rows t SET data = t.data || '{\"faces_read\": false}'
         FROM trashed_documents d
         WHERE d.id = t.document_id AND d.user_id = $1 AND t.table_name = 'photos'",
    )
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Database {
    /// The trash, last deleted first: the user's own, or everyone's for an admin.
    pub async fn list_trash(
        &self,
        user_id: Uuid,
        role: UserRole,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<TrashRow>> {
        let mut query = QueryBuilder::<Postgres>::new(
            "SELECT id, name, file_size, mime_type, reason, deleted_at,
                    (SELECT username FROM users WHERE users.id = trashed_documents.user_id) AS owner
             FROM trashed_documents WHERE TRUE",
        );
        apply_role_based_filter(&mut query, user_id, role);
        query.push(" ORDER BY deleted_at DESC, id LIMIT ");
        query.push_bind(limit).push(" OFFSET ").push_bind(offset);
        Ok(query.build_query_as().fetch_all(&self.pool).await?)
    }

    /// How many documents are in the trash, and how many bytes their files have.
    pub async fn trash_size(&self, user_id: Uuid, role: UserRole) -> Result<(i64, i64)> {
        let mut query = QueryBuilder::<Postgres>::new(
            "SELECT COUNT(*), COALESCE(SUM(file_size), 0)::bigint FROM trashed_documents WHERE TRUE",
        );
        apply_role_based_filter(&mut query, user_id, role);
        Ok(query.build_query_as().fetch_one(&self.pool).await?)
    }

    /// Forgets up to `limit` documents in the trash, the oldest first, and returns the files that
    /// are left for the caller to delete.
    pub async fn purge_trash(
        &self,
        which: Purge<'_>,
        user_id: Uuid,
        role: UserRole,
        limit: i64,
    ) -> Result<Vec<Purged>> {
        let mut query = QueryBuilder::<Postgres>::new(
            "DELETE FROM trashed_documents WHERE id IN (SELECT id FROM trashed_documents WHERE ",
        );
        match which {
            Purge::These(ids) => query.push("id = ANY(").push_bind(ids.to_vec()).push(")"),
            Purge::DeletedBefore(time) => query.push("deleted_at <= ").push_bind(time),
        };
        apply_role_based_filter(&mut query, user_id, role);
        query.push(" ORDER BY deleted_at LIMIT ").push_bind(limit);
        // A document that is being restored or purged elsewhere right now is left to that.
        query.push(" FOR UPDATE SKIP LOCKED) RETURNING id, user_id, file_path");
        Ok(query.build_query_as().fetch_all(&self.pool).await?)
    }
}
