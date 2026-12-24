//! What is known about a record, one row per statement.

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{types::Json, FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::super::linking::relation_fields;
use super::super::Database;
use super::{accounts, kind, MEMBERS};
use crate::linking::stats::Trust;
use crate::models::parties::PartyRef;
use crate::models::party_accounts::AccountDetails;
use crate::parties::catalogue::PartyKind;
use crate::parties::dates::{self, Span};
use crate::parties::facts::{NewFact, Origin, Proposal};

/// A fact as read back, with the names of what it points to.
#[derive(Debug, Clone, FromRow)]
pub struct StoredFact {
    pub id: Uuid,
    pub party_id: Uuid,
    pub party_kind: String,
    pub party_name: String,
    pub field: String,
    pub label: Option<String>,
    pub value: String,
    pub norm: String,
    pub related_id: Option<Uuid>,
    pub related_kind: Option<String>,
    pub related_name: Option<String>,
    pub start_text: Option<String>,
    pub start_min: Option<NaiveDate>,
    pub start_max: Option<NaiveDate>,
    pub end_text: Option<String>,
    pub end_min: Option<NaiveDate>,
    pub end_max: Option<NaiveDate>,
    pub place: Option<String>,
    pub number: Option<String>,
    pub issuer: Option<String>,
    pub note: Option<String>,
    pub document_id: Option<Uuid>,
    pub document_name: Option<String>,
    pub quote: Option<String>,
    pub service: Option<String>,
    pub details: Option<Json<AccountDetails>>,
    pub origin: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl StoredFact {
    pub fn party(&self) -> PartyRef {
        PartyRef {
            id: self.party_id,
            kind: kind(&self.party_kind),
            name: self.party_name.clone(),
        }
    }

    pub fn related(&self) -> Option<PartyRef> {
        Some(PartyRef {
            id: self.related_id?,
            kind: kind(self.related_kind.as_deref()?),
            name: self.related_name.clone()?,
        })
    }
}

/// Facts `f` of records `p`, both read through the record they were merged into.
pub(super) const SELECT: &str = "SELECT f.id, p.id AS party_id, p.kind AS party_kind, p.name AS party_name, f.field,
        f.label, f.value, f.norm, r.id AS related_id, r.kind AS related_kind, r.name AS related_name,
        f.start_text, f.start_min, f.start_max, f.end_text, f.end_min, f.end_max, f.place, f.number,
        f.issuer, f.note, f.document_id, d.original_filename AS document_name, f.quote,
        f.service, f.details, f.origin, f.status, f.created_at, f.updated_at
     FROM party_facts f
     JOIN parties own ON own.id = f.party_id
     JOIN parties p ON p.id = COALESCE(own.merged_into, own.id)
     LEFT JOIN parties other ON other.id = f.related_party_id
     LEFT JOIN parties r ON r.id = COALESCE(other.merged_into, other.id)
     LEFT JOIN documents d ON d.id = f.document_id
     WHERE ";

const INSERT: &str = "INSERT INTO party_facts (user_id, party_id, subject_kind, subject_name, subject_norm,
        field, label, value, norm, related_party_id, start_text, start_min, start_max, end_text, end_min,
        end_max, place, number, issuer, note, document_id, quote, origin, status, service, details)
     SELECT $1, $2, $3, $4, LOWER(unaccent($4)), $5, $6, $7, COALESCE($8, LOWER(unaccent($7))), $9,
        $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25";

/// The record already says this, or once rejected it. Statements without a value (an event known
/// only by its day) are told apart by their day, a vaguer one adding nothing; a relation is also
/// known by the other's name. An account is the same number or name at the same service, whoever
/// looks after it.
const UNLESS_KNOWN: &str = " WHERE NOT EXISTS (
        SELECT 1 FROM party_facts k WHERE k.user_id = $1 AND k.field = $5
          AND k.party_id IN (SELECT m.id FROM parties m WHERE m.id = $2 OR m.merged_into = $2)
          AND ($24::text IS NULL OR k.service = $24)
          AND ((k.norm = COALESCE($8, LOWER(unaccent($7)))
                AND ($9 IS NULL OR $25::jsonb IS NOT NULL OR k.related_party_id = $9)
                AND (k.norm <> '' OR k.start_min IS NOT DISTINCT FROM $11
                     OR (k.start_min >= $11 AND k.start_max <= $12)))
               OR ($9 IS NULL AND $25::jsonb IS NULL AND $7 <> '' AND k.related_party_id IN (
                       SELECT n.party_id FROM party_known_names n
                       WHERE n.user_id = $1 AND n.norm = LOWER(unaccent($7))))))";

