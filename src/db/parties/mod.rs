//! People and organisations. Every query is scoped to the owner.
//!
//! A merged record keeps its own facts and links and is read through the record it was merged
//! into, so whatever takes a record's id looks at its members: itself and what was merged into it.

mod accounts;
mod facts;
mod linking;

pub(super) use facts::replace_proposals;
pub use facts::StoredFact;
pub(super) use linking::{settle_document, settle_document_with};

use anyhow::Result;
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::Database;
use crate::models::parties::{DuplicatePair, PartyDocument, PartyOrder, PartyRef, PartySummary};
use crate::parties::catalogue::{catalogue, FieldShape, PartyKind};
use crate::parties::facts::NewFact;
use crate::parties::services;

/// The ids of `$1` and of the records merged into it.
const MEMBERS: &str = "(SELECT m.id FROM parties m WHERE m.id = $1 OR m.merged_into = $1)";

#[derive(Debug, FromRow)]
struct PartyRow {
    id: Uuid,
    kind: String,
    name: String,
}

impl From<PartyRow> for PartyRef {
    fn from(row: PartyRow) -> Self {
        Self {
            id: row.id,
            kind: kind(&row.kind),
            name: row.name,
        }
    }
}

/// The column is limited to the two kinds by the schema.
fn kind(value: &str) -> PartyKind {
    PartyKind::parse(value).unwrap_or(PartyKind::Person)
}

/// The keys of every field of a shape, of people and organisations.
fn fields_of(shape: FieldShape) -> Vec<&'static str> {
    let fields = catalogue().fields.iter();
    fields
        .filter(|f| f.shape == shape)
        .map(|f| f.key.as_str())
        .collect()
}

