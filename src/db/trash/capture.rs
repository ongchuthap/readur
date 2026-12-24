//! Moving documents into the trash.

use anyhow::Result;
use sqlx::{AssertSqlSafe, PgConnection, Postgres, QueryBuilder};
use uuid::Uuid;

use super::schema::{quoted, Hanging, Schema, DOCUMENTS};
use crate::db::documents::helpers::apply_role_based_filter;
use crate::db::sanitize::ToDb;
use crate::db::Database;
use crate::models::UserRole;

impl Database {
    /// Moves documents to the trash on a user's request, with role-based access control, so that
    /// [`Database::restore_document`] brings them back as they are now. Their stored files are not
    /// touched. Returns `(deleted, not deleted)` ids; an id is not deleted when it does not exist
    /// or the caller cannot see it.
    ///
    /// A document that a source sync or the watch folder imported is put on its owner's
    /// ignored-files list too, so the next sync or scan does not import the file again (see
    /// `DocumentIngestionService::ingest_document`). Clean-up of a half-created document uses
    /// `delete_document`, which records nothing.
    pub async fn bulk_delete_documents(
        &self,
        document_ids: &[Uuid],
        user_id: Uuid,
        user_role: UserRole,
        reason: &str,
    ) -> Result<(Vec<Uuid>, Vec<Uuid>)> {
        if document_ids.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut tx = self.pool.begin().await?;
        super::lock_owners(&mut tx, DOCUMENTS, document_ids).await?;

        let mut query = QueryBuilder::<Postgres>::new("SELECT id FROM documents WHERE id = ANY(");
        query.push_bind(document_ids.to_vec()).push(")");
        apply_role_based_filter(&mut query, user_id, user_role);
        // In order, so that two deletions of the same documents wait for each other.
        query.push(" ORDER BY id FOR UPDATE");
        let ids: Vec<Uuid> = query.build_query_scalar().fetch_all(&mut *tx).await?;

        if !ids.is_empty() {
            let schema = Schema::load(&mut tx).await?;
            keep_documents(&mut tx, &schema, &ids, reason).await?;
            for hanging in schema.deleted_with_document() {
                keep_rows(&mut tx, &schema, &hanging, &ids).await?;
            }
            for hanging in schema.pointing_at_document() {
                keep_pointers(&mut tx, &schema, &hanging, &ids).await?;
            }
            ignore_imported(&mut tx, &ids).await?;
            sqlx::query("DELETE FROM documents WHERE id = ANY($1)")
                .bind(&ids)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;

        let failed = document_ids.iter().filter(|id| !ids.contains(id));
        let failed = failed.copied().collect();
        Ok((ids, failed))
    }

    /// Moves one document to the trash on a user's request; see `bulk_delete_documents`.
    /// Returns `false` when the caller has no such document.
    pub async fn delete_document_by_user(
        &self,
        document_id: Uuid,
        user_id: Uuid,
        user_role: UserRole,
        reason: &str,
    ) -> Result<bool> {
        let (deleted, _) = self
            .bulk_delete_documents(&[document_id], user_id, user_role, reason)
            .await?;
        Ok(!deleted.is_empty())
    }
}

/// The columns as they are read from the row called `row`.
fn listed(columns: &[String], row: &str) -> String {
    let columns = columns.iter().map(|c| format!("{row}.{}", quoted(c)));
    columns.collect::<Vec<_>>().join(", ")
}

async fn keep_documents(
    tx: &mut PgConnection,
    schema: &Schema,
    ids: &[Uuid],
    reason: &str,
) -> Result<()> {
    let mut tables: Vec<String> = schema
        .deleted_with_document()
        .into_iter()
        .map(|hanging| hanging.table)
        .collect();
    tables.sort();
    tables.dedup();
    let sql = format!(
        "INSERT INTO trashed_documents (id, user_id, name, file_size, mime_type, file_hash,
                                        file_path, reason, document, tables)
         SELECT d.id, d.user_id, d.original_filename, d.file_size, d.mime_type, d.file_hash,
                d.file_path, $2, to_jsonb(r), $3
         FROM documents d, LATERAL (SELECT {}) r WHERE d.id = ANY($1)",
        listed(schema.columns(DOCUMENTS), "d")
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(ids)
        .bind(reason.for_db())
        .bind(tables)
        .execute(tx)
        .await?;
    Ok(())
}

/// `FROM` the hanging table, called `t0`, to the table that points at `documents`; and the column
/// that holds the document.
fn way_to_document(hanging: &Hanging) -> (String, String) {
    let mut from = format!("{} t0", quoted(&hanging.table));
    for (i, key) in hanging.path.iter().enumerate().take(hanging.path.len() - 1) {
        let (row, target) = (format!("t{i}"), format!("t{}", i + 1));
        let joins = key.joins(&row, &target);
        from.push_str(&format!(
            " JOIN {} {target} ON {joins}",
            quoted(&key.target)
        ));
    }
    let last = hanging.path.len() - 1;
    let document = format!("t{last}.{}", quoted(&hanging.path[last].columns[0]));
    (from, document)
}

/// Keeps whole rows. They are locked: what a worker changes after this would be lost with them.
async fn keep_rows(
    tx: &mut PgConnection,
    schema: &Schema,
    hanging: &Hanging,
    ids: &[Uuid],
) -> Result<()> {
    let (from, document) = way_to_document(hanging);
    let sql = format!(
        "INSERT INTO trashed_rows (document_id, table_name, data)
         SELECT {document}, $2, to_jsonb(r) FROM {from}, LATERAL (SELECT {}) r
         WHERE {document} = ANY($1) FOR UPDATE OF t0",
        listed(schema.columns(&hanging.table), "t0")
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(ids)
        .bind(&hanging.table)
        .execute(tx)
        .await?;
    Ok(())
}

/// Keeps which rows pointed at the document, as their key and the pointer.
async fn keep_pointers(
    tx: &mut PgConnection,
    schema: &Schema,
    hanging: &Hanging,
    ids: &[Uuid],
) -> Result<()> {
    let (from, document) = way_to_document(hanging);
    let pointer = &hanging.path[0].columns[0];
    let mut columns = schema.primary_key(&hanging.table).to_vec();
    columns.push(pointer.clone());
    let sql = format!(
        "INSERT INTO trashed_rows (document_id, table_name, pointer, data)
         SELECT {document}, $2, $3, to_jsonb(r) FROM {from}, LATERAL (SELECT {}) r
         WHERE {document} = ANY($1) FOR UPDATE OF t0",
        listed(&columns, "t0")
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(ids)
        .bind(&hanging.table)
        .bind(pointer)
        .execute(tx)
        .await?;
    Ok(())
}

/// Puts imported documents on their owner's ignored-files list, and remembers the entry so that
/// restoring takes it off again.
async fn ignore_imported(tx: &mut PgConnection, ids: &[Uuid]) -> Result<()> {
    sqlx::query(
        "WITH imported AS (
             UPDATE trashed_documents t SET ignored_file_id = gen_random_uuid()
             FROM documents d LEFT JOIN sources s ON s.id = d.source_id
             WHERE t.id = d.id AND d.id = ANY($1) AND d.file_hash IS NOT NULL AND d.user_id IS NOT NULL
               AND (s.id IS NOT NULL OR d.source_type = 'watch_folder')
             RETURNING t.id, t.ignored_file_id, t.reason, s.source_type
         )
         INSERT INTO ignored_files (
             id, file_hash, filename, original_filename, file_path, file_size, mime_type,
             source_type, source_path, source_identifier, ignored_by, reason
         )
         SELECT i.ignored_file_id, d.file_hash, LEFT(d.filename, 500), LEFT(d.original_filename, 500),
                d.file_path, d.file_size, LEFT(d.mime_type, 255),
                COALESCE(i.source_type, d.source_type), d.source_path, d.source_id::text, d.user_id,
                i.reason
         FROM imported i JOIN documents d ON d.id = i.id",
    )
    .bind(ids)
    .execute(tx)
    .await?;
    Ok(())
}
