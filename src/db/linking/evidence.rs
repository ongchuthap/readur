//! What stands behind a link, and where a record is named.

use std::collections::HashMap;

use anyhow::Result;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

use super::super::Database;
use super::network::MEMBERS_OF_PAPERS;
use crate::linking::score::Reason;
use crate::models::linking::{EvidenceDocument, LikelyRecord, LinkedDocument, NetworkParty};
use crate::models::parties::FactDocument;
use crate::parties::catalogue::PartyKind;

#[derive(FromRow)]
struct Party {
    id: Uuid,
    kind: String,
    name: String,
    tentative: bool,
}

impl From<Party> for NetworkParty {
    fn from(row: Party) -> Self {
        Self {
            id: row.id,
            kind: PartyKind::parse(&row.kind).unwrap_or(PartyKind::Person),
            name: row.name,
            tentative: row.tentative,
        }
    }
}

/// A statement about two records as it is stored.
#[derive(Debug, FromRow)]
pub struct StatedFact {
    pub id: Uuid,
    pub subject: Uuid,
    pub subject_kind: String,
    pub object: Uuid,
    pub field: String,
    pub note: Option<String>,
    pub start_text: Option<String>,
    pub end_text: Option<String>,
    pub status: String,
    pub origin: String,
    pub rule_key: Option<String>,
    pub quote: Option<String>,
    pub quote_start: Option<i32>,
    pub quote_end: Option<i32>,
    pub document_id: Option<Uuid>,
    pub document_name: Option<String>,
}

/// A name found in a document.
#[derive(Debug, FromRow)]
pub struct FoundName {
    pub kind: String,
    pub name: String,
    pub norm: String,
    pub party_id: Option<Uuid>,
    pub settled_by: Option<String>,
    pub why: Option<Value>,
}

/// A text of the user's that may name somebody.
#[derive(Debug, FromRow)]
pub struct WrittenText {
    /// `comment`, `document_note` or `record_note`
    pub place: String,
    pub content: String,
    pub document_id: Option<Uuid>,
    pub document_name: Option<String>,
    pub party_id: Option<Uuid>,
    pub day: NaiveDate,
}