/// Who a fact is about: a record, or a name (kind, name) that has none yet.
#[derive(Debug, Clone, Copy)]
enum Subject<'a> {
    Party(Uuid),
    Name(PartyKind, &'a str),
}

async fn run_insert(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    subject: Subject<'_>,
    fact: &NewFact,
    unless_known: bool,
) -> Result<Option<Uuid>> {
    let sql = format!(
        "{INSERT}{} RETURNING id",
        if unless_known { UNLESS_KNOWN } else { "" }
    );
    let span = |text: &Option<String>| text.as_deref().map(dates::span).unwrap_or_default();
    let (start, end): (Span, Span) = (span(&fact.start), span(&fact.end));
    let (party_id, name) = match subject {
        Subject::Party(id) => (Some(id), None),
        Subject::Name(kind, name) => (None, Some((kind, name))),
    };
    let id: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(party_id)
        .bind(name.map(|n| n.0.as_str()))
        .bind(name.map(|n| n.1))
        .bind(&fact.field)
        .bind(&fact.label)
        .bind(&fact.value)
        .bind(&fact.norm)
        .bind(fact.related_party_id)
        .bind(&fact.start)
        .bind(start.min)
        .bind(start.max)
        .bind(&fact.end)
        .bind(end.min)
        .bind(end.max)
        .bind(&fact.place)
        .bind(&fact.number)
        .bind(&fact.issuer)
        .bind(&fact.note)
        .bind(fact.document_id)
        .bind(&fact.quote)
        .bind(fact.origin.as_str())
        .bind(if fact.proposed {
            "proposed"
        } else {
            "accepted"
        })
        .bind(&fact.service)
        .bind(fact.details.as_ref().map(Json))
        .fetch_optional(&mut **tx)
        .await?;
    if let Some(id) = id {
        accounts::set_logins(tx, id, &fact.logins).await?;
    }
    Ok(id)
}

pub(super) async fn insert(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    party_id: Uuid,
    fact: &NewFact,
) -> Result<()> {
    run_insert(tx, user_id, Subject::Party(party_id), fact, false).await?;
    Ok(())
}

/// True when the statement was new.
pub(super) async fn insert_unless_known(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    party_id: Uuid,
    fact: &NewFact,
) -> Result<bool> {
    let id = run_insert(tx, user_id, Subject::Party(party_id), fact, true).await?;
    Ok(id.is_some())
}

/// Replaces what an analysis of `document_id` proposed before. The proposals are about names;
/// settling the document gives them to the records the names stand for.
pub(crate) async fn replace_proposals(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
    document_id: Uuid,
    proposals: &[Proposal],
) -> Result<()> {
    sqlx::query(
        "DELETE FROM party_facts WHERE document_id = $1 AND status = 'proposed' AND origin = 'ai'",
    )
    .bind(document_id)
    .execute(&mut **tx)
    .await?;
    for Proposal { kind, name, fact } in proposals {
        let fact = NewFact {
            document_id: Some(document_id),
            origin: Origin::Ai,
            proposed: true,
            ..fact.clone()
        };
        run_insert(tx, user_id, Subject::Name(*kind, name), &fact, false).await?;
    }
    Ok(())
}

