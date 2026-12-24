//! AI providers and the queue of documents waiting to be analysed.

use std::time::Duration;

use anyhow::Result;
use chrono::NaiveDate;
use uuid::Uuid;

use super::knowledge::{self, FoundEntity};
use super::labels::LabelOrigin;
use super::linking;
use super::{parties, Database};
use crate::models::knowledge::{AiProvider, AnalysisStatus, SaveAiProvider};
use crate::parties::facts::Proposal;

/// Attempts before a job is given up as failed.
pub const MAX_ANALYSIS_ATTEMPTS: i32 = 3;
/// The same when the provider fails: with [`OUTAGE_DELAY_MINUTES`] doubled each time, this lasts
/// through half a day of trouble there.
const MAX_OUTAGE_ATTEMPTS: i32 = 8;
const OUTAGE_DELAY_MINUTES: i32 = 5;
/// A job held this long belongs to a worker that died; no model call may take longer.
pub const CLAIM_EXPIRY_MINUTES: i32 = 35;

const PROVIDER_FIELDS: &str = "id, name, kind, base_url, api_key, model, is_active, auto_analyze, \
     auto_rename, create_labels, extract_facts, send_private, max_input_chars, concurrency";

/// Queues the documents selected by the rest of the statement (a FROM-able `documents d`), or
/// re-queues them unless a worker holds them right now.
const ENQUEUE: &str = "INSERT INTO ai_jobs (document_id) SELECT d.id FROM documents d WHERE ";
const REQUEUE: &str = " ON CONFLICT (document_id) DO UPDATE
     SET status = 'pending', attempts = 0, error = NULL, claim_id = NULL, run_after = NOW(),
         updated_at = NOW()
     WHERE ai_jobs.status <> 'processing'";
const HAS_TEXT: &str = "(COALESCE(d.ocr_text, '') <> '' OR COALESCE(d.content, '') <> '')";

/// Why a provider was not saved.
#[derive(Debug, thiserror::Error)]
pub enum NewProviderError {
    #[error("the name is taken")]
    NameTaken,
    #[error(transparent)]
    Other(sqlx::Error),
}

impl From<sqlx::Error> for NewProviderError {
    fn from(e: sqlx::Error) -> Self {
        let name_taken = e
            .as_database_error()
            .is_some_and(|e| e.constraint() == Some("ai_providers_name_key"));
        if name_taken {
            Self::NameTaken
        } else {
            Self::Other(e)
        }
    }
}

/// What to do with a job whose attempt failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisFailure {
    /// The provider takes no requests, and may have said for how long: this was no attempt, and
    /// the queue waits.
    Wait(Option<Duration>),
    /// The provider failed on this document, for whichever reason: try the others first.
    Later,
    /// Try again, up to [`MAX_ANALYSIS_ATTEMPTS`] times.
    Retry,
    /// Trying again would not help.
    Final,
}

/// One claimed document, with everything analysis needs.
#[derive(Debug, sqlx::FromRow)]
pub struct AnalysisJob {
    pub claim_id: Uuid,
    pub document_id: Uuid,
    pub attempts: i32,
    pub user_id: Uuid,
    pub name: String,
    pub text: String,
}

/// A finished analysis, validated and ready to store.
#[derive(Debug, Default)]
pub struct AnalysisResult {
    pub suggested_name: Option<String>,
    pub summary: Option<String>,
    pub document_type: Option<String>,
    pub correspondent: Option<String>,
    pub document_number: Option<String>,
    pub signer: Option<String>,
    pub document_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub language: Option<String>,
    pub entities: Vec<FoundEntity>,
    /// What the document says about the people and organisations among them. `None` when that
    /// was not asked, which leaves earlier proposals alone.
    pub proposals: Option<Vec<Proposal>>,
    pub label_ids: Vec<Uuid>,
    pub raw: serde_json::Value,
    pub model: String,
    pub truncated: bool,
    /// Rename the document to `suggested_name` unless someone named it.
    pub rename: bool,
}