impl Database {
    /// Records of the user's by id, tentative ones too. An id of a merged one gives the record
    /// it is part of.
    pub async fn network_parties(
        &self,
        user_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NetworkParty>> {
        #[derive(FromRow)]
        struct Row {
            asked: Uuid,
            #[sqlx(flatten)]
            party: Party,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT own.id AS asked, p.id, p.kind, p.name, p.tentative
             FROM parties own JOIN parties p ON p.id = COALESCE(own.merged_into, own.id)
             WHERE own.user_id = $1 AND own.id = ANY($2)",
        )
        .bind(user_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.asked, r.party.into()))
            .collect())
    }

    /// Reads the notes kept with names (`document_entities.why`), one list for each.
    pub async fn likely_parties(
        &self,
        user_id: Uuid,
        why: Vec<Option<&Value>>,
    ) -> Result<Vec<Vec<LikelyRecord>>> {
        #[derive(Deserialize)]
        struct Kept {
            party_id: Uuid,
            bits: f64,
            reasons: Vec<Reason>,
        }
        let kept: Vec<Vec<Kept>> = why
            .into_iter()
            .map(|why| {
                why.and_then(|w| serde_json::from_value(w.clone()).ok())
                    .unwrap_or_default()
            })
            .collect();
        let ids: Vec<Uuid> = kept.iter().flatten().map(|k| k.party_id).collect();
        let parties = if ids.is_empty() {
            HashMap::new()
        } else {
            self.network_parties(user_id, &ids).await?
        };
        let read = |k: Kept| {
            Some(LikelyRecord {
                party: parties.get(&k.party_id)?.clone(),
                probability: (1.0 / (1.0 + (-k.bits).exp2())) as f32,
                reasons: k.reasons,
            })
        };
        Ok(kept
            .into_iter()
            .map(|list| list.into_iter().filter_map(read).collect())
            .collect())
    }

    /// Everything stated or proposed about two records, decided or not but not rejected.
    pub async fn facts_between(&self, user_id: Uuid, a: Uuid, b: Uuid) -> Result<Vec<StatedFact>> {
        Ok(sqlx::query_as(
            "WITH said AS (
                 SELECT f.*, COALESCE(p.merged_into, p.id, s.party_id) AS subject,
                        COALESCE(p.kind, f.subject_kind) AS of_kind,
                        COALESCE(r.merged_into, r.id, o.party_id) AS object
                 FROM party_facts f
                 LEFT JOIN parties p ON p.id = f.party_id
                 LEFT JOIN parties r ON r.id = f.related_party_id
                 LEFT JOIN document_entities s ON f.party_id IS NULL AND s.document_id = f.document_id
                      AND s.kind = f.subject_kind AND s.norm = f.subject_norm
                 LEFT JOIN document_entities o ON f.related_party_id IS NULL AND f.status = 'proposed'
                      AND o.document_id = f.document_id AND o.norm = f.norm
                      AND o.kind IN ('person', 'organization')
                 WHERE f.user_id = $1 AND f.status <> 'rejected'
             )
             SELECT f.id, f.subject, f.of_kind AS subject_kind, f.object, f.field, f.note, f.start_text,
                    f.end_text, f.status, f.origin, f.rule_key, f.quote, f.quote_start, f.quote_end,
                    d.id AS document_id, d.original_filename AS document_name
             FROM said f LEFT JOIN documents d ON d.id = f.document_id
             WHERE (f.subject = $2 AND f.object = $3) OR (f.subject = $3 AND f.object = $2)
             ORDER BY f.status, f.field, f.created_at, f.id LIMIT 100",
        )
        .bind(user_id)
        .bind(a)
        .bind(b)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Documents two records are both in, newest first, and how many there are.
    pub async fn documents_between(
        &self,
        user_id: Uuid,
        a: Uuid,
        b: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<EvidenceDocument>, i64)> {
        #[derive(FromRow)]
        struct Row {
            #[sqlx(flatten)]
            document: EvidenceDocument,
            total: i64,
        }
        let sql = format!(
            "WITH members AS ({MEMBERS_OF_PAPERS}), roles AS (
                 SELECT m.document_id, m.party, r.role FROM members m LEFT JOIN unnest(m.roles) AS r(role) ON TRUE
                 WHERE m.party IN ($2, $3)
             ), one AS (
                 SELECT document_id, party, COALESCE(ARRAY_AGG(DISTINCT role) FILTER (WHERE role IS NOT NULL), '{{}}') AS roles
                 FROM roles GROUP BY document_id, party
             )
             SELECT d.id, d.original_filename AS name, COALESCE(k.document_date, r.paper_day, f.taken_at::date) AS date,
                    f.document_id IS NOT NULL AS is_photo, a.roles AS a_roles, b.roles AS b_roles,
                    COUNT(*) OVER () AS total
             FROM one a JOIN one b ON b.document_id = a.document_id AND b.party = $3
             JOIN documents d ON d.id = a.document_id
             LEFT JOIN document_profiles k ON k.document_id = d.id
             LEFT JOIN document_readings r ON r.document_id = d.id
             LEFT JOIN photos f ON f.document_id = d.id AND f.is_photo
             WHERE a.party = $2
             ORDER BY COALESCE(k.document_date, r.paper_day, f.taken_at::date, d.created_at::date) DESC, d.id
             LIMIT $4 OFFSET $5"
        );
        let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(a)
            .bind(b)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let total = rows.first().map_or(0, |r| r.total);
        Ok((rows.into_iter().map(|r| r.document).collect(), total))
    }

    /// The names found in one document, and whether its text is still to be read.
    pub async fn names_found(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<(Vec<FoundName>, bool)> {
        let names = sqlx::query_as(
            "SELECT e.kind, e.name, e.norm, COALESCE(p.merged_into, p.id) AS party_id, e.settled_by, e.why
             FROM document_entities e LEFT JOIN parties p ON p.id = e.party_id
             WHERE e.document_id = $1 AND e.user_id = $2 AND e.kind IN ('person', 'organization')
               AND (e.settled_by IS DISTINCT FROM 'decided' OR e.party_id IS NOT NULL)
             ORDER BY e.text_start NULLS LAST, e.kind, e.norm",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let pending: Option<bool> = sqlx::query_scalar(
            "SELECT due IS NOT NULL FROM document_readings WHERE document_id = $1 AND user_id = $2",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok((names, pending.unwrap_or(false)))
    }

    /// The text of one of the user's documents, as the reader shows it, and its name.
    pub async fn text_of_document(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Option<(String, String)>> {
        Ok(sqlx::query_as(
            "SELECT original_filename::text, COALESCE(NULLIF(ocr_text, ''), content, '') FROM documents
             WHERE id = $1 AND user_id = $2",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn linked_documents(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<LinkedDocument>> {
        Ok(sqlx::query_as(
            "SELECT o.id, o.original_filename AS name, COALESCE(k.document_date, r.paper_day) AS date,
                    l.origin, l.reason
             FROM document_links l
             JOIN documents o ON o.id = CASE WHEN l.source_id = $1 THEN l.target_id ELSE l.source_id END
             LEFT JOIN document_profiles k ON k.document_id = o.id
             LEFT JOIN document_readings r ON r.document_id = o.id
             WHERE (l.source_id = $1 OR l.target_id = $1) AND l.user_id = $2 AND NOT l.dismissed
             ORDER BY (l.origin = 'user') DESC, l.score DESC, l.created_at DESC, l.id",
        )
        .bind(document_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Who one document names, with the roles they have in it.
    pub async fn members_of_document(
        &self,
        user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<(Uuid, Vec<String>)>> {
        let sql = format!(
            "SELECT m.party, COALESCE(ARRAY_AGG(DISTINCT r.role) FILTER (WHERE r.role IS NOT NULL), '{{}}')
             FROM ({MEMBERS_OF_PAPERS}) m LEFT JOIN unnest(m.roles) AS r(role) ON TRUE
             WHERE m.document_id = $2 GROUP BY m.party ORDER BY m.party"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(document_id)
            .fetch_all(&self.pool)
            .await?)
    }

    /// Birth, death and sex of people as recorded, then the birthday their papers print when all
    /// agree on the year: `(record, field, value)`.
    pub async fn life_facts(
        &self,
        user_id: Uuid,
        parties: &[Uuid],
    ) -> Result<Vec<(Uuid, String, String)>> {
        Ok(sqlx::query_as(
            "SELECT party, field, value FROM (
             SELECT COALESCE(p.merged_into, p.id) AS party, f.field, 0 AS doubt, f.created_at,
                    COALESCE(NULLIF(CASE WHEN f.field = 'gender' THEN f.norm ELSE f.start_text END, ''), f.value)
                        AS value
             FROM party_facts f JOIN parties p ON p.id = f.party_id
             WHERE f.user_id = $1 AND COALESCE(p.merged_into, p.id) = ANY($2) AND f.status = 'accepted'
               AND f.field IN ('birth.date', 'death.date', 'gender')
             UNION ALL
             SELECT party, 'birth.date', 1, NULL, MAX(value) FROM (
                 SELECT COALESCE(p.merged_into, p.id) AS party,
                        COALESCE(e.found->'rule'->>'birth', e.found->'rule'->>'year') AS value
                 FROM document_entities e JOIN parties p ON p.id = e.party_id
                 WHERE e.user_id = $1 AND COALESCE(p.merged_into, p.id) = ANY($2)
             ) printed
             GROUP BY party HAVING COUNT(DISTINCT LEFT(value, 4)) = 1
             ) known ORDER BY doubt, created_at",
        )
        .bind(user_id)
        .bind(parties)
        .fetch_all(&self.pool)
        .await?)
    }

    /// The user's only document of each name, with or without the ending of its file name.
    pub async fn documents_named(
        &self,
        user_id: Uuid,
        names: &[String],
    ) -> Result<Vec<(String, FactDocument)>> {
        let rows: Vec<(String, Uuid, String)> = sqlx::query_as(
            "SELECT n.name, MIN(d.id::text)::uuid, MIN(d.original_filename)
             FROM unnest($2::text[]) AS n(name)
             JOIN documents d ON d.user_id = $1
              AND LOWER(unaccent(n.name)) IN (LOWER(unaccent(d.original_filename)),
                      LOWER(unaccent(regexp_replace(d.original_filename, '\\.[A-Za-z0-9]{1,5}$', ''))))
             GROUP BY n.name HAVING COUNT(*) = 1",
        )
        .bind(user_id)
        .bind(names)
        .fetch_all(&self.pool)
        .await?;
        let read = |(asked, id, name)| (asked, FactDocument { id, name });
        Ok(rows.into_iter().map(read).collect())
    }

    /// What the user wrote that has all the words of one of these names: comments, notes on
    /// documents and notes on records, but for those of the `secret` fields.
    pub async fn texts_naming(
        &self,
        user_id: Uuid,
        norms: &[String],
        secret: &[&str],
    ) -> Result<Vec<WrittenText>> {
        let patterns: Vec<String> = norms
            .iter()
            .map(|n| format!("%{}%", n.replace(['\\', '%', '_'], " ").trim()))
            .collect();
        Ok(sqlx::query_as(
            "SELECT * FROM (
                 SELECT 'comment' AS place, c.content, d.id AS document_id, d.original_filename::text AS document_name,
                        NULL::uuid AS party_id, c.updated_at::date AS day
                 FROM document_comments c JOIN documents d ON d.id = c.document_id
                 WHERE d.user_id = $1
                 UNION ALL
                 SELECT 'document_note', concat_ws(E'\\n', CASE WHEN 'summary' = ANY(k.locked_fields) THEN k.summary END,
                                                   (SELECT string_agg(v.value, E'\\n') FROM jsonb_each_text(k.custom_metadata) v)),
                        d.id, d.original_filename::text, NULL, k.updated_at::date
                 FROM document_profiles k JOIN documents d ON d.id = k.document_id
                 WHERE d.user_id = $1
                 UNION ALL
                 SELECT 'record_note', concat_ws(E'\\n', f.note, CASE WHEN f.value LIKE '%[[%' THEN f.value END),
                        NULL, NULL, COALESCE(p.merged_into, p.id), f.updated_at::date
                 FROM party_facts f JOIN parties p ON p.id = f.party_id
                 WHERE f.user_id = $1 AND f.status = 'accepted' AND f.origin <> 'rule'
                   AND f.field <> ALL($3)
             ) written
             WHERE LOWER(unaccent(content)) LIKE ANY($2)
             ORDER BY day DESC, place, document_id LIMIT 200",
        )
        .bind(user_id)
        .bind(patterns)
        .bind(secret)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Documents that name a record, with the words around the name, newest first.
    pub async fn documents_naming(
        &self,
        user_id: Uuid,
        party: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<NamingDocument>, i64)> {
        #[derive(FromRow)]
        struct Row {
            #[sqlx(flatten)]
            document: NamingDocument,
            total: i64,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT *, COUNT(*) OVER () AS total FROM (
                 SELECT DISTINCT ON (d.id) d.id, d.original_filename::text AS name, e.quote,
                        COALESCE(k.document_date, r.paper_day) AS date, d.created_at
                 FROM document_entities e JOIN parties p ON p.id = e.party_id
                 JOIN documents d ON d.id = e.document_id
                 LEFT JOIN document_profiles k ON k.document_id = d.id
                 LEFT JOIN document_readings r ON r.document_id = d.id
                 WHERE e.user_id = $1 AND (p.id = $2 OR p.merged_into = $2)
                 ORDER BY d.id, e.quote IS NULL, e.norm
             ) found ORDER BY COALESCE(date, created_at::date) DESC, id LIMIT $3 OFFSET $4",
        )
        .bind(user_id)
        .bind(party)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let total = rows.first().map_or(0, |r| r.total);
        Ok((rows.into_iter().map(|r| r.document).collect(), total))
    }
}

/// A document that names a record.
#[derive(Debug, FromRow)]
pub struct NamingDocument {
    pub id: Uuid,
    pub name: String,
    pub quote: Option<String>,
    pub date: Option<NaiveDate>,
}