impl Database {
    /// Everything recorded about a record and its members, accepted or proposed.
    pub async fn party_facts(&self, id: Uuid) -> Result<Vec<StoredFact>> {
        let sql = format!(
            "{SELECT} f.party_id IN {MEMBERS} AND f.status <> 'rejected'
             ORDER BY f.field, f.end_text IS NOT NULL, f.start_min DESC NULLS LAST, f.created_at"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn party_fact(&self, user_id: Uuid, fact_id: Uuid) -> Result<Option<StoredFact>> {
        let sql = format!("{SELECT} f.id = $1 AND f.user_id = $2");
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(fact_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Accepted relations of other records that point to this one.
    pub async fn incoming_relations(&self, id: Uuid) -> Result<Vec<StoredFact>> {
        let sql = format!(
            "{SELECT} f.related_party_id IN {MEMBERS} AND f.status = 'accepted' AND p.id <> $1
             ORDER BY f.field, p.norm"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_all(&self.pool)
            .await?)
    }

    /// Accepted facts of every record of the user's; for reminders and export.
    pub async fn all_party_facts(&self, user_id: Uuid) -> Result<Vec<StoredFact>> {
        let sql = format!("{SELECT} f.user_id = $1 AND f.status = 'accepted' ORDER BY p.norm, p.id, f.field, f.created_at");
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?)
    }

    /// Proposed facts about records, those of one record together, and how many there are.
    /// What rules read that have always been right is not asked about.
    pub async fn proposed_facts(
        &self,
        user_id: Uuid,
        only: Option<PartyKind>,
        limit: i64,
    ) -> Result<(Vec<StoredFact>, i64)> {
        let trust = self.rule_trust(user_id).await?;
        let trusted = trust.iter().filter(|(_, trust)| **trust == Trust::Trusted);
        let trusted: Vec<&str> = trusted.map(|(rule, _)| rule.as_str()).collect();
        // "Hưng's mother is Nhàn" and "Nhàn's child is Hưng" are one question.
        let asked = "WITH asked AS (
             SELECT id FROM (
                 SELECT f.id, ROW_NUMBER() OVER (
                     PARTITION BY CASE WHEN f.field = ANY($4) THEN stated_as(f.field, p.norm, f.norm)
                                       ELSE f.id::text END
                     ORDER BY f.note IS NULL, f.field = 'rel.child', f.created_at, f.id) AS turn
                 FROM party_facts f JOIN parties own ON own.id = f.party_id
                 JOIN parties p ON p.id = COALESCE(own.merged_into, own.id)
                 WHERE f.user_id = $1 AND f.status = 'proposed' AND ($2::text IS NULL OR p.kind = $2)
                   AND (f.rule_key IS NULL OR f.rule_key <> ALL($3))
             ) proposed WHERE turn = 1)";
        let relations = relation_fields();
        let kind = only.map(PartyKind::as_str);
        let sql = format!(
            "{asked} {SELECT} f.id IN (SELECT id FROM asked)
             ORDER BY p.norm, p.id, f.field, f.created_at LIMIT $5"
        );
        let facts = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .bind(kind)
            .bind(&trusted)
            .bind(&relations)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        let total = format!("{asked} SELECT COUNT(*) FROM asked");
        let total = sqlx::query_scalar(sqlx::AssertSqlSafe(total))
            .bind(user_id)
            .bind(kind)
            .bind(&trusted)
            .bind(&relations)
            .fetch_one(&self.pool)
            .await?;
        Ok((facts, total))
    }

    /// Adds facts to one of the user's records; those it already has are left out. Returns how
    /// many were new.
    pub async fn add_party_facts(
        &self,
        user_id: Uuid,
        party_id: Uuid,
        facts: &[NewFact],
    ) -> Result<u32> {
        let mut tx = self.pool.begin().await?;
        let mut added = 0;
        for fact in facts {
            added += u32::from(insert_unless_known(&mut tx, user_id, party_id, fact).await?);
        }
        touch(&mut tx, party_id).await?;
        tx.commit().await?;
        Ok(added)
    }

    /// Rewrites a fact. What someone edited is theirs: it is accepted, whoever proposed it.
    pub async fn update_party_fact(&self, user_id: Uuid, id: Uuid, fact: &NewFact) -> Result<bool> {
        let span = |text: &Option<String>| text.as_deref().map(dates::span).unwrap_or_default();
        let (start, end) = (span(&fact.start), span(&fact.end));
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE party_facts SET field = $3, label = $4, value = $5,
                 norm = COALESCE($6, LOWER(unaccent($5))), related_party_id = $7, start_text = $8,
                 start_min = $9, start_max = $10, end_text = $11, end_min = $12, end_max = $13,
                 place = $14, number = $15, issuer = $16, note = $17, document_id = $18,
                 service = $19, details = $20,
                 status = 'accepted', updated_at = NOW()
             WHERE id = $1 AND user_id = $2 AND party_id IS NOT NULL",
        )
        .bind(id)
        .bind(user_id)
        .bind(&fact.field)
        .bind(&fact.label)
        .bind(&fact.value)
        .bind(&fact.norm)
        .bind(fact.related_party_id)
        .bind(&fact.start)
        .bind(start.min)
        .bind(start.max)
        .bind(&fact.end)
        .bind(end.min)
        .bind(end.max)
        .bind(&fact.place)
        .bind(&fact.number)
        .bind(&fact.issuer)
        .bind(&fact.note)
        .bind(fact.document_id)
        .bind(&fact.service)
        .bind(fact.details.as_ref().map(Json))
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Ok(false);
        }
        accounts::set_logins(&mut tx, id, &fact.logins).await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn delete_party_fact(&self, user_id: Uuid, id: Uuid) -> Result<bool> {
        let deleted = sqlx::query("DELETE FROM party_facts WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }

    /// Accepts or rejects proposals. An accepted one takes the place of the current value of a
    /// field that holds one (`single_fields`, as "kind field"). Returns how many were decided.
    pub async fn decide_party_facts(
        &self,
        user_id: Uuid,
        ids: &[Uuid],
        accept: bool,
        single_fields: &[String],
    ) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        if accept {
            sqlx::query(
                "UPDATE party_facts old SET status = 'rejected', updated_at = NOW()
                 FROM party_facts new
                 JOIN parties np ON np.id = new.party_id
                 JOIN parties op ON COALESCE(op.merged_into, op.id) = COALESCE(np.merged_into, np.id)
                 WHERE new.id = ANY($2) AND new.user_id = $1 AND new.status = 'proposed'
                   AND old.party_id = op.id AND old.status = 'accepted' AND old.field = new.field
                   AND np.kind || ' ' || new.field = ANY($3)",
            )
            .bind(user_id)
            .bind(ids)
            .bind(single_fields)
            .execute(&mut *tx)
            .await?;
        }
        let decided = sqlx::query(
            "UPDATE party_facts SET status = $3, updated_at = NOW()
             WHERE id = ANY($2) AND user_id = $1 AND status = 'proposed'
               AND (party_id IS NOT NULL OR $3 = 'rejected')",
        )
        .bind(user_id)
        .bind(ids)
        .bind(if accept { "accepted" } else { "rejected" })
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(decided.rows_affected())
    }

    pub async fn users_with_parties(&self) -> Result<Vec<Uuid>> {
        Ok(sqlx::query_scalar("SELECT DISTINCT user_id FROM parties")
            .fetch_all(&self.pool)
            .await?)
    }

    /// True the first time a fact's day is claimed, so that its reminder is sent once.
    pub async fn claim_party_reminder(&self, fact_id: Uuid, due: NaiveDate) -> Result<bool> {
        let claimed = sqlx::query(
            "INSERT INTO party_reminders (fact_id, due) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(fact_id)
        .bind(due)
        .execute(&self.pool)
        .await?;
        Ok(claimed.rows_affected() > 0)
    }

    /// Whether all of these belong to the user (parties not merged away, documents).
    pub async fn owns_party_references(
        &self,
        user_id: Uuid,
        party_id: Option<Uuid>,
        document_id: Option<Uuid>,
    ) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT ($2::uuid IS NULL OR EXISTS (SELECT 1 FROM parties WHERE id = $2 AND user_id = $1))
                AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM documents WHERE id = $3 AND user_id = $1))",
        )
        .bind(user_id)
        .bind(party_id)
        .bind(document_id)
        .fetch_one(&self.pool)
        .await?)
    }
}

async fn touch(tx: &mut Transaction<'_, Postgres>, party_id: Uuid) -> Result<()> {
    sqlx::query("UPDATE parties SET updated_at = NOW() WHERE id = $1")
        .bind(party_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
