//! Document names, metadata, entities and links. Every query is scoped to the owner.

use anyhow::Result;
use sqlx::Postgres;
use uuid::Uuid;

use super::Database;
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

/// Most automatic links one document gets.
const MAX_AUTO_LINKS: i64 = 8;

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
        let profile = sqlx::query_as::<_, DocumentProfile>(
            "SELECT d.id AS document_id, d.original_filename AS name,
                    NULLIF(p.source_filename, d.original_filename) AS source_filename,
                    p.suggested_name, p.summary, p.document_type, p.correspondent, p.document_date,
                    p.language, COALESCE(p.custom_metadata, '{}'::jsonb) AS custom_metadata,
                    COALESCE(p.locked_fields, '{}') AS locked_fields, p.ai_model,
                    COALESCE(p.ai_input_truncated, FALSE) AS ai_input_truncated, p.analyzed_at,
                    j.status AS analysis_status, j.error AS analysis_error
             FROM documents d
             LEFT JOIN document_profiles p ON p.document_id = d.id
             LEFT JOIN ai_jobs j ON j.document_id = d.id
             WHERE d.id = $1 AND d.user_id = $2",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(profile) = profile else {
            return Ok(None);
        };
        let entities = sqlx::query_as::<_, DocumentEntity>(
            "SELECT kind, name, role FROM document_entities WHERE document_id = $1 ORDER BY kind, name",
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
            ("language", changes.language.as_ref().map(Option::is_some)),
        ];
        let pick = |set: bool| -> Vec<&str> {
            touched
                .iter()
                .filter(|(_, state)| *state == Some(set))
                .map(|(field, _)| *field)
                .collect()
        };
        let (locked, unlocked) = (pick(true), pick(false));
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
        .execute(&mut *tx)
        .await?;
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
                     'name', d.original_filename, 'summary', p.summary,
                     'document_type', p.document_type, 'correspondent', p.correspondent,
                     'document_date', p.document_date, 'language', p.language,
                     'tags', COALESCE((SELECT jsonb_agg(l.name ORDER BY l.name) FROM document_labels dl
                                       JOIN labels l ON l.id = dl.label_id
                                       WHERE dl.document_id = d.id), '[]'::jsonb)),
                 'corrected_fields', to_jsonb(p.locked_fields))
             FROM document_profiles p JOIN documents d ON d.id = p.document_id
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

/// Replaces a document's entities and the automatic links they imply.
///
/// Two documents are linked when they share an identifier (an invoice or contract number) or at
/// least two other entities. Entities found in many of the user's documents say nothing about any
/// pair (their own name, their employer) and are ignored, though an identifier may recur for
/// years: a contract number is on every monthly bill. The rarer the shared ones, the stronger
/// the link.
pub(super) async fn replace_entities_and_links(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    document_id: Uuid,
    user_id: Uuid,
    entities: &[FoundEntity],
) -> Result<()> {
    sqlx::query("DELETE FROM document_entities WHERE document_id = $1")
        .bind(document_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO document_entities (document_id, user_id, kind, name, norm, role, number)
         SELECT $1, $2, e.kind, e.name, LOWER(unaccent(e.name)), e.role, e.number
         FROM unnest($3::text[], $4::text[], $5::text[], $6::text[]) AS e(kind, name, role, number)
         ON CONFLICT DO NOTHING",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(entities.iter().map(|e| e.kind).collect::<Vec<_>>())
    .bind(entities.iter().map(|e| e.name.as_str()).collect::<Vec<_>>())
    .bind(
        entities
            .iter()
            .map(|e| e.role.as_deref())
            .collect::<Vec<_>>(),
    )
    .bind(
        entities
            .iter()
            .map(|e| e.number.as_deref())
            .collect::<Vec<_>>(),
    )
    .execute(&mut **tx)
    .await?;
    // Links made from the other end by a later document are kept: they are about this pair too.
    sqlx::query(
        "DELETE FROM document_links WHERE source_id = $1 AND origin = 'auto' AND NOT dismissed",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "WITH corpus AS (
             SELECT COUNT(DISTINCT document_id)::float8 AS n FROM document_entities WHERE user_id = $2
         ), shared AS (
             SELECT mine.kind, mine.norm, mine.name,
                    (SELECT COUNT(*) FROM document_entities e
                     WHERE e.user_id = $2 AND e.kind = mine.kind AND e.norm = mine.norm)::float8 AS df
             FROM document_entities mine WHERE mine.document_id = $1
         ), related AS (
             SELECT other.document_id,
                    SUM(LN((c.n + 1) / s.df) * CASE WHEN s.kind = 'identifier' THEN 3
                                                    WHEN s.kind = 'topic' THEN 0.5 ELSE 1 END) AS score,
                    string_agg(s.name, ', ' ORDER BY s.df, s.name) AS reason
             FROM shared s CROSS JOIN corpus c
             JOIN document_entities other
               ON other.user_id = $2 AND other.kind = s.kind AND other.norm = s.norm
              AND other.document_id <> $1
             WHERE s.df <= GREATEST(CASE WHEN s.kind = 'identifier' THEN 50 ELSE 5 END, c.n * 0.1)
             GROUP BY other.document_id
             HAVING BOOL_OR(s.kind = 'identifier') OR COUNT(*) >= 2
         )
         INSERT INTO document_links (user_id, source_id, target_id, origin, reason, score)
         SELECT $2, $1, document_id, 'auto', LEFT(reason, 500), score
         FROM related ORDER BY score DESC, document_id LIMIT $3
         ON CONFLICT DO NOTHING",
    )
    .bind(document_id)
    .bind(user_id)
    .bind(MAX_AUTO_LINKS)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