impl Database {
    pub async fn list_ai_providers(&self) -> Result<Vec<AiProvider>> {
        let sql = format!("SELECT {PROVIDER_FIELDS} FROM ai_providers ORDER BY LOWER(name)");
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn get_ai_provider(&self, id: Uuid) -> Result<Option<AiProvider>> {
        let sql = format!("SELECT {PROVIDER_FIELDS} FROM ai_providers WHERE id = $1");
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?)
    }

    pub async fn active_ai_provider(&self) -> Result<Option<AiProvider>> {
        let sql = format!("SELECT {PROVIDER_FIELDS} FROM ai_providers WHERE is_active");
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Creates a provider, or replaces the settings of `id`. Activating one deactivates the rest.
    /// `None` when `id` does not exist.
    pub async fn save_ai_provider(
        &self,
        id: Option<Uuid>,
        p: &SaveAiProvider,
    ) -> std::result::Result<Option<AiProvider>, NewProviderError> {
        let mut tx = self.pool.begin().await?;
        if p.is_active {
            sqlx::query("UPDATE ai_providers SET is_active = FALSE WHERE is_active AND id IS DISTINCT FROM $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        let sql = if id.is_some() {
            // The stored key goes to the stored address only: a new address needs the key again.
            format!(
                "UPDATE ai_providers SET name = $2, kind = $3, base_url = $4,
                     api_key = NULLIF(COALESCE($5, CASE WHEN kind = $3 AND base_url IS NOT DISTINCT FROM $4
                                                        THEN api_key END), ''),
                     model = $6, is_active = $7, auto_analyze = $8, auto_rename = $9,
                     create_labels = $10, max_input_chars = $11, concurrency = $12,
                     extract_facts = $13, send_private = $14, updated_at = NOW()
                 WHERE id = $1 RETURNING {PROVIDER_FIELDS}"
            )
        } else {
            format!(
                "INSERT INTO ai_providers (id, name, kind, base_url, api_key, model, is_active,
                     auto_analyze, auto_rename, create_labels, max_input_chars, concurrency,
                     extract_facts, send_private)
                 VALUES (COALESCE($1, gen_random_uuid()), $2, $3, $4, NULLIF($5, ''), $6, $7, $8,
                         $9, $10, $11, $12, $13, $14) RETURNING {PROVIDER_FIELDS}"
            )
        };
        let saved = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(&p.name)
            .bind(p.kind.as_str())
            .bind(&p.base_url)
            .bind(&p.api_key)
            .bind(&p.model)
            .bind(p.is_active)
            .bind(p.auto_analyze)
            .bind(p.auto_rename)
            .bind(p.create_labels)
            .bind(p.max_input_chars.unwrap_or(12_000))
            .bind(p.concurrency.unwrap_or(1))
            .bind(p.extract_facts)
            .bind(p.send_private)
            .fetch_optional(&mut *tx)
            .await?;
        if saved.is_some() {
            tx.commit().await?;
        }
        Ok(saved)
    }

    pub async fn delete_ai_provider(&self, id: Uuid) -> Result<bool> {
        let deleted = sqlx::query("DELETE FROM ai_providers WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }

    /// Queues a document whose text was just extracted, if the active provider analyses
    /// documents automatically.
    pub async fn enqueue_analysis_after_ocr(&self, document_id: Uuid) -> Result<()> {
        let sql = format!(
            "{ENQUEUE} d.id = $1 AND {HAS_TEXT}
             AND EXISTS (SELECT 1 FROM ai_providers WHERE is_active AND auto_analyze) {REQUEUE}"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(document_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Queues one of the user's documents, analysed before or not. False when it is not theirs,
    /// has no text yet, or is being analysed right now.
    pub async fn enqueue_analysis(&self, document_id: Uuid, user_id: Uuid) -> Result<bool> {
        let sql = format!("{ENQUEUE} d.id = $1 AND d.user_id = $2 AND {HAS_TEXT} {REQUEUE}");
        let queued = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(document_id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(queued.rows_affected() > 0)
    }

    /// Queues every document of the user's that has text and no completed or waiting analysis.
    pub async fn enqueue_unanalyzed(&self, user_id: Uuid) -> Result<u64> {
        let sql = format!(
            "{ENQUEUE} d.user_id = $1 AND {HAS_TEXT} AND NOT EXISTS (
                 SELECT 1 FROM ai_jobs j WHERE j.document_id = d.id AND j.status <> 'failed') {REQUEUE}"
        );
        let queued = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(queued.rows_affected())
    }

    pub async fn analysis_status(&self, user_id: Uuid) -> Result<AnalysisStatus> {
        let sql = format!(
            "SELECT p.model, COALESCE(p.auto_analyze, FALSE) AS auto_analyze,
                    COUNT(*) FILTER (WHERE j.status = 'pending') AS pending,
                    COUNT(*) FILTER (WHERE j.status = 'processing') AS processing,
                    COUNT(*) FILTER (WHERE j.status = 'completed') AS completed,
                    COUNT(*) FILTER (WHERE j.status = 'failed') AS failed,
                    COUNT(*) FILTER (WHERE j.status IS NULL AND d.id IS NOT NULL AND {HAS_TEXT}) AS never_analyzed
             FROM (SELECT 1) one
             LEFT JOIN ai_providers p ON p.is_active
             LEFT JOIN documents d ON d.user_id = $1
             LEFT JOIN ai_jobs j ON j.document_id = d.id
             GROUP BY p.model, p.auto_analyze"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .fetch_one(&self.pool)
            .await?)
    }

    /// Claims up to `limit` due documents, newest first so a fresh upload does not wait behind a
    /// backlog. Jobs whose worker died are claimed again.
    pub async fn claim_analysis_jobs(&self, limit: i64) -> Result<Vec<AnalysisJob>> {
        Ok(sqlx::query_as(
            "WITH due AS (
                 SELECT j.document_id FROM ai_jobs j JOIN documents d ON d.id = j.document_id
                 WHERE (j.status = 'pending' AND j.run_after <= NOW())
                    OR (j.status = 'processing'
                        AND j.updated_at < NOW() - make_interval(mins => $2))
                 -- One that keeps failing does not hold up the others.
                 ORDER BY j.attempts, d.created_at DESC LIMIT $1 FOR UPDATE OF j SKIP LOCKED
             ), claimed AS (
                 UPDATE ai_jobs j SET status = 'processing', attempts = attempts + 1,
                        claim_id = gen_random_uuid(), updated_at = NOW()
                 FROM due WHERE j.document_id = due.document_id
                 RETURNING j.document_id, j.claim_id, j.attempts
             )
             SELECT c.claim_id, c.document_id, c.attempts, d.user_id, d.original_filename AS name,
                    COALESCE(NULLIF(d.ocr_text, ''), d.content, '') AS text
             FROM claimed c JOIN documents d ON d.id = c.document_id",
        )
        .bind(limit)
        .bind(CLAIM_EXPIRY_MINUTES)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Stores a finished analysis, leaving hand-set fields alone. False (and nothing written)
    /// when the claim was lost.
    pub async fn complete_analysis(&self, job: &AnalysisJob, r: &AnalysisResult) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let held = sqlx::query(
            "UPDATE ai_jobs SET status = 'completed', error = NULL, claim_id = NULL, updated_at = NOW()
             WHERE document_id = $1 AND claim_id = $2",
        )
        .bind(job.document_id)
        .bind(job.claim_id)
        .execute(&mut *tx)
        .await?;
        if held.rows_affected() == 0 {
            return Ok(false);
        }
        let name_locked: bool = sqlx::query_scalar(
            "INSERT INTO document_profiles AS p (document_id, suggested_name, summary, document_type,
                 correspondent, document_date, language, ai_output, ai_model, ai_input_truncated,
                 document_number, signer, due_date, analyzed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW())
             ON CONFLICT (document_id) DO UPDATE SET
                 suggested_name = EXCLUDED.suggested_name,
                 summary = CASE WHEN 'summary' = ANY(p.locked_fields) THEN p.summary ELSE EXCLUDED.summary END,
                 document_type = CASE WHEN 'document_type' = ANY(p.locked_fields) THEN p.document_type ELSE EXCLUDED.document_type END,
                 correspondent = CASE WHEN 'correspondent' = ANY(p.locked_fields) THEN p.correspondent ELSE EXCLUDED.correspondent END,
                 document_date = CASE WHEN 'document_date' = ANY(p.locked_fields) THEN p.document_date ELSE EXCLUDED.document_date END,
                 language = CASE WHEN 'language' = ANY(p.locked_fields) THEN p.language ELSE EXCLUDED.language END,
                 document_number = CASE WHEN 'document_number' = ANY(p.locked_fields) THEN p.document_number ELSE EXCLUDED.document_number END,
                 signer = CASE WHEN 'signer' = ANY(p.locked_fields) THEN p.signer ELSE EXCLUDED.signer END,
                 due_date = CASE WHEN 'due_date' = ANY(p.locked_fields) THEN p.due_date ELSE EXCLUDED.due_date END,
                 ai_output = EXCLUDED.ai_output, ai_model = EXCLUDED.ai_model,
                 ai_input_truncated = EXCLUDED.ai_input_truncated, analyzed_at = NOW(),
                 updated_at = NOW()
             RETURNING 'name' = ANY(locked_fields)",
        )
        .bind(job.document_id)
        .bind(&r.suggested_name)
        .bind(&r.summary)
        .bind(&r.document_type)
        .bind(&r.correspondent)
        .bind(r.document_date)
        .bind(&r.language)
        .bind(&r.raw)
        .bind(&r.model)
        .bind(r.truncated)
        .bind(&r.document_number)
        .bind(&r.signer)
        .bind(r.due_date)
        .fetch_one(&mut *tx)
        .await?;
        if let Some(name) = r
            .suggested_name
            .as_deref()
            .filter(|_| r.rename && !name_locked)
        {
            knowledge::rename(&mut tx, job.document_id, name).await?;
        }
        let (document_id, user_id) = (job.document_id, job.user_id);
        knowledge::replace_entities(&mut tx, document_id, user_id, &r.entities).await?;
        if let Some(proposals) = &r.proposals {
            parties::replace_proposals(&mut tx, user_id, document_id, proposals).await?;
        }
        parties::settle_document(&mut tx, document_id, user_id, &job.text).await?;
        linking::relink(&mut tx, document_id, user_id, None).await?;
        tx.commit().await?;
        // Not the ones somebody took off this document.
        let label_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM unnest($2::uuid[]) AS id WHERE NOT EXISTS (
                 SELECT 1 FROM document_label_removals r WHERE r.document_id = $1 AND r.label_id = id)",
        )
        .bind(job.document_id)
        .bind(&r.label_ids)
        .fetch_all(&self.pool)
        .await?;
        self.add_labels_to_document(job.document_id, &label_ids, job.user_id, LabelOrigin::Ai)
            .await?;
        Ok(true)
    }

    /// Records a failed attempt and when, if ever, the next one is due.
    pub async fn fail_analysis(
        &self,
        job: &AnalysisJob,
        error: &str,
        failure: AnalysisFailure,
    ) -> Result<()> {
        let (again, delay_minutes) = match failure {
            AnalysisFailure::Wait(_) => (true, 0),
            AnalysisFailure::Later => (
                job.attempts < MAX_OUTAGE_ATTEMPTS,
                OUTAGE_DELAY_MINUTES << (job.attempts - 1).clamp(0, MAX_OUTAGE_ATTEMPTS),
            ),
            AnalysisFailure::Retry => (job.attempts < MAX_ANALYSIS_ATTEMPTS, job.attempts),
            AnalysisFailure::Final => (false, 0),
        };
        let refunded = i32::from(matches!(failure, AnalysisFailure::Wait(_)));
        sqlx::query(
            "UPDATE ai_jobs SET status = $3, error = LEFT($4, 1000), claim_id = NULL,
                 attempts = attempts - $5, run_after = NOW() + make_interval(mins => $6),
                 updated_at = NOW()
             WHERE document_id = $1 AND claim_id = $2",
        )
        .bind(job.document_id)
        .bind(job.claim_id)
        .bind(if again { "pending" } else { "failed" })
        .bind(error.replace('\0', ""))
        .bind(refunded)
        .bind(delay_minutes)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