/// Serialises changes to which records exist and which are merged.
pub(super) async fn lock_records(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('parties:' || $1::text, 0))")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Waits for changes that are under way, and holds the next ones up until `tx` ends.
pub(super) async fn await_changes(tx: &mut Transaction<'_, Postgres>, user_id: Uuid) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended('parties:' || $1::text, 0))")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn insert_party(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    kind: PartyKind,
    name: &str,
) -> Result<Uuid> {
    Ok(sqlx::query_scalar(
        "INSERT INTO parties (user_id, kind, name, norm) VALUES ($1, $2, $3, LOWER(unaccent($3)))
         RETURNING id",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(name)
    .fetch_one(&mut **tx)
    .await?)
}

/// When a record was made and last changed, and in how many documents it appears.
#[derive(Debug, FromRow)]
pub struct PartyHeader {
    pub id: Uuid,
    pub kind: String,
    pub name: String,
    pub document_count: i64,
    pub off_diagram: bool,
    pub is_self: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// Two records that may be one, and where what they share is recorded. A name has a field only
/// when it is a hidden one.
#[derive(Debug)]
pub struct LookAlike {
    pub pair: DuplicatePair,
    pub field: Option<String>,
    pub service: Option<String>,
}

/// Fields with a name that is hidden until asked for.
fn secret_names() -> Vec<&'static str> {
    let fields = catalogue().fields.iter();
    fields
        .filter(|f| f.secret && f.key.starts_with("name."))
        .map(|f| f.key.as_str())
        .collect()
}

impl Database {
    /// The user's records whose name contains `query`, or that have the number, phone or email
    /// `exact`. People are sorted by given name, which Vietnamese names end with.
    pub async fn list_parties(
        &self,
        user_id: Uuid,
        kind: Option<PartyKind>,
        query: Option<&str>,
        exact: &[String],
        order: PartyOrder,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<PartySummary>, i64)> {
        const MATCHING: &str = "FROM parties p WHERE p.user_id = $1 AND p.merged_into IS NULL AND NOT p.tentative
             AND ($2::text IS NULL OR p.kind = $2)
             AND ($3::text IS NULL
                  OR p.id IN (SELECT n.party_id FROM party_known_names n
                              WHERE n.user_id = $1 AND strpos(n.norm, LOWER(unaccent($3))) > 0)
                  OR p.id IN (SELECT COALESCE(m.merged_into, m.id) FROM party_facts f
                              JOIN parties m ON m.id = f.party_id
                              WHERE f.user_id = $1 AND f.status = 'accepted' AND f.norm = ANY($4)))";
        const BY_NAME: &str =
            "CASE WHEN p.kind = 'person' THEN substring(p.norm FROM '[^ ]+$') ELSE p.norm END,
             p.norm, p.id";
        const RECENT: &str = "(SELECT COALESCE(SUM(power(0.5, EXTRACT(EPOCH FROM NOW() - d.created_at) / 7776000)), 0)
              FROM document_parties l JOIN parties m ON m.id = l.party_id
              JOIN documents d ON d.id = l.document_id
              WHERE (m.id = p.id OR m.merged_into = p.id) AND NOT l.dismissed) DESC,";
        let first = match order {
            PartyOrder::Name => "",
            PartyOrder::Recent => RECENT,
        };
        let kind = kind.map(PartyKind::as_str);
        let sql = format!(
            "WITH page AS (
                 SELECT p.* {MATCHING}
                 ORDER BY {first} {BY_NAME}
                 LIMIT $5 OFFSET $6
             ), known AS (
                 SELECT page.id AS record_id, f.field, f.value, f.status, f.start_text, f.document_id,
                        f.end_text, f.created_at
                 FROM page JOIN parties m ON m.id = page.id OR m.merged_into = page.id
                 JOIN party_facts f ON f.party_id = m.id
             )
             SELECT p.id, p.kind, p.name, p.updated_at,
                    (SELECT k.value FROM known k WHERE k.record_id = p.id AND k.status = 'accepted'
                       AND k.field IN ('employment.title', 'occupation', 'org_type') AND k.value <> ''
                     ORDER BY k.end_text IS NOT NULL, k.field, k.created_at DESC LIMIT 1) AS description,
                    (SELECT k.document_id FROM known k WHERE k.record_id = p.id AND k.status = 'accepted'
                       AND k.field IN ('photo', 'logo') AND k.document_id IS NOT NULL
                     ORDER BY k.created_at DESC LIMIT 1) AS photo_document_id,
                    (SELECT k.start_text FROM known k WHERE k.record_id = p.id AND k.status = 'accepted'
                       AND k.field IN ('birth.date', 'founding.date') LIMIT 1) AS birth_date,
                    (SELECT k.start_text FROM known k WHERE k.record_id = p.id AND k.status = 'accepted'
                       AND k.field = 'death.date' LIMIT 1) AS death_date,
                    (SELECT COUNT(DISTINCT l.document_id) FROM document_parties l
                     JOIN parties m ON m.id = l.party_id
                     WHERE (m.id = p.id OR m.merged_into = p.id) AND NOT l.dismissed) AS document_count,
                    (SELECT COUNT(*) FROM known k WHERE k.record_id = p.id AND k.status = 'proposed')
                        AS proposed_count
             FROM page p
             ORDER BY {first} {BY_NAME}"
        );
        let parties = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(kind)
            .bind(query)
            .bind(exact)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) {MATCHING}")))
            .bind(user_id)
            .bind(kind)
            .bind(query)
            .bind(exact)
            .fetch_one(&self.pool)
            .await?;
        Ok((parties, total))
    }

    /// The record `id` is read through: itself, or the one it was merged into.
    pub async fn party_header(&self, user_id: Uuid, id: Uuid) -> Result<Option<PartyHeader>> {
        Ok(sqlx::query_as(
            "SELECT p.id, p.kind, p.name, p.created_at, p.updated_at, p.off_diagram,
                    p.is_self OR EXISTS (SELECT 1 FROM parties m WHERE m.merged_into = p.id AND m.is_self)
                        AS is_self,
                    (SELECT COUNT(DISTINCT l.document_id) FROM document_parties l
                     JOIN parties m ON m.id = l.party_id
                     WHERE (m.id = p.id OR m.merged_into = p.id) AND NOT l.dismissed) AS document_count
             FROM parties p WHERE p.user_id = $1 AND NOT p.tentative
               AND p.id = (SELECT COALESCE(merged_into, id) FROM parties WHERE id = $2 AND user_id = $1)",
        )
        .bind(user_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// The records merged into `id`.
    pub async fn merged_parties(&self, id: Uuid) -> Result<Vec<PartyRef>> {
        let rows: Vec<PartyRow> = sqlx::query_as(
            "SELECT id, kind, name FROM parties WHERE merged_into = $1 ORDER BY norm",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// The user's records that go by exactly this name.
    pub async fn parties_named(
        &self,
        user_id: Uuid,
        kind: PartyKind,
        name: &str,
    ) -> Result<Vec<Uuid>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT party_id FROM party_known_names
             WHERE user_id = $1 AND kind = $2 AND norm = LOWER(unaccent($3))",
        )
        .bind(user_id)
        .bind(kind.as_str())
        .bind(name)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Every name a record goes by, as written.
    pub async fn party_names(&self, id: Uuid) -> Result<Vec<String>> {
        Ok(
            sqlx::query_scalar("SELECT name FROM party_known_names WHERE party_id = $1")
                .bind(id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// The user's records holding one of these numbers, phones or emails.
    pub async fn parties_with_numbers(
        &self,
        user_id: Uuid,
        kind: PartyKind,
        numbers: &[String],
    ) -> Result<Vec<Uuid>> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT COALESCE(p.merged_into, p.id)
             FROM party_facts f JOIN parties p ON p.id = f.party_id
             WHERE f.user_id = $1 AND p.kind = $2 AND f.status = 'accepted' AND f.norm = ANY($3)
               AND (f.field LIKE 'id.%' OR f.field IN ('phone', 'email'))",
        )
        .bind(user_id)
        .bind(kind.as_str())
        .bind(numbers)
        .fetch_all(&self.pool)
        .await?)
    }

    /// The user's records holding one of these accounts, each a service and an identifier. One
    /// number at two banks is two accounts.
    pub async fn parties_with_accounts(
        &self,
        user_id: Uuid,
        kind: PartyKind,
        accounts: &[(Option<String>, String)],
    ) -> Result<Vec<Uuid>> {
        let (services, norms): (Vec<Option<&str>>, Vec<&str>) = accounts
            .iter()
            .map(|(service, norm)| (service.as_deref(), norm.as_str()))
            .unzip();
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT COALESCE(p.merged_into, p.id)
             FROM unnest($3::text[], $4::text[]) AS wanted(service, norm)
             JOIN party_facts f ON f.norm = wanted.norm AND f.service IS NOT DISTINCT FROM wanted.service
             JOIN parties p ON p.id = f.party_id
             WHERE f.user_id = $1 AND p.kind = $2 AND f.status = 'accepted' AND f.field = ANY($5)",
        )
        .bind(user_id)
        .bind(kind.as_str())
        .bind(services)
        .bind(norms)
        .bind(fields_of(FieldShape::Account))
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn create_party(
        &self,
        user_id: Uuid,
        kind: PartyKind,
        name: &str,
        facts: &[NewFact],
    ) -> Result<Uuid> {
        let mut tx = self.pool.begin().await?;
        let id = insert_party(&mut tx, user_id, kind, name).await?;
        for fact in facts {
            facts::insert(&mut tx, user_id, id, fact).await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Renames a record. The old name is kept as another name, so documents that print it are
    /// still recognised.
    pub async fn rename_party(&self, user_id: Uuid, id: Uuid, name: &str) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let old: Option<(String, String, bool)> = sqlx::query_as(
            "SELECT kind, name, norm = LOWER(unaccent($3)) FROM parties
             WHERE id = $1 AND user_id = $2 FOR UPDATE",
        )
        .bind(id)
        .bind(user_id)
        .bind(name)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((old_kind, old_name, same)) = old else {
            return Ok(false);
        };
        if !same {
            let field = match kind(&old_kind) {
                PartyKind::Person => "name.alias",
                PartyKind::Organization => "name.trading",
            };
            facts::insert_unless_known(&mut tx, user_id, id, &NewFact::text(field, &old_name))
                .await?;
        }
        sqlx::query(
            "UPDATE parties SET name = $2, norm = LOWER(unaccent($2)), updated_at = NOW() WHERE id = $1",
        )
        .bind(id)
        .bind(name)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Deletes a record, everything merged into it, and their facts. Documents are kept, and so is
    /// what other records say about it ("worked at EVN, 2010 to 2015"): by its name, and with the
    /// capacity ("adviser") that stood in place of the name in the note. An account keeps its
    /// number, and the name of who looked after it goes into the note.
    pub async fn delete_party(&self, user_id: Uuid, id: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock_records(&mut tx, user_id).await?;
        sqlx::query(
            "UPDATE party_facts f SET related_party_id = NULL, updated_at = NOW(),
                    value = CASE WHEN said.named OR f.details IS NOT NULL THEN f.value ELSE said.name END,
                    norm = CASE WHEN said.named OR f.details IS NOT NULL THEN f.norm ELSE said.norm END,
                    note = CASE WHEN f.details IS NOT NULL THEN concat_ws('; ', f.note, said.name)
                                WHEN said.named THEN f.note
                                ELSE NULLIF(concat_ws('; ', NULLIF(f.value, ''), f.note), '') END
             FROM (SELECT r.id, gone.name, gone.norm,
                          r.norm IN (SELECT n.norm FROM party_known_names n WHERE n.party_id = gone.id) AS named
                   FROM parties gone JOIN parties member ON gone.id IN (member.id, member.merged_into)
                   JOIN party_facts r ON r.related_party_id = member.id
                   WHERE gone.id = $1 AND gone.user_id = $2) said
             WHERE f.id = said.id",
        )
        .bind(id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        let deleted =
            sqlx::query("DELETE FROM parties WHERE id = $1 AND user_id = $2 AND NOT tentative")
                .bind(id)
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(deleted.rows_affected() > 0)
    }

    /// Makes `other` part of `into`. False unless both are separate records of the user's and of
    /// one kind.
    pub async fn merge_parties(&self, user_id: Uuid, into: Uuid, other: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock_records(&mut tx, user_id).await?;
        let merged = sqlx::query(
            "UPDATE parties p SET merged_into = a.id, updated_at = NOW()
             FROM parties a, parties b
             WHERE a.id = $2 AND b.id = $3 AND a.id <> b.id AND a.kind = b.kind
               AND a.user_id = $1 AND b.user_id = $1
               AND a.merged_into IS NULL AND b.merged_into IS NULL
               AND (p.id = b.id OR p.merged_into = b.id)",
        )
        .bind(user_id)
        .bind(into)
        .bind(other)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(merged.rows_affected() > 0)
    }

    /// Makes a merged record stand on its own again, and remembers that the two are not the same.
    pub async fn separate_party(&self, user_id: Uuid, id: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        lock_records(&mut tx, user_id).await?;
        let from: Option<Uuid> = sqlx::query_scalar(
            "UPDATE parties p SET merged_into = NULL, updated_at = NOW()
             FROM parties old WHERE old.id = p.id AND p.id = $1 AND p.user_id = $2
               AND old.merged_into IS NOT NULL
             RETURNING old.merged_into",
        )
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(from) = from else {
            return Ok(false);
        };
        insert_distinct(&mut tx, user_id, id, from).await?;
        super::faces::relink(&mut tx, user_id, &[id, from]).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Remembers that two records that look alike are different parties.
    pub async fn mark_parties_distinct(&self, user_id: Uuid, a: Uuid, b: Uuid) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let known = insert_distinct(&mut tx, user_id, a, b).await?;
        tx.commit().await?;
        Ok(known)
    }

    /// Records that share a name, number, account, phone or email and were not told apart.
    pub async fn duplicate_parties(
        &self,
        user_id: Uuid,
        only: Option<PartyKind>,
        limit: i64,
    ) -> Result<Vec<LookAlike>> {
        #[derive(FromRow)]
        struct Row {
            low_id: Uuid,
            low_name: String,
            high_id: Uuid,
            high_name: String,
            kind: String,
            shown: String,
            field: Option<String>,
            service: Option<String>,
        }
        let rows: Vec<Row> = sqlx::query_as(
            "WITH marks AS (
                 SELECT party_id, kind, 'name' AS sort, norm, name AS shown, NULL::text AS field,
                        NULL::text AS service
                 FROM party_known_names WHERE user_id = $1
                 UNION
                 SELECT COALESCE(p.merged_into, p.id), p.kind,
                        CASE WHEN f.field = ANY($4) THEN 'account' WHEN f.field IN ('phone', 'email') THEN f.field
                             ELSE 'number' END,
                        f.norm, f.value, f.field, f.service
                 FROM party_facts f JOIN parties p ON p.id = f.party_id
                 WHERE f.user_id = $1 AND f.status = 'accepted' AND f.norm <> ''
                   AND (f.field LIKE 'id.%' OR f.field IN ('phone', 'email') OR f.service = ANY($5)
                        OR f.field = 'bank_account' AND f.service IS NULL)
             ), pairs AS (
                 SELECT a.party_id AS low, b.party_id AS high,
                        (ARRAY_AGG(a.shown ORDER BY a.sort, a.shown, a.field, a.service))[1] AS shown,
                        (ARRAY_AGG(a.field ORDER BY a.sort, a.shown, a.field, a.service))[1] AS field,
                        (ARRAY_AGG(a.service ORDER BY a.sort, a.shown, a.field, a.service))[1] AS service
                 FROM marks a JOIN marks b
                   ON b.sort = a.sort AND b.norm = a.norm AND b.kind = a.kind AND a.party_id < b.party_id
                      AND b.service IS NOT DISTINCT FROM a.service
                 GROUP BY a.party_id, b.party_id
             )
             SELECT a.id AS low_id, a.name AS low_name, b.id AS high_id, b.name AS high_name, a.kind, pairs.shown,
                    COALESCE(pairs.field,
                             (SELECT f.field FROM party_facts f JOIN parties m ON m.id = f.party_id
                              WHERE COALESCE(m.merged_into, m.id) IN (a.id, b.id) AND f.status = 'accepted'
                                AND f.field = ANY($6) AND f.norm = LOWER(unaccent(pairs.shown))
                              LIMIT 1)) AS field,
                    pairs.service
             FROM pairs JOIN parties a ON a.id = pairs.low JOIN parties b ON b.id = pairs.high
             WHERE NOT EXISTS (SELECT 1 FROM party_distinct_pairs d
                               WHERE d.low_id = pairs.low AND d.high_id = pairs.high)
               AND ($3::text IS NULL OR a.kind = $3)
             ORDER BY a.norm, a.id, b.id LIMIT $2",
        )
        .bind(user_id)
        .bind(limit)
        .bind(only.map(PartyKind::as_str))
        .bind(fields_of(FieldShape::Account))
        .bind(services::telling_keys())
        .bind(secret_names())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| LookAlike {
                pair: DuplicatePair {
                    first: PartyRef {
                        id: r.low_id,
                        kind: kind(&r.kind),
                        name: r.low_name,
                    },
                    second: PartyRef {
                        id: r.high_id,
                        kind: kind(&r.kind),
                        name: r.high_name,
                    },
                    reason: r.shown,
                },
                field: r.field,
                service: r.service,
            })
            .collect())
    }

    /// The documents of a record, newest first by the date they carry.
    pub async fn party_documents(
        &self,
        id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<PartyDocument>> {
        let sql = format!(
            "SELECT * FROM (
                 SELECT DISTINCT ON (d.id) d.id AS document_id, d.original_filename AS name,
                        p.document_type, p.summary, p.document_date, l.roles, l.printed_name, l.origin,
                        l.reason, d.created_at
                 FROM document_parties l JOIN documents d ON d.id = l.document_id
                 LEFT JOIN document_profiles p ON p.document_id = d.id
                 WHERE l.party_id IN {MEMBERS} AND NOT l.dismissed
                 ORDER BY d.id, cardinality(l.roles) DESC
             ) found
             ORDER BY COALESCE(document_date, created_at::date) DESC, document_id LIMIT $2 OFFSET $3"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?)
    }
}

async fn insert_distinct(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    a: Uuid,
    b: Uuid,
) -> Result<bool> {
    let inserted: Option<bool> = sqlx::query_scalar(
        "INSERT INTO party_distinct_pairs (low_id, high_id)
         SELECT LEAST(a.id, b.id), GREATEST(a.id, b.id) FROM parties a, parties b
         WHERE a.id = $2 AND b.id = $3 AND a.id <> b.id AND a.user_id = $1 AND b.user_id = $1
         ON CONFLICT (low_id, high_id) DO UPDATE SET low_id = EXCLUDED.low_id RETURNING TRUE",
    )
    .bind(user_id)
    .bind(a)
    .bind(b)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(inserted.is_some())
}
