//! Document names, metadata, entities and links. Every query is scoped to the owner.

use anyhow::Result;
use sqlx::Postgres;
use uuid::Uuid;

use super::linking::{self, Seen};
use super::Database;
use crate::knowledge::naming;
use crate::models::knowledge::{
    DocumentEntity, DocumentKnowledge, DocumentLink, DocumentProfile, UpdateDocumentProfile,
};

/// A name found in a document by analysis.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundEntity {
    pub kind: &'static str,
    pub name: String,
    /// What a person or organisation is to the document.
    pub role: Option<String>,
    /// The ID number or tax code printed with it.
    pub number: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinkOutcome {
    Linked(Uuid),
    DocumentNotFound,
}

impl Database {
    /// Everything known about one of the user's documents; `None` when they have no such document.
    pub async fn document_knowledge(
        &self,
        document_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<DocumentKnowledge>> {
        #[derive(sqlx::FromRow)]
        struct Row {
            #[sqlx(flatten)]
            profile: DocumentProfile,
            subject: Option<String>,
        }
        let row: Option<Row> = sqlx::query_as(
            "SELECT d.id AS document_id, d.original_filename AS name,
                    NULLIF(p.source_filename, d.original_filename) AS source_filename,
                    p.suggested_name, s.summary, s.document_type, s.correspondent, s.document_number,
                    s.document_date, s.due_date, s.signer, s.subject, p.language, COALESCE(p.custom_metadata, '{}'::jsonb) AS custom_metadata,
                    COALESCE(p.locked_fields, '{}') AS locked_fields, p.ai_model,
                    COALESCE(p.ai_input_truncated, FALSE) AS ai_input_truncated, p.analyzed_at,
                    j.status AS analysis_status, j.error AS analysis_error
             FROM documents d
             JOIN document_details s ON s.document_id = d.id
             LEFT JOIN document_profiles p ON p.document_id = d.id
             LEFT JOIN ai_jobs j ON j.document_id = d.id
             WHERE d.id = $1 AND d.user_id = $2",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(Row {
            mut profile,
            subject,
        }) = row
        else {
            return Ok(None);
        };
        if profile.suggested_name.is_none() {
            profile.suggested_name = naming::from_letterhead(&profile, subject.as_deref());
        }
        let entities = sqlx::query_as::<_, DocumentEntity>(
            "SELECT kind, name, role FROM document_entities
             WHERE document_id = $1 AND kind NOT IN ('phone', 'email') ORDER BY kind, name",
        )
        .bind(document_id)
        .fetch_all(&self.pool)
        .await?;
        let links = sqlx::query_as::<_, DocumentLink>(
            "SELECT l.id, o.id AS document_id, o.original_filename AS document_name, l.origin,
                    l.reason, l.created_at
             FROM document_links l
             JOIN documents o ON o.id = CASE WHEN l.source_id = $1 THEN l.target_id ELSE l.source_id END
             WHERE (l.source_id = $1 OR l.target_id = $1) AND l.user_id = $2 AND NOT l.dismissed
             ORDER BY (l.origin = 'user') DESC, l.score DESC, l.created_at DESC",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let group_ids = sqlx::query_scalar(
            "SELECT i.group_id FROM document_group_items i
             JOIN document_groups g ON g.id = i.group_id
             WHERE i.document_id = $1 AND g.user_id = $2 ORDER BY LOWER(g.name)",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(Some(DocumentKnowledge {
            profile,
            entities,
            links,
            group_ids,
        }))
    }

    /// Applies hand-made changes, locking each field that is set (and unlocking each that is
    /// cleared). `name` must already be a complete file name. False when the user has no such
    /// document.
    pub async fn update_document_profile(
        &self,
        document_id: Uuid,
        user_id: Uuid,
        name: Option<&str>,
        changes: &UpdateDocumentProfile,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let owned =
            sqlx::query("SELECT 1 FROM documents WHERE id = $1 AND user_id = $2 FOR UPDATE")
                .bind(document_id)
                .bind(user_id)
                .fetch_optional(&mut *tx)
                .await?;
        if owned.is_none() {
            return Ok(false);
        }
        if let Some(name) = name {
            rename(&mut tx, document_id, name).await?;
        }

        let touched = [
            ("name", name.map(|_| true)),
            ("summary", changes.summary.as_ref().map(Option::is_some)),
            (
                "document_type",
                changes.document_type.as_ref().map(Option::is_some),
            ),
            (
                "correspondent",
                changes.correspondent.as_ref().map(Option::is_some),
            ),
            (
                "document_date",
                changes.document_date.as_ref().map(Option::is_some),
            ),
            ("due_date", changes.due_date.as_ref().map(Option::is_some)),
            ("language", changes.language.as_ref().map(Option::is_some)),
            (
                "document_number",
                changes.document_number.as_ref().map(Option::is_some),
            ),
            ("signer", changes.signer.as_ref().map(Option::is_some)),
        ];
        let pick = |set: bool| -> Vec<&str> {
            touched
                .iter()
                .filter(|(_, state)| *state == Some(set))
                .map(|(field, _)| *field)
                .collect()
        };
        let (mut locked, mut unlocked) = (pick(true), pick(false));
        // What was read in the paper would come straight back, so emptying it keeps it empty.
        let emptied = emptied_readings(&mut tx, document_id, &unlocked).await?;
        unlocked.retain(|field| !emptied.iter().any(|e| e == field));
        locked.extend(emptied.iter().map(String::as_str));
        let custom = serde_json::Value::Object(changes.custom_metadata.clone().unwrap_or_default());

        sqlx::query(
            "INSERT INTO document_profiles (document_id) VALUES ($1) ON CONFLICT DO NOTHING",
        )
        .bind(document_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE document_profiles SET
                 summary = CASE WHEN $2 THEN $3 ELSE summary END,
                 document_type = CASE WHEN $4 THEN $5 ELSE document_type END,
                 correspondent = CASE WHEN $6 THEN $7 ELSE correspondent END,
                 document_date = CASE WHEN $8 THEN $9 ELSE document_date END,
                 language = CASE WHEN $10 THEN $11 ELSE language END,
                 custom_metadata = jsonb_strip_nulls(custom_metadata || $12),
                 locked_fields = ARRAY(
                     SELECT DISTINCT f FROM unnest(locked_fields || $13::text[]) f
                     WHERE f <> ALL($14::text[]) ORDER BY f),
                 document_number = CASE WHEN $15 THEN $16 ELSE document_number END,
                 signer = CASE WHEN $17 THEN $18 ELSE signer END,
                 due_date = CASE WHEN $19 THEN $20 ELSE due_date END,
                 updated_at = NOW()
             WHERE document_id = $1",
        )
        .bind(document_id)
        .bind(changes.summary.is_some())
        .bind(changes.summary.clone().flatten())
        .bind(changes.document_type.is_some())
        .bind(changes.document_type.clone().flatten())
        .bind(changes.correspondent.is_some())
        .bind(changes.correspondent.clone().flatten())
        .bind(changes.document_date.is_some())
        .bind(changes.document_date.flatten())
        .bind(changes.language.is_some())
        .bind(changes.language.clone().flatten())
        .bind(custom)
        .bind(locked)
        .bind(unlocked)
        .bind(changes.document_number.is_some())
        .bind(changes.document_number.clone().flatten())
        .bind(changes.signer.is_some())
        .bind(changes.signer.clone().flatten())
        .bind(changes.due_date.is_some())
        .bind(changes.due_date.flatten())
        .execute(&mut *tx)
        .await?;
        if changes.due_date.is_some() {
            super::rules::remind_again(&mut tx, document_id).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Links two of the user's documents. Linking a pair that is already linked, or whose link
    /// was dismissed, makes it a hand-made link.
    pub async fn link_documents(
        &self,
        user_id: Uuid,
        source_id: Uuid,
        target_id: Uuid,
        reason: Option<&str>,
    ) -> Result<LinkOutcome> {
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO document_links (user_id, source_id, target_id, origin, reason)
             SELECT $1, a.id, b.id, 'user', $4 FROM documents a, documents b
             WHERE a.id = $2 AND b.id = $3 AND a.user_id = $1 AND b.user_id = $1
             ON CONFLICT (LEAST(source_id, target_id), GREATEST(source_id, target_id)) DO UPDATE
             SET origin = 'user', dismissed = FALSE,
                 reason = COALESCE(EXCLUDED.reason, document_links.reason)
             RETURNING id",
        )
        .bind(user_id)
        .bind(source_id)
        .bind(target_id)
        .bind(reason)
        .fetch_optional(&self.pool)
        .await?;
        Ok(id.map_or(LinkOutcome::DocumentNotFound, LinkOutcome::Linked))
    }

    /// Removes a link for good: the pair is remembered so analysis does not link it again.
    pub async fn unlink_documents(&self, user_id: Uuid, link_id: Uuid) -> Result<bool> {
        let removed = sqlx::query(
            "UPDATE document_links SET dismissed = TRUE, origin = 'auto'
             WHERE id = $1 AND user_id = $2 AND NOT dismissed",
        )
        .bind(link_id)
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(removed.rows_affected() > 0)
    }

    /// The user's analysed documents as training examples: the text, what the model answered and
    /// what the metadata is now, corrections included. Newest first, a page at a time.
    pub async fn training_examples(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<serde_json::Value>> {
        Ok(sqlx::query_scalar(
            "SELECT jsonb_build_object(
                 'document_id', d.id,
                 'text', COALESCE(NULLIF(d.ocr_text, ''), d.content),
                 'predicted', p.ai_output,
                 'model', p.ai_model,
                 'final', jsonb_build_object(
                     'name', d.original_filename, 'summary', s.summary,
                     'document_type', s.document_type, 'correspondent', s.correspondent,
                     'document_number', s.document_number, 'signer', s.signer,
                     'document_date', s.document_date, 'language', p.language,
                     'tags', COALESCE((SELECT jsonb_agg(l.name ORDER BY l.name) FROM document_labels dl
                                       JOIN labels l ON l.id = dl.label_id
                                       WHERE dl.document_id = d.id), '[]'::jsonb)),
                 'corrected_fields', to_jsonb(p.locked_fields))
             FROM document_profiles p JOIN documents d ON d.id = p.document_id
             JOIN document_details s ON s.document_id = d.id
             WHERE d.user_id = $1 AND p.ai_output IS NOT NULL
             ORDER BY p.analyzed_at DESC, d.id LIMIT $2 OFFSET $3",
        )
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?)
    }
}

