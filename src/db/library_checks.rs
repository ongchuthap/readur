//! Checks of the stored files, and what they found.

use anyhow::Result;
use sqlx::{AssertSqlSafe, Postgres, QueryBuilder};
use uuid::Uuid;

use super::unique_violation::violates_unique_constraint;
use super::Database;
use crate::models::library_check::{CheckRun, FindingKind, LibraryFinding};
use crate::models::UserRole;

const RUN: &str = "id, state, read_everything, started_at, finished_at, files_total, files_checked,
                   files_skipped, bytes_read, pictures_made";
/// A check that has not shown itself for this long went away with its server.
const LOST_AFTER_SECONDS: f64 = 120.0;

const FINDINGS: &str = "FROM library_findings f LEFT JOIN documents d ON d.id = f.document_id
                        LEFT JOIN users u ON u.id = d.user_id WHERE TRUE";

/// A document's file, as it is compared with what was received.
#[derive(Debug, sqlx::FromRow)]
pub struct StoredFile {
    pub id: Uuid,
    pub file_path: String,
    pub file_size: i64,
    pub file_hash: Option<String>,
    pub accepted: Option<String>,
    pub mime_type: String,
    /// A photo that was read, so its sizes were made.
    pub is_photo: bool,
}

/// How far a check is.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub checked: i64,
    pub skipped: i64,
    pub bytes: i64,
    pub pictures: i64,
}

/// How much is wrong: missing, damaged, left over, and the bytes of the latter.
pub type FindingCounts = (i64, i64, i64, i64);

/// How many new findings a user is told about: missing, damaged, left over.
pub type NewFindings = (Uuid, i64, i64, i64);

/// Files left over belong to nobody, so only admins see them.
fn visible(query: &mut QueryBuilder<Postgres>, user_id: Uuid, role: UserRole) {
    if role != UserRole::Admin {
        query.push(" AND d.user_id = ").push_bind(user_id);
    }
}

