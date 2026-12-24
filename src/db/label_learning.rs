//! What the label model learns from, what it learned, and the labels it gives. Every query is
//! limited to the documents and labels of one user.

use std::collections::HashMap;

use anyhow::Result;
use chrono::{DateTime, Utc};
use sqlx::{types::Json, FromRow};
use uuid::Uuid;

use super::Database;
use crate::learning::features::Paper;
use crate::learning::labels::{Lesson, Tested};
use crate::learning::model::{Judged, VERSION as MODEL_VERSION};
use crate::models::label_learning::{LabelMode, LabelSuggestion};

/// The words the model reads stand well before this.
const TEXT_CHARS: i32 = 40_000;
/// Changes that make learning again worth while at once; fewer wait for [`FEW_CHANGES`].
const MANY_CHANGES: i64 = 5;
const FEW_CHANGES: &str = "1 hour";
/// The least between two times, and how long the user must have been done with labelling.
const PAUSE: &str = "10 minutes";
const QUIET: &str = "2 minutes";

/// What is kept of the last time it learned.
#[derive(Debug, FromRow)]
pub struct Learned {
    pub mode: String,
    pub learning: bool,
    pub trained_at: Option<DateTime<Utc>>,
    pub documents: i32,
    pub took_ms: Option<i32>,
    pub report: Option<Json<Vec<Tested>>>,
}

/// A label with the number of examples there are of it now.
#[derive(Debug, FromRow)]
pub struct LabelExamples {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    pub examples: i64,
}

/// The documents of one user the model learns from, those with labels of the user's own first,
/// then the newest.
#[derive(Debug, Default)]
pub struct Library {
    pub documents: Vec<Uuid>,
    /// Which of them the user has labelled or taken a label off.
    pub labelled: Vec<bool>,
    pub lessons: Vec<Lesson>,
}

/// How many labels and refusals there were when learning began.
#[derive(Debug, Clone, Copy, FromRow)]
pub struct Beginning {
    pub started_at: DateTime<Utc>,
    pub labels: i64,
    pub removals: i64,
}

#[derive(FromRow)]
struct PaperRow {
    id: Uuid,
    name: String,
    issuer: Option<String>,
    kind: Option<String>,
    text: String,
}

impl PaperRow {
    fn paper(self) -> (Uuid, Paper) {
        let Self {
            id,
            name,
            issuer,
            kind,
            text,
        } = self;
        let paper = Paper {
            name,
            issuer,
            kind,
            text,
        };
        (id, paper)
    }
}