/// Those of `cleared` that show what was read in the paper, not something entered by hand.
async fn emptied_readings(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    document_id: Uuid,
    cleared: &[&str],
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT v.field FROM document_readings r
         CROSS JOIN LATERAL (VALUES
             ('document_type', r.paper_kind), ('correspondent', r.paper_issuer),
             ('document_number', r.paper_number), ('document_date', r.paper_day::text),
             ('due_date', r.paper_due::text),
             ('signer', r.paper_signer), ('summary', r.paper_subject)) AS v(field, found)
         WHERE r.document_id = $1 AND v.found IS NOT NULL AND v.field = ANY($2)
           AND NOT EXISTS (SELECT 1 FROM document_profiles p
                           WHERE p.document_id = $1 AND v.field = ANY(p.locked_fields))",
    )
    .bind(document_id)
    .bind(cleared)
    .fetch_all(&mut **tx)
    .await?)
}

/// Renames a document, remembering the name it arrived with.
pub(super) async fn rename(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    document_id: Uuid,
    name: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO document_profiles (document_id, source_filename)
         SELECT id, original_filename FROM documents WHERE id = $1
         ON CONFLICT (document_id) DO UPDATE
         SET source_filename = COALESCE(document_profiles.source_filename, EXCLUDED.source_filename)",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE documents SET original_filename = $2, updated_at = NOW() WHERE id = $1")
        .bind(document_id)
        .bind(name)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Replaces what analysis found in a document. What the rules found stays.
pub(super) async fn replace_entities(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    entities: &[FoundEntity],
) -> Result<()> {
    let names = entities.iter().map(|e| {
        let seen = Seen {
            role: e.role.clone(),
            number: e.number.clone(),
            ..Seen::default()
        };
        serde_json::json!({"kind": e.kind, "name": e.name, "seen": seen})
    });
    linking::replace_source(tx, document_id, user_id, "ai", names.collect()).await
}