impl Database {
    /// Starts a check; `None` when one is running.
    pub async fn begin_library_check(&self, read_everything: bool) -> Result<Option<CheckRun>> {
        self.close_lost_library_checks().await?;
        let sql = format!(
            "INSERT INTO library_checks (read_everything, files_total)
             SELECT $1, COUNT(*) FROM documents RETURNING {RUN}"
        );
        let run = sqlx::query_as(AssertSqlSafe(sql))
            .bind(read_everything)
            .fetch_one(&self.pool)
            .await;
        match run {
            Ok(run) => Ok(Some(run)),
            Err(e) if violates_unique_constraint(&e, "library_checks_one_running") => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn close_lost_library_checks(&self) -> Result<()> {
        sqlx::query(
            "UPDATE library_checks SET state = 'failed', finished_at = heartbeat_at
             WHERE state = 'running' AND heartbeat_at < NOW() - make_interval(secs => $1)",
        )
        .bind(LOST_AFTER_SECONDS)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn last_library_check(&self) -> Result<Option<CheckRun>> {
        let sql = format!("SELECT {RUN} FROM library_checks ORDER BY started_at DESC LIMIT 1");
        Ok(sqlx::query_as(AssertSqlSafe(sql))
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Stores how far a check is and returns whether it should go on.
    pub async fn note_library_check(&self, id: Uuid, progress: Progress) -> Result<bool> {
        let going_on: Option<bool> = sqlx::query_scalar(
            "UPDATE library_checks SET heartbeat_at = NOW(), files_checked = $2, files_skipped = $3,
                    bytes_read = $4, pictures_made = $5
             WHERE id = $1 AND state = 'running' RETURNING NOT stop_requested",
        )
        .bind(id)
        .bind(progress.checked)
        .bind(progress.skipped)
        .bind(progress.bytes)
        .bind(progress.pictures)
        .fetch_optional(&self.pool)
        .await?;
        Ok(going_on.unwrap_or(false))
    }

    pub async fn end_library_check(&self, id: Uuid, state: &str) -> Result<()> {
        sqlx::query(
            "UPDATE library_checks SET state = $2, finished_at = NOW()
             WHERE id = $1 AND state = 'running'",
        )
        .bind(id)
        .bind(state)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Asks the running check to stop; false when none is running.
    pub async fn stop_library_check(&self) -> Result<bool> {
        let asked = sqlx::query(
            "UPDATE library_checks SET stop_requested = TRUE
             WHERE state = 'running' AND heartbeat_at >= NOW() - make_interval(secs => $1)",
        )
        .bind(LOST_AFTER_SECONDS)
        .execute(&self.pool)
        .await?;
        Ok(asked.rows_affected() > 0)
    }

    /// Files of the documents after `after`, by ID.
    pub async fn stored_files_after(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<StoredFile>> {
        Ok(sqlx::query_as(
            "SELECT d.id, d.file_path, d.file_size, d.file_hash, a.file_hash AS accepted, d.mime_type,
                    COALESCE(p.is_photo AND p.status = 'done', FALSE) AS is_photo
             FROM documents d LEFT JOIN accepted_files a ON a.document_id = d.id
             LEFT JOIN photos p ON p.document_id = d.id
             WHERE $1::uuid IS NULL OR d.id > $1 ORDER BY d.id LIMIT $2",
        )
        .bind(after)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn stored_file(&self, id: Uuid) -> Result<Option<StoredFile>> {
        Ok(sqlx::query_as(
            "SELECT d.id, d.file_path, d.file_size, d.file_hash, a.file_hash AS accepted, d.mime_type,
                    FALSE AS is_photo
             FROM documents d LEFT JOIN accepted_files a ON a.document_id = d.id WHERE d.id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// The IDs of all documents, those in the trash included, and the paths of every file they
    /// or failed imports name.
    pub async fn owners_of_files(&self) -> Result<(Vec<Uuid>, Vec<String>)> {
        let documents: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, file_path FROM documents UNION ALL SELECT id, file_path FROM trashed_documents",
        )
        .fetch_all(&self.pool)
        .await?;
        let (ids, mut paths): (Vec<_>, Vec<_>) = documents.into_iter().unzip();
        let failed: Vec<String> = sqlx::query_scalar(
            "SELECT file_path FROM failed_documents WHERE file_path IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await?;
        paths.extend(failed);
        Ok((ids, paths))
    }

    /// Records that a document's file is missing or damaged, unless the document is gone. What
    /// got worse or better counts as new.
    pub async fn note_bad_file(
        &self,
        check: Uuid,
        document_id: Uuid,
        kind: FindingKind,
        found_size: Option<i64>,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO library_findings (kind, document_id, found_size, check_id)
             SELECT $2, d.id, $3, $4 FROM documents d WHERE d.id = $1
             ON CONFLICT (document_id) DO UPDATE SET
                 notified = library_findings.notified AND library_findings.kind = EXCLUDED.kind,
                 found_at = CASE WHEN library_findings.kind = EXCLUDED.kind
                                 THEN library_findings.found_at ELSE NOW() END,
                 kind = EXCLUDED.kind, found_size = EXCLUDED.found_size, check_id = EXCLUDED.check_id",
        )
        .bind(document_id)
        .bind(kind.as_str())
        .bind(found_size)
        .bind(check)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A document's file is in order again.
    pub async fn forget_bad_file(&self, document_id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM library_findings WHERE document_id = $1")
            .bind(document_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Replaces the list of files left over.
    pub async fn note_left_over(&self, check: Uuid, files: &[(String, i64)]) -> Result<()> {
        let (paths, sizes): (Vec<&str>, Vec<i64>) = files
            .iter()
            .map(|(path, size)| (path.as_str(), *size))
            .unzip();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO library_findings (kind, file_path, found_size, check_id)
             SELECT 'left_over', path, size, $3 FROM unnest($1::text[], $2::bigint[]) f(path, size)
             ON CONFLICT (file_path) DO UPDATE SET found_size = EXCLUDED.found_size, check_id = $3",
        )
        .bind(paths)
        .bind(sizes)
        .bind(check)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM library_findings WHERE kind = 'left_over' AND check_id <> $1")
            .bind(check)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn count_findings(&self, user_id: Uuid, role: UserRole) -> Result<FindingCounts> {
        let mut query = QueryBuilder::<Postgres>::new(
            "SELECT COUNT(*) FILTER (WHERE f.kind = 'missing'), COUNT(*) FILTER (WHERE f.kind = 'damaged'),
                    COUNT(*) FILTER (WHERE f.kind = 'left_over'),
                    COALESCE(SUM(f.found_size) FILTER (WHERE f.kind = 'left_over'), 0)::bigint ",
        );
        query.push(FINDINGS);
        visible(&mut query, user_id, role);
        Ok(query.build_query_as().fetch_one(&self.pool).await?)
    }

    /// What is wrong, the worst first, and how much there is in all.
    pub async fn list_findings(
        &self,
        user_id: Uuid,
        role: UserRole,
        kind: Option<FindingKind>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<LibraryFinding>, i64)> {
        let narrow = |query: &mut QueryBuilder<Postgres>| {
            query.push(FINDINGS);
            visible(query, user_id, role);
            if let Some(kind) = kind {
                query.push(" AND f.kind = ").push_bind(kind.as_str());
            }
        };
        let mut count = QueryBuilder::<Postgres>::new("SELECT COUNT(*) ");
        narrow(&mut count);
        let total = count.build_query_scalar().fetch_one(&self.pool).await?;
        let mut query = QueryBuilder::<Postgres>::new(FINDING_FIELDS);
        narrow(&mut query);
        query.push(
            " ORDER BY array_position(ARRAY['missing', 'damaged', 'left_over'], f.kind::text),
              LOWER(COALESCE(d.original_filename, f.file_path)), f.id LIMIT ",
        );
        query.push_bind(limit).push(" OFFSET ").push_bind(offset);
        let rows: Vec<FindingRow> = query.build_query_as().fetch_all(&self.pool).await?;
        Ok((rows.into_iter().map(Into::into).collect(), total))
    }

    pub async fn finding(
        &self,
        id: Uuid,
        user_id: Uuid,
        role: UserRole,
    ) -> Result<Option<LibraryFinding>> {
        let mut query = QueryBuilder::<Postgres>::new(FINDING_FIELDS);
        query.push(FINDINGS);
        visible(&mut query, user_id, role);
        query.push(" AND f.id = ").push_bind(id);
        let row: Option<FindingRow> = query.build_query_as().fetch_optional(&self.pool).await?;
        Ok(row.map(Into::into))
    }

    /// The paths of these files left over, by finding.
    pub async fn left_over_paths(&self, ids: &[Uuid]) -> Result<Vec<(Uuid, String)>> {
        Ok(sqlx::query_as(
            "SELECT id, file_path FROM library_findings WHERE id = ANY($1) AND kind = 'left_over'",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn forget_findings(&self, ids: &[Uuid]) -> Result<()> {
        sqlx::query("DELETE FROM library_findings WHERE id = ANY($1)")
            .bind(ids)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Remembers a content that is fine though it is not what was received.
    pub async fn accept_file(&self, document_id: Uuid, file_hash: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO accepted_files (document_id, file_hash) VALUES ($1, $2)
             ON CONFLICT (document_id) DO UPDATE SET file_hash = EXCLUDED.file_hash",
        )
        .bind(document_id)
        .bind(file_hash)
        .execute(&self.pool)
        .await?;
        self.forget_bad_file(document_id).await
    }

    /// Records that the file received was put back, and where it is now.
    pub async fn file_put_back(&self, document_id: Uuid, file_path: &str) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE documents SET file_path = $2 WHERE id = $1 AND file_path <> $2")
            .bind(document_id)
            .bind(file_path)
            .execute(&mut *tx)
            .await?;
        for sql in [
            "DELETE FROM accepted_files WHERE document_id = $1",
            "DELETE FROM library_findings WHERE document_id = $1",
        ] {
            sqlx::query(sql).bind(document_id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Whom to tell about findings nobody was told about yet: the owners of the documents, and
    /// the admins of files left over. Each finding is told once.
    pub async fn take_new_findings(&self) -> Result<Vec<NewFindings>> {
        Ok(sqlx::query_as(
            "WITH new AS (
                 UPDATE library_findings SET notified = TRUE WHERE NOT notified
                 RETURNING kind, document_id
             ), told AS (
                 SELECT d.user_id, n.kind FROM new n JOIN documents d ON d.id = n.document_id
                 WHERE d.user_id IS NOT NULL
                 UNION ALL
                 SELECT u.id, n.kind FROM new n CROSS JOIN users u
                 WHERE n.kind = 'left_over' AND u.role = 'admin'
             )
             SELECT user_id, COUNT(*) FILTER (WHERE kind = 'missing'),
                    COUNT(*) FILTER (WHERE kind = 'damaged'), COUNT(*) FILTER (WHERE kind = 'left_over')
             FROM told GROUP BY user_id",
        )
        .fetch_all(&self.pool)
        .await?)
    }
}

const FINDING_FIELDS: &str = "SELECT f.id, f.kind, f.document_id, f.found_size, f.found_at,
    COALESCE(d.original_filename, f.file_path) AS name, u.username AS owner, d.file_size AS expected_size ";

#[derive(sqlx::FromRow)]
struct FindingRow {
    id: Uuid,
    kind: String,
    document_id: Option<Uuid>,
    name: String,
    owner: Option<String>,
    expected_size: Option<i64>,
    found_size: Option<i64>,
    found_at: chrono::DateTime<chrono::Utc>,
}

impl From<FindingRow> for LibraryFinding {
    fn from(row: FindingRow) -> Self {
        LibraryFinding {
            id: row.id,
            kind: FindingKind::from_db(&row.kind),
            document_id: row.document_id,
            name: row.name,
            owner: row.owner,
            expected_size: row.expected_size,
            found_size: row.found_size,
            found_at: row.found_at,
        }
    }
}
