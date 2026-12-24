//! Bringing documents back from the trash.

use std::collections::HashSet;

use anyhow::Result;
use sqlx::{AssertSqlSafe, Connection, PgConnection, Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::schema::{quoted, Schema, DOCUMENTS};
use crate::db::documents::helpers::apply_role_based_filter;
use crate::db::unique_violation::{violates_unique_constraint, DOCUMENTS_USER_FILE_HASH_UNIQUE};
use crate::db::{faces, Database};
use crate::models::UserRole;

#[derive(Debug)]
pub enum Restored {
    /// Back as it was, but for this many things whose other end is gone, such as a label that was
    /// deleted meanwhile.
    Done { name: String, left_out: i64 },
    /// The caller has no such document in the trash.
    NotFound,
    /// The same file was added again meanwhile.
    Twin {
        name: String,
        live_id: Uuid,
        live_name: String,
    },
}

/// Rows of one table that have the same columns, as an upgrade adds columns.
#[derive(sqlx::FromRow)]
struct Waiting {
    table_name: String,
    columns: Vec<String>,
    ids: Vec<i64>,
}

impl Database {
    pub async fn restore_document(
        &self,
        id: Uuid,
        user_id: Uuid,
        role: UserRole,
    ) -> Result<Restored> {
        let mut tx = self.pool.begin().await?;
        super::lock_owners(&mut tx, "trashed_documents", &[id]).await?;
        let mut query = QueryBuilder::<Postgres>::new(
            "SELECT name, user_id, file_hash, tables, ignored_file_id FROM trashed_documents WHERE id = ",
        );
        query.push_bind(id);
        apply_role_based_filter(&mut query, user_id, role);
        query.push(" FOR UPDATE");
        type Entry = (
            String,
            Option<Uuid>,
            Option<String>,
            Vec<String>,
            Option<Uuid>,
        );
        let entry: Option<Entry> = query.build_query_as().fetch_optional(&mut *tx).await?;
        let Some((name, owner, hash, tables, ignored_file_id)) = entry else {
            return Ok(Restored::NotFound);
        };

        let schema = Schema::load(&mut tx).await?;
        if !insert_document(&mut tx, &schema, id).await? {
            tx.rollback().await?;
            return self.twin(name, owner, hash).await;
        }
        clear_made_by_triggers(&mut tx, &schema, id, &tables).await?;
        put_rows_back(&mut tx, &schema, id).await?;
        point_again(&mut tx, &schema, id).await?;
        hand_over(&mut tx, &schema, id).await?;
        let left_out: Vec<String> = sqlx::query_scalar(
            "SELECT table_name FROM trashed_rows WHERE document_id = $1 AND pointer IS NULL",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let faces_lost = left_out.iter().any(|table| table == "faces");
        resume_work(&mut tx, id, owner, faces_lost).await?;
        sqlx::query("DELETE FROM ignored_files WHERE id = $1")
            .bind(ignored_file_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM trashed_documents WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Restored::Done {
            name,
            left_out: left_out.len() as i64,
        })
    }

    async fn twin(
        &self,
        name: String,
        owner: Option<Uuid>,
        hash: Option<String>,
    ) -> Result<Restored> {
        let live: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, original_filename FROM documents WHERE user_id = $1 AND file_hash = $2",
        )
        .bind(owner)
        .bind(hash)
        .fetch_optional(&self.pool)
        .await?;
        let (live_id, live_name) =
            live.ok_or_else(|| anyhow::anyhow!("the same file went away while restoring"))?;
        Ok(Restored::Twin {
            name,
            live_id,
            live_name,
        })
    }
}

/// `INSERT INTO table … SELECT … FROM ready r`, where a pointer whose target is gone becomes
/// empty when deleting the target would have emptied it.
fn insert_ready(schema: &Schema, table: &str, stored: &[String]) -> String {
    let columns: Vec<&String> = schema
        .columns(table)
        .iter()
        .filter(|column| stored.contains(column))
        .collect();
    let value = |column: &&String| {
        let own = format!("r.{}", quoted(column));
        let emptied = schema
            .keys_of(table)
            .find(|key| key.is_emptied() && key.columns.contains(column));
        match emptied {
            Some(key) => format!(
                "CASE WHEN EXISTS (SELECT 1 FROM {} x WHERE {}) THEN {own} END",
                quoted(&key.target),
                key.joins("r", "x")
            ),
            None => own,
        }
    };
    let names: Vec<String> = columns.iter().map(|c| quoted(c)).collect();
    let values: Vec<String> = columns.iter().map(value).collect();
    format!(
        "INSERT INTO {} ({}) SELECT {} FROM ready r",
        quoted(table),
        names.join(", "),
        values.join(", ")
    )
}

/// False when the owner has a document with the same content.
async fn insert_document(
    tx: &mut Transaction<'_, Postgres>,
    schema: &Schema,
    id: Uuid,
) -> Result<bool> {
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT jsonb_object_keys(document) FROM trashed_documents WHERE id = $1",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    let sql = format!(
        "WITH ready AS (
             SELECT r.* FROM trashed_documents t, jsonb_populate_record(NULL::documents, t.document) r
             WHERE t.id = $1
         ) {}",
        insert_ready(schema, DOCUMENTS, &stored)
    );
    let inserted = sqlx::query(AssertSqlSafe(sql))
        .bind(id)
        .execute(&mut **tx)
        .await;
    match inserted {
        Ok(_) => Ok(true),
        Err(e) if violates_unique_constraint(&e, DOCUMENTS_USER_FILE_HASH_UNIQUE) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// A new document gets rows of its own from triggers; what was stored takes their place.
async fn clear_made_by_triggers(
    tx: &mut PgConnection,
    schema: &Schema,
    id: Uuid,
    tables: &[String],
) -> Result<()> {
    for hanging in schema.deleted_with_document() {
        let [key] = hanging.path.as_slice() else {
            continue;
        };
        if !tables.contains(&hanging.table) {
            continue;
        }
        let sql = format!(
            "DELETE FROM {} WHERE {} = $1",
            quoted(&hanging.table),
            quoted(&key.columns[0])
        );
        sqlx::query(AssertSqlSafe(sql))
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// Moves the stored rows back into their tables. A row may wait for another (a face for its photo,
/// an answer for the comment it answers), so this goes round until nothing more fits. What remains
/// stored is what could not be put back.
async fn put_rows_back(tx: &mut PgConnection, schema: &Schema, id: Uuid) -> Result<()> {
    let mut refused: HashSet<i64> = HashSet::new();
    loop {
        let waiting: Vec<Waiting> = sqlx::query_as(
            "SELECT table_name, columns, array_agg(id ORDER BY id) AS ids
             FROM (SELECT id, table_name, ARRAY(SELECT jsonb_object_keys(data)) AS columns
                   FROM trashed_rows WHERE document_id = $1 AND pointer IS NULL AND id <> ALL($2)) w
             GROUP BY table_name, columns ORDER BY MIN(id)",
        )
        .bind(id)
        .bind(refused.iter().copied().collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await?;
        let mut moved = 0;
        for rows in &waiting {
            if schema.columns(&rows.table_name).is_empty() {
                continue;
            }
            match move_back(tx, schema, rows, &rows.ids).await? {
                Some(count) => moved += count,
                None => {
                    for row in &rows.ids {
                        match move_back(tx, schema, rows, &[*row]).await? {
                            Some(count) => moved += count,
                            None => {
                                refused.insert(*row);
                            }
                        }
                    }
                }
            }
        }
        if moved == 0 {
            return Ok(());
        }
    }
}

/// Puts those of these rows back whose other ends exist, and returns how many; `None` when the
/// table refused them, as it can when an upgrade added a rule they break.
async fn move_back(
    tx: &mut PgConnection,
    schema: &Schema,
    rows: &Waiting,
    ids: &[i64],
) -> Result<Option<i64>> {
    let table = &rows.table_name;
    let mut other_ends = String::new();
    for key in schema.keys_of(table).filter(|key| !key.is_emptied()) {
        let columns = key.columns.iter();
        let unset: Vec<String> = columns
            .map(|c| format!("r.{} IS NULL", quoted(c)))
            .collect();
        other_ends.push_str(&format!(
            " AND ({} OR EXISTS (SELECT 1 FROM {} x WHERE {}))",
            unset.join(" OR "),
            quoted(&key.target),
            key.joins("r", "x")
        ));
    }
    let sql = format!(
        "WITH ready AS (
             SELECT t.id AS trashed_row_id, r.*
             FROM trashed_rows t, jsonb_populate_record(NULL::{}, t.data) r
             WHERE t.id = ANY($1){other_ends}
         ), moved AS (
             DELETE FROM trashed_rows t USING ready WHERE t.id = ready.trashed_row_id RETURNING t.id
         ), added AS ({} ON CONFLICT DO NOTHING)
         SELECT COUNT(*) FROM moved",
        quoted(table),
        insert_ready(schema, table, &rows.columns)
    );
    let mut attempt = tx.begin().await?;
    let moved = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(ids)
        .fetch_one(&mut *attempt)
        .await;
    match moved {
        Ok(count) => {
            attempt.commit().await?;
            Ok(Some(count))
        }
        Err(e) if is_refusal(&e) => {
            attempt.rollback().await?;
            tracing::warn!("Rows of {table} do not fit any more: {e}");
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}

/// Whether the values were refused (invalid data, a constraint, an exception of a trigger), as
/// opposed to a failure of the server or the connection.
fn is_refusal(error: &sqlx::Error) -> bool {
    let code = error.as_database_error().and_then(|e| e.code());
    code.is_some_and(|code| code.starts_with("22") || code.starts_with("23") || code == "P0001")
}

/// Sets the pointers again that were emptied when the document was deleted.
async fn point_again(tx: &mut PgConnection, schema: &Schema, id: Uuid) -> Result<()> {
    for hanging in schema.pointing_at_document() {
        let (table, key) = (&hanging.table, &hanging.path[0]);
        let pointer = quoted(&key.columns[0]);
        let own_key: Vec<String> = schema
            .primary_key(table)
            .iter()
            .map(|c| format!("o.{0} = r.{0}", quoted(c)))
            .collect();
        let sql = format!(
            "UPDATE {} o SET {pointer} = r.{pointer}
             FROM trashed_rows t, jsonb_populate_record(NULL::{}, t.data) r
             WHERE t.document_id = $1 AND t.table_name = $2 AND t.pointer = $3
               AND {} AND o.{pointer} IS NULL
               AND EXISTS (SELECT 1 FROM {} x WHERE {})",
            quoted(table),
            quoted(table),
            own_key.join(" AND "),
            quoted(&key.target),
            key.joins("r", "x")
        );
        sqlx::query(AssertSqlSafe(sql))
            .bind(id)
            .bind(table)
            .bind(&key.columns[0])
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// What connects the document with another one in the trash waits there for that one.
async fn hand_over(tx: &mut PgConnection, schema: &Schema, id: Uuid) -> Result<()> {
    for hanging in schema.deleted_with_document() {
        let [key] = hanging.path.as_slice() else {
            continue;
        };
        sqlx::query(
            "WITH waiting AS (
                 DELETE FROM trashed_rows t USING trashed_documents other
                 WHERE t.document_id = $1 AND t.table_name = $2 AND t.pointer IS NULL
                   AND other.id = (t.data->>$3)::uuid AND other.id <> $1
                 RETURNING other.id, t.table_name, t.data
             )
             INSERT INTO trashed_rows (document_id, table_name, data)
             SELECT w.id, w.table_name, w.data FROM waiting w
             WHERE NOT EXISTS (SELECT 1 FROM trashed_rows t WHERE t.document_id = w.id
                                 AND t.table_name = w.table_name AND t.data = w.data)",
        )
        .bind(id)
        .bind(&hanging.table)
        .bind(&key.columns[0])
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Work that was under way starts again, and what the archive learned meanwhile is taken in.
async fn resume_work(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    owner: Option<Uuid>,
    faces_lost: bool,
) -> Result<()> {
    for sql in [
        "UPDATE documents SET ocr_status = 'pending' WHERE id = $1 AND ocr_status = 'processing'",
        "UPDATE ocr_queue SET status = 'pending', attempts = 0, claim_id = NULL, worker_id = NULL,
                started_at = NULL, heartbeat_at = NULL, progress_current = 0, progress_total = 0
         WHERE document_id = $1 AND status IN ('pending', 'processing')",
        "UPDATE ai_jobs SET status = 'pending', claim_id = NULL
         WHERE document_id = $1 AND status = 'processing'",
        "UPDATE photos SET status = 'pending', attempts = 0
         WHERE document_id = $1 AND status = 'processing'",
        "UPDATE document_readings SET due = 'read', due_since = NOW(), attempts = 0
         WHERE document_id = $1",
    ] {
        sqlx::query(sql).bind(id).execute(&mut **tx).await?;
    }
    if faces_lost {
        sqlx::query("UPDATE photos SET faces_read = FALSE WHERE document_id = $1")
            .bind(id)
            .execute(&mut **tx)
            .await?;
    }
    if let Some(owner) = owner {
        faces::link(tx, owner, &[id]).await?;
    }
    Ok(())
}
