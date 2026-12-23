//! Nested document groups. A group holds shortcuts to documents, so filing a document somewhere
//! (or deleting a group) never copies, moves or deletes the document.

use anyhow::Result;
use sqlx::Postgres;
use uuid::Uuid;

use super::Database;
use crate::models::knowledge::DocumentGroup;

/// Deepest nesting of groups.
pub const MAX_GROUP_DEPTH: i64 = 32;

const GROUP_FIELDS: &str = "g.id, g.parent_id, g.name, g.created_at, g.updated_at, \
     (SELECT COUNT(*) FROM document_group_items i WHERE i.group_id = g.id) AS document_count";

#[derive(Debug)]
pub enum GroupWrite {
    Saved(DocumentGroup),
    GroupNotFound,
    ParentNotFound,
    /// A sibling already has the name.
    NameTaken,
    /// The new parent is the group itself or nested inside it.
    WouldLoop,
    TooDeep,
}

impl Database {
    /// The user's groups, parents before their children is not guaranteed; sorted by name.
    pub async fn list_groups(&self, user_id: Uuid) -> Result<Vec<DocumentGroup>> {
        let sql = format!(
            "SELECT {GROUP_FIELDS} FROM document_groups g WHERE g.user_id = $1 ORDER BY LOWER(g.name), g.id"
        );
        Ok(sqlx::query_as::<_, DocumentGroup>(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn create_group(
        &self,
        user_id: Uuid,
        name: &str,
        parent_id: Option<Uuid>,
    ) -> Result<GroupWrite> {
        let mut tx = self.pool.begin().await?;
        lock_user_groups(&mut tx, user_id).await?;
        if let Some(parent_id) = parent_id {
            match ancestors(&mut tx, user_id, parent_id).await? {
                chain if chain.is_empty() => return Ok(GroupWrite::ParentNotFound),
                chain if chain.len() as i64 >= MAX_GROUP_DEPTH => return Ok(GroupWrite::TooDeep),
                _ => {}
            }
        }
        let inserted = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO document_groups (user_id, parent_id, name) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(user_id)
        .bind(parent_id)
        .bind(name)
        .fetch_one(&mut *tx)
        .await;
        finish_write(tx, inserted.map(Some)).await
    }

    /// Renames a group (`name`) and/or moves it (`parent_id`, where `Some(None)` is the top level).
    pub async fn update_group(
        &self,
        user_id: Uuid,
        group_id: Uuid,
        name: Option<&str>,
        parent_id: Option<Option<Uuid>>,
    ) -> Result<GroupWrite> {
        let mut tx = self.pool.begin().await?;
        lock_user_groups(&mut tx, user_id).await?;
        if let Some(Some(parent)) = parent_id {
            let chain = ancestors(&mut tx, user_id, parent).await?;
            if chain.is_empty() {
                return Ok(GroupWrite::ParentNotFound);
            }
            if chain.contains(&group_id) {
                return Ok(GroupWrite::WouldLoop);
            }
            if chain.len() as i64 + subtree_height(&mut tx, group_id).await? > MAX_GROUP_DEPTH {
                return Ok(GroupWrite::TooDeep);
            }
        }
        let updated = sqlx::query_scalar::<_, Uuid>(
            "UPDATE document_groups SET name = COALESCE($3, name),
                 parent_id = CASE WHEN $4 THEN $5 ELSE parent_id END, updated_at = NOW()
             WHERE id = $1 AND user_id = $2 RETURNING id",
        )
        .bind(group_id)
        .bind(user_id)
        .bind(name)
        .bind(parent_id.is_some())
        .bind(parent_id.flatten())
        .fetch_optional(&mut *tx)
        .await;
        finish_write(tx, updated).await
    }

    /// Deletes a group and the groups nested in it. The documents they point to are kept.
    pub async fn delete_group(&self, user_id: Uuid, group_id: Uuid) -> Result<bool> {
        let deleted = sqlx::query("DELETE FROM document_groups WHERE id = $1 AND user_id = $2")
            .bind(group_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }

    pub async fn user_owns_group(&self, group_id: Uuid, user_id: Uuid) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM document_groups WHERE id = $1 AND user_id = $2)",
        )
        .bind(group_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Adds shortcuts to the user's documents, skipping ids that are not theirs or already there.
    /// Returns how many were added; `None` when the user has no such group.
    pub async fn add_documents_to_group(
        &self,
        user_id: Uuid,
        group_id: Uuid,
        document_ids: &[Uuid],
    ) -> Result<Option<u64>> {
        if !self.user_owns_group(group_id, user_id).await? {
            return Ok(None);
        }
        let added = sqlx::query(
            "INSERT INTO document_group_items (group_id, document_id)
             SELECT g.id, d.id FROM document_groups g
             JOIN documents d ON d.user_id = g.user_id AND d.id = ANY($3)
             WHERE g.id = $1 AND g.user_id = $2
             ON CONFLICT DO NOTHING",
        )
        .bind(group_id)
        .bind(user_id)
        .bind(document_ids)
        .execute(&self.pool)
        .await?;
        Ok(Some(added.rows_affected()))
    }

    /// Removes a shortcut; the document stays. False when there was none.
    pub async fn remove_document_from_group(
        &self,
        user_id: Uuid,
        group_id: Uuid,
        document_id: Uuid,
    ) -> Result<bool> {
        let removed = sqlx::query(
            "DELETE FROM document_group_items i USING document_groups g
             WHERE i.group_id = g.id AND g.id = $1 AND g.user_id = $2 AND i.document_id = $3",
        )
        .bind(group_id)
        .bind(user_id)
        .bind(document_id)
        .execute(&self.pool)
        .await?;
        Ok(removed.rows_affected() > 0)
    }
}

/// Serialises changes to one user's tree, so two concurrent moves cannot form a loop.
async fn lock_user_groups(tx: &mut sqlx::Transaction<'_, Postgres>, user_id: Uuid) -> Result<()> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('document_groups:' || $1::text, 0))",
    )
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// `group_id` and every group above it; empty when the user has no such group.
async fn ancestors(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    user_id: Uuid,
    group_id: Uuid,
) -> Result<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "WITH RECURSIVE up AS (
             SELECT id, parent_id FROM document_groups WHERE id = $1 AND user_id = $2
             UNION
             SELECT g.id, g.parent_id FROM document_groups g JOIN up ON g.id = up.parent_id
         ) SELECT id FROM up",
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// Levels in the tree rooted at `group_id`, itself included.
async fn subtree_height(tx: &mut sqlx::Transaction<'_, Postgres>, group_id: Uuid) -> Result<i64> {
    let height: Option<i32> = sqlx::query_scalar(
        "WITH RECURSIVE down AS (
             SELECT id, 1 AS level FROM document_groups WHERE id = $1
             UNION ALL
             SELECT g.id, down.level + 1 FROM document_groups g JOIN down ON g.parent_id = down.id
         ) SELECT MAX(level) FROM down",
    )
    .bind(group_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(height.unwrap_or(0) as i64)
}

async fn finish_write(
    mut tx: sqlx::Transaction<'_, Postgres>,
    written: std::result::Result<Option<Uuid>, sqlx::Error>,
) -> Result<GroupWrite> {
    let id = match written {
        Ok(Some(id)) => id,
        Ok(None) => return Ok(GroupWrite::GroupNotFound),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Ok(GroupWrite::NameTaken)
        }
        Err(e) => return Err(e.into()),
    };
    let sql = format!("SELECT {GROUP_FIELDS} FROM document_groups g WHERE g.id = $1");
    let group = sqlx::query_as::<_, DocumentGroup>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(GroupWrite::Saved(group))
}