impl Database {
    pub async fn label_learning(&self, user_id: Uuid) -> Result<Option<Learned>> {
        Ok(sqlx::query_as(
            "SELECT mode, trained_at, wanted_at IS NOT NULL
                        OR COALESCE(started_at > NOW() - INTERVAL '30 minutes', FALSE) AS learning,
                    documents, took_ms, report
             FROM label_learning WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn label_mode(&self, user_id: Uuid) -> Result<LabelMode> {
        let mode: Option<String> =
            sqlx::query_scalar("SELECT mode FROM label_learning WHERE user_id = $1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(mode.map_or(LabelMode::Suggest, |mode| LabelMode::parse(&mode)))
    }

    pub async fn set_label_mode(&self, user_id: Uuid, mode: LabelMode) -> Result<()> {
        sqlx::query(
            "INSERT INTO label_learning (user_id, mode) VALUES ($1, $2)
             ON CONFLICT (user_id) DO UPDATE SET mode = EXCLUDED.mode,
                 wanted_at = CASE WHEN EXCLUDED.mode <> 'off' THEN label_learning.wanted_at END",
        )
        .bind(user_id)
        .bind(mode.as_str())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Has the model learn again as soon as the worker looks.
    pub async fn want_label_learning(&self, user_id: Uuid) -> Result<()> {
        sqlx::query(
            "INSERT INTO label_learning (user_id, wanted_at) VALUES ($1, NOW())
             ON CONFLICT (user_id) DO UPDATE SET wanted_at = NOW()",
        )
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The user's labels with how often the user gave each.
    pub async fn label_examples(&self, user_id: Uuid) -> Result<Vec<LabelExamples>> {
        Ok(sqlx::query_as(
            "SELECT l.id, l.name, l.color, COUNT(*) AS examples
             FROM labels l JOIN document_labels dl ON dl.label_id = l.id AND dl.origin = 'user'
             WHERE l.user_id = $1 GROUP BY l.id ORDER BY examples DESC, LOWER(l.name)",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn label_model(&self, user_id: Uuid) -> Result<Option<Vec<u8>>> {
        let model: Option<Option<Vec<u8>>> =
            sqlx::query_scalar("SELECT model FROM label_learning WHERE user_id = $1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(model.flatten())
    }

    /// Learning that a stopped server left unfinished is asked for again.
    pub async fn resume_label_learning(&self) -> Result<()> {
        sqlx::query(
            "UPDATE label_learning SET wanted_at = COALESCE(wanted_at, started_at), started_at = NULL
             WHERE started_at IS NOT NULL",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Users who asked for it, waiting longest first.
    pub async fn wanted_label_learning(&self) -> Result<Vec<Uuid>> {
        Ok(sqlx::query_scalar(
            "SELECT user_id FROM label_learning WHERE wanted_at IS NOT NULL AND mode <> 'off'
             ORDER BY wanted_at",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Users whose labels changed enough since the model last learned from them.
    pub async fn due_label_learning(&self) -> Result<Vec<Uuid>> {
        let sql = format!(
            "WITH given AS (
                 SELECT l.user_id, COUNT(*) AS n, MAX(dl.created_at) AS newest
                 FROM document_labels dl JOIN labels l ON l.id = dl.label_id
                 WHERE dl.origin = 'user' AND l.user_id IS NOT NULL GROUP BY l.user_id
             ), refused AS (
                 SELECT l.user_id, COUNT(*) AS n
                 FROM document_label_removals r JOIN labels l ON l.id = r.label_id
                 WHERE r.origin = 'user' GROUP BY l.user_id
             )
             SELECT u.user_id
             FROM (SELECT user_id FROM given
                   UNION SELECT user_id FROM label_learning WHERE model IS NOT NULL) u
             LEFT JOIN given g ON g.user_id = u.user_id
             LEFT JOIN refused r ON r.user_id = u.user_id
             LEFT JOIN label_learning s ON s.user_id = u.user_id
             CROSS JOIN LATERAL (
                 SELECT ABS(COALESCE(g.n, 0) - COALESCE(s.seen_labels, 0))
                        + ABS(COALESCE(r.n, 0) - COALESCE(s.seen_removals, 0)) AS changes) c
             WHERE COALESCE(s.mode, 'suggest') <> 'off'
               -- One that began long ago was lost.
               AND (s.started_at IS NULL OR s.started_at < NOW() - INTERVAL '30 minutes')
               AND (g.newest IS NULL OR g.newest < NOW() - INTERVAL '{QUIET}')
               AND (s.trained_at IS NULL OR s.trained_at < NOW() - INTERVAL '{PAUSE}')
               AND (c.changes >= {MANY_CHANGES}
                    OR s.model IS NOT NULL AND s.model_version <> {MODEL_VERSION}
                    OR s.trained_at < NOW() - INTERVAL '{FEW_CHANGES}'
                       AND (c.changes > 0 OR g.newest > s.trained_at))"
        );
        Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_all(&self.pool)
            .await?)
    }

    /// Notes that learning begins.
    pub async fn begin_label_learning(&self, user_id: Uuid) -> Result<Beginning> {
        Ok(sqlx::query_as(
            "INSERT INTO label_learning (user_id, started_at) VALUES ($1, NOW())
             ON CONFLICT (user_id) DO UPDATE SET started_at = NOW(), wanted_at = NULL
             RETURNING started_at,
                 (SELECT COUNT(*) FROM document_labels dl JOIN labels l ON l.id = dl.label_id
                  WHERE l.user_id = $1 AND dl.origin = 'user') AS labels,
                 (SELECT COUNT(*) FROM document_label_removals r JOIN labels l ON l.id = r.label_id
                  WHERE l.user_id = $1 AND r.origin = 'user') AS removals",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Stores what was learned; with `learned` empty, learning failed and the last model stays.
    /// Either way it is not tried again before something changes.
    pub async fn end_label_learning(
        &self,
        user_id: Uuid,
        beginning: Beginning,
        learned: Option<(&[u8], &[Tested], usize)>,
    ) -> Result<()> {
        let (model, report, documents) = match learned {
            Some((model, report, documents)) => (Some(model), Some(Json(report)), Some(documents)),
            None => (None, None, None),
        };
        sqlx::query(
            "UPDATE label_learning SET started_at = NULL, trained_at = $2, seen_labels = $3,
                 seen_removals = $4, model = COALESCE($5, model),
                 model_version = CASE WHEN $5 IS NULL THEN model_version ELSE $8 END, report = COALESCE($6, report),
                 documents = COALESCE($7, documents),
                 took_ms = EXTRACT(EPOCH FROM clock_timestamp() - $2) * 1000
             WHERE user_id = $1",
        )
        .bind(user_id)
        .bind(beginning.started_at)
        .bind(beginning.labels)
        .bind(beginning.removals)
        .bind(model)
        .bind(report)
        .bind(documents.map(|n| n as i32))
        .bind(i32::from(MODEL_VERSION))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// At most `limit` documents to learn from, and what each says of which label.
    pub async fn label_library(&self, user_id: Uuid, limit: i64) -> Result<Library> {
        // A document has a reading as soon as it has text.
        let documents: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT d.id, EXISTS (SELECT 1 FROM document_labels dl
                                  WHERE dl.document_id = d.id AND dl.origin = 'user')
                       OR EXISTS (SELECT 1 FROM document_label_removals r
                                  WHERE r.document_id = d.id AND r.origin = 'user')
                       AS labelled
             FROM documents d JOIN document_readings t ON t.document_id = d.id
             WHERE d.user_id = $1 ORDER BY labelled DESC, d.created_at DESC, d.id LIMIT $2",
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        let (documents, labelled): (Vec<Uuid>, Vec<bool>) = documents.into_iter().unzip();
        let said: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT dl.label_id, dl.document_id, dl.origin
             FROM document_labels dl JOIN labels l ON l.id = dl.label_id
             WHERE l.user_id = $1 AND dl.document_id = ANY($2)
             UNION ALL
             SELECT r.label_id, r.document_id, 'refused'
             FROM document_label_removals r JOIN labels l ON l.id = r.label_id
             WHERE l.user_id = $1 AND r.document_id = ANY($2) AND r.origin = 'user'
             ORDER BY 1, 2",
        )
        .bind(user_id)
        .bind(&documents)
        .fetch_all(&self.pool)
        .await?;
        let places: HashMap<Uuid, usize> = documents.iter().copied().zip(0..).collect();
        let mut lessons: Vec<Lesson> = Vec::new();
        for (label_id, document_id, origin) in said {
            if lessons.last().is_none_or(|l| l.label_id != label_id) {
                lessons.push(Lesson {
                    label_id,
                    ..Lesson::default()
                });
            }
            let Some(lesson) = lessons.last_mut() else {
                continue;
            };
            let list = match origin.as_str() {
                "user" => &mut lesson.given,
                "refused" => &mut lesson.refused,
                _ => &mut lesson.unsure,
            };
            list.push(places[&document_id]);
        }
        lessons.retain(|l| !l.given.is_empty());
        Ok(Library {
            documents,
            labelled,
            lessons,
        })
    }

    /// What the model reads of the user's documents, in no particular order. Those without text
    /// are left out.
    pub async fn label_papers(&self, user_id: Uuid, ids: &[Uuid]) -> Result<Vec<(Uuid, Paper)>> {
        let rows: Vec<PaperRow> = sqlx::query_as(
            "SELECT d.id, d.original_filename AS name, s.correspondent AS issuer,
                    s.document_type AS kind, t.text
             FROM documents d JOIN document_details s ON s.document_id = d.id
             CROSS JOIN LATERAL (
                 SELECT LEFT(COALESCE(NULLIF(d.ocr_text, ''), d.content, ''), $3) AS text) t
             WHERE d.user_id = $1 AND d.id = ANY($2) AND t.text <> ''",
        )
        .bind(user_id)
        .bind(ids)
        .bind(TEXT_CHARS)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(PaperRow::paper).collect())
    }

    /// Documents that got new text or details, longest waiting first, with their owners.
    pub async fn waiting_label_checks(
        &self,
        limit: i64,
    ) -> Result<Vec<(Uuid, Uuid, DateTime<Utc>)>> {
        Ok(sqlx::query_as(
            "SELECT document_id, user_id, since FROM label_checks
             -- One that could not be read for its kind has its text all the same.
             WHERE ready OR since < NOW() - INTERVAL '10 minutes' ORDER BY since LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Done with a document, unless it changed again since it was looked up.
    pub async fn end_label_check(&self, document_id: Uuid, since: DateTime<Utc>) -> Result<()> {
        sqlx::query("DELETE FROM label_checks WHERE document_id = $1 AND since = $2")
            .bind(document_id)
            .bind(since)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Gives a document the labels the model is sure of: not those it has, nor any that was
    /// taken off it. Returns how many.
    pub async fn give_learned_labels(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        judged: &[Judged],
    ) -> Result<u64> {
        // Whoever takes a label off waits for this, or this for them: what they said is then seen.
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM documents WHERE id = $1 FOR UPDATE")
            .bind(document_id)
            .execute(&mut *tx)
            .await?;
        let mut given = 0;
        for label in judged.iter().filter(|j| j.sure) {
            let row = sqlx::query(
                "INSERT INTO document_labels (document_id, label_id, origin, because)
                 SELECT d.id, l.id, 'model', $4 FROM documents d, labels l
                 WHERE d.id = $1 AND l.id = $2 AND d.user_id = $3 AND l.user_id = $3
                   AND NOT EXISTS (SELECT 1 FROM document_label_removals r
                                   WHERE r.document_id = d.id AND r.label_id = l.id)
                 ON CONFLICT (document_id, label_id) DO NOTHING",
            )
            .bind(document_id)
            .bind(label.label_id)
            .bind(user_id)
            .bind(&label.because)
            .execute(&mut *tx)
            .await?;
            given += row.rows_affected();
        }
        tx.commit().await?;
        Ok(given)
    }

    /// Of the labels the model names, those the user has not decided on for this document, then
    /// those a machine gave it.
    pub async fn open_label_suggestions(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        judged: &[Judged],
    ) -> Result<Vec<LabelSuggestion>> {
        #[derive(FromRow)]
        struct Row {
            label_id: Uuid,
            name: String,
            color: String,
            background_color: Option<String>,
            icon: Option<String>,
            origin: Option<String>,
            because: Option<Vec<String>>,
        }
        let named: Vec<Uuid> = judged.iter().map(|j| j.label_id).collect();
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT l.id AS label_id, l.name, l.color, l.background_color, l.icon, dl.origin,
                    dl.because
             FROM labels l
             LEFT JOIN document_labels dl ON dl.label_id = l.id AND dl.document_id = $2
             WHERE l.user_id = $1
               AND (dl.origin IN ('ai', 'model')
                    OR dl.origin IS NULL AND l.id = ANY($3) AND NOT EXISTS (
                        SELECT 1 FROM document_label_removals r
                        WHERE r.document_id = $2 AND r.label_id = l.id))
             ORDER BY dl.origin IS NOT NULL, array_position($3, l.id), LOWER(l.name)",
        )
        .bind(user_id)
        .bind(document_id)
        .bind(&named)
        .fetch_all(&self.pool)
        .await?;
        let suggestion = |row: Row| {
            let now = judged.iter().find(|j| j.label_id == row.label_id);
            LabelSuggestion {
                label_id: row.label_id,
                name: row.name,
                color: row.color,
                background_color: row.background_color,
                icon: row.icon,
                given_by: row.origin,
                sure: now.is_some_and(|j| j.sure),
                because: row
                    .because
                    .or_else(|| now.map(|j| j.because.clone()))
                    .unwrap_or_default(),
            }
        };
        Ok(rows.into_iter().map(suggestion).collect())
    }

    /// Remembers that a label does not belong on a document, and takes it off if a machine put
    /// it there. False when the user has no such document or label.
    pub async fn refuse_label(
        &self,
        user_id: Uuid,
        document_id: Uuid,
        label_id: Uuid,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM documents WHERE id = $1 AND user_id = $2 FOR UPDATE")
            .bind(document_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let refused = sqlx::query(
            "WITH pair AS (
                 SELECT d.id AS document_id, l.id AS label_id FROM documents d, labels l
                 WHERE d.id = $2 AND l.id = $3 AND d.user_id = $1 AND l.user_id = $1
             ), taken AS (
                 DELETE FROM document_labels dl USING pair p
                 WHERE dl.document_id = p.document_id AND dl.label_id = p.label_id
             )
             INSERT INTO document_label_removals (document_id, label_id)
             SELECT document_id, label_id FROM pair
             ON CONFLICT (document_id, label_id) DO UPDATE SET origin = 'user'",
        )
        .bind(user_id)
        .bind(document_id)
        .bind(label_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(refused.rows_affected() > 0)
    }
}
